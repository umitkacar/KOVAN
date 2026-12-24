//! Start one new terminal from an explicit user action. Never type into an existing pane.
use super::{home, hook, inbox::clean, journal, valid_id, wait, Mux};
use crate::{
    detect::{self, question::Question, question::Reading},
    i18n::{fill, Lang, Msg},
    observe::hook::Record,
};
use std::{
    env,
    io::{self, IsTerminal, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

/// `launch AGENT DIR TASK` and what may stand behind it.
struct Asked {
    yes: bool,
    shared: bool,
    wait: bool,
    timeout: Duration,
    json: bool,
}

const USAGE: &str = "launch AGENT DIR TASK [--yes [--shared]] [--wait [--timeout-ms N] [--json]]";
/// Nothing was started: a person said no, or with `--yes`, where nobody reads the preview, what it
/// warns of.
const NOTHING: u8 = 4;

fn parse(flags: &[&str]) -> io::Result<Asked> {
    let wrong = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    let mut asked = Asked {
        yes: false,
        shared: false,
        wait: false,
        timeout: Duration::from_secs(60),
        json: false,
    };
    let (mut rest, mut timed) = (flags, false);
    while !rest.is_empty() {
        rest = match rest {
            ["--yes", more @ ..] if !asked.yes => {
                asked.yes = true;
                more
            }
            ["--shared", more @ ..] if !asked.shared => {
                asked.shared = true;
                more
            }
            ["--wait", more @ ..] if !asked.wait => {
                asked.wait = true;
                more
            }
            ["--json", more @ ..] if !asked.json => {
                asked.json = true;
                more
            }
            ["--timeout-ms", n, more @ ..]
                if !timed && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
            {
                timed = true;
                asked.timeout = n
                    .parse()
                    .ok()
                    .filter(|n| *n <= 3_600_000)
                    .map(Duration::from_millis)
                    .ok_or_else(wrong)?;
                more
            }
            _ => return Err(wrong()),
        };
    }
    if (!asked.wait && (timed || asked.json)) || (asked.shared && !asked.yes) {
        return Err(wrong());
    }
    Ok(asked)
}

/// How a start came out. Each has its own exit code, so that a script can go on from it.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Outcome {
    Begun,
    NeedsYou,
    Ended,
    NotKnown,
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Self::Begun => "begun",
            Self::NeedsYou => "needs_you",
            Self::Ended => "ended",
            Self::NotKnown => "not_known",
        }
    }
    fn code(self) -> u8 {
        match self {
            Self::Begun => 0,
            Self::NeedsYou => 3,
            Self::Ended => 1,
            Self::NotKnown => 124,
        }
    }
    fn of(state: &str) -> Self {
        match state {
            // `waiting` is KOVAN's word for an agent who waits for input.
            "blocked" | "waiting" => Self::NeedsYou,
            "down" => Self::Ended,
            "working" | "background" | "done" => Self::Begun,
            _ => Self::NotKnown,
        }
    }
}

/// Whether the agent's own hook says that it took a prompt. The pane is new, so it can only be
/// ours. Without hooks there is no record, and that says nothing.
fn taken(record: &str) -> bool {
    Record::parse(record.trim_end()).is_some_and(|record| {
        matches!(
            record.signal,
            "working" | "executing" | "done" | "interrupted" | "failed"
        )
    })
}

/// Looks at the new pane, as `kovan wait` does, and never types into it. An agent who rests has
/// begun only when a record says that it took the task: it rests before it reads the task, too. A
/// shell is there as soon as its program runs, since no agent stands in it.
fn outcome(mux: &Mux, pane: &str, agent: &str, limit: Duration) -> io::Result<(Outcome, String)> {
    const SIGNS: [&str; 6] = [
        "working",
        "background",
        "waiting",
        "done",
        "blocked",
        "down",
    ];
    let end = Instant::now() + limit;
    let left = || end.saturating_duration_since(Instant::now());
    if agent == "shell" {
        let seen = wait::first(mux, pane, &["down"], left().min(Duration::from_millis(300)))?;
        let how = if seen.matched {
            Outcome::Ended
        } else {
            Outcome::Begun
        };
        return Ok((how, seen.state));
    }
    let record = format!("#{{{}}}", hook::OPTION);
    loop {
        let seen = wait::first(mux, pane, &SIGNS, left().min(Duration::from_secs(2)))?;
        if seen.matched {
            return Ok((Outcome::of(&seen.state), seen.state));
        }
        if taken(&mux.query(&["-N", "display-message", "-p", "-t", pane, &record])?) {
            return Ok((Outcome::Begun, seen.state));
        }
        if left().is_zero() {
            return Ok((Outcome::NotKnown, seen.state));
        }
    }
}

/// What it asks, as data: read from its screen and cleaned, never a line to run.
fn asks(mux: &Mux, pane: &str, agent: &str) -> Option<Box<Question>> {
    let styled: &[&str] = if agent == "claude" { &["-e"] } else { &[] };
    let screen = mux
        .query(&[&["-N", "capture-pane", "-p"], styled, &["-t", pane]].concat())
        .ok()?;
    match detect::question::read(agent, &screen, "", "") {
        Reading::Asked(question) => Some(question),
        Reading::Hidden | Reading::Nothing => None,
    }
}

fn program(agent: &str) -> io::Result<String> {
    if agent == "shell" {
        return Ok("/bin/sh".into());
    }
    if !matches!(agent, "codex" | "claude") {
        return Err(io::Error::other("choose codex, claude or shell"));
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(agent))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .and_then(|p| p.to_str().map(str::to_owned))
        .ok_or_else(|| io::Error::other(format!("Install {agent} and check PATH")))
}

const SHARING_FORMAT: &str = concat!(
    "#{pane_dead}\t#{?@kovan-sidebar,1,0}\t#{s/[\x01-\x1f\x7f]/ /:@kovan-agent}\t",
    "#{s/[\x01-\x1f\x7f]/ /:pane_current_command}\t#{pane_pid}\t",
    "#{s/[\x01-\x1f\x7f]/ /:session_name}\t#{pane_id}\t#{s/\n/\t/:pane_current_path}"
);

/// #39: one `SHARING_FORMAT` row as "AGENT in SESSION PANE" when it is a live, non-sidebar
/// Claude or Codex pane whose working directory is `folder`, a folder inside it, or a
/// folder that contains it. The agent comes from `@kovan-agent`, else the command, else the
/// pane's process (the same order as `kovan list`).
fn shared_row(row: &str, folder: &Path, lang: Lang) -> Option<String> {
    let [dead, sidebar, tag, command, pid, session, pane, path] =
        row.splitn(8, '\t').collect::<Vec<_>>()[..]
    else {
        return None;
    };
    if dead != "0" || sidebar != "0" {
        return None;
    }
    let kind = detect::canonical_agent(tag)
        .or_else(|| detect::canonical_agent(command))
        .or_else(|| detect::launcher::identify(pid.parse().unwrap_or(0), command))
        .filter(|kind| matches!(*kind, "codex" | "claude"))?;
    let other = Path::new(path).canonicalize().ok()?;
    let place = if other == folder {
        ""
    } else if other.starts_with(folder) {
        Msg::LaunchBelow.text(lang)
    } else if folder.starts_with(&other) {
        Msg::LaunchAbove.text(lang)
    } else {
        return None;
    };
    Some(fill(
        Msg::LaunchWhere.text(lang),
        &[kind, session, pane, place],
    ))
}

/// #39: the panes of a `SHARING_FORMAT` listing that share `folder` (see `shared_row`), and
/// how many rows are not pane rows at all. A row with too few fields means tmux did not
/// print the format as asked, so it must not pass for "no agent here". One with too many has a
/// line end or a tab in the name of its folder, which could not be compared.
fn shared_rows(rows: &str, folder: &Path, lang: Lang) -> (Vec<String>, usize) {
    let mut shared = Vec::new();
    let mut unread = 0;
    for row in rows.lines().filter(|row| !row.is_empty()) {
        if row.matches('\t').count() != 7 {
            unread += 1;
        } else if let Some(found) = shared_row(row, folder, lang) {
            shared.push(found);
        }
    }
    (shared, unread)
}

/// #39: what the preview says about a pane listing of the personal server. No server means
/// nothing to say; a failed listing or an unreadable row is said, never dropped.
fn sharing_notice(listed: io::Result<String>, folder: &Path, lang: Lang) -> String {
    let rows = match listed {
        Ok(rows) => rows,
        Err(e) if e.kind() == io::ErrorKind::NotConnected => return String::new(),
        Err(e) => return fill(Msg::LaunchUnchecked.text(lang), &[&e.to_string()]),
    };
    let (shared, unread) = shared_rows(&rows, folder, lang);
    let warning = if shared.is_empty() {
        String::new()
    } else {
        fill(Msg::LaunchShared.text(lang), &[&shared.join(", ")])
    };
    let unreadable = if unread == 0 {
        String::new()
    } else {
        fill(Msg::LaunchUnread.text(lang), &[&unread.to_string()])
    };
    warning + &unreadable
}

/// #39: the preview notice for `folder` from the panes of the personal server.
fn sharing(mux: &Mux, folder: &Path) -> String {
    let listed = mux.query(SHARING_QUERY);
    sharing_notice(listed, folder, Lang::from_env())
}

const SHARING_QUERY: &[&str] = &["-N", "list-panes", "-a", "-F", SHARING_FORMAT];

/// Whether this is `SHARING_QUERY`, also with the mark of `whole` behind it.
pub(super) fn asks_sharing(args: &[&str]) -> bool {
    args.len() == SHARING_QUERY.len()
        && args
            .iter()
            .zip(SHARING_QUERY)
            .all(|(arg, own)| arg.starts_with(own))
}

/// A task that an agent can be started with. A last ';' would end the command for tmux, and a first '-' is an option.
pub(super) fn takes(task: &str) -> bool {
    journal::printable(task, 120) && !task.ends_with(';') && !task.starts_with('-')
}

const NO_FOLDER: &str = "Choose an existing directory that you can enter, with a printable path";

/// A program goes into its folder itself, or does not begin: a folder can go between the look and the start.
const INTO: &str = r#"cd "$0" && exec "$@""#;

pub(super) fn run(agent: &str, dir: &str, title: &str, flags: &[&str]) -> io::Result<u8> {
    let asked = parse(flags)?;
    let task = title.trim();
    if !takes(task) {
        return Err(io::Error::other(
            "Use a printable task, 1–120 characters, without initial '-' or final ';'",
        ));
    }
    let folder = Path::new(dir).canonicalize()?;
    let dir = folder
        .to_str()
        .filter(|s| super::enterable(&folder) && journal::printable(s, 4096) && !s.ends_with(';'))
        .ok_or_else(|| io::Error::other(NO_FOLDER))?;
    let exe = program(agent)?;
    if !journal::printable(&exe, 4096) {
        return Err(io::Error::other("Expected a printable executable path"));
    }
    // Without a person there is nobody to press Enter and nobody to attach.
    let alone = asked.yes && asked.wait;
    if !alone
        && (env::var_os("TMUX").is_some()
            || !io::stdin().is_terminal()
            || !io::stdout().is_terminal())
    {
        return Err(io::Error::other(
            "Launch from a regular terminal outside tmux, or add --yes --wait",
        ));
    }
    let mut mux = Mux {
        socket: vec!["-L".into(), "kovan".into()],
        anchor: None,
    };
    // Without a person, or with --json, stdout holds the result alone and a log has the rest.
    let say = |text: String| {
        if asked.json || asked.yes {
            eprint!("{text}");
        } else {
            print!("{text}");
        }
    };
    let lang = Lang::from_env();
    let line = |text: Msg| say(format!("{}\n", text.text(lang)));
    say(fill(Msg::LaunchCard.text(lang), &[&exe, dir, task]) + "\n");
    if agent == "shell" {
        line(Msg::LaunchShell);
    } else {
        say(sharing(&mux, &folder));
        line(Msg::LaunchAgent);
    }
    if !asked.yes {
        say(Msg::LaunchAsk.text(lang).into());
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if !matches!(answer.as_str(), "\n" | "\r\n") {
            line(Msg::LaunchCancelled);
            // Whoever waits for a beginning must not take a no for one.
            return Ok(if asked.wait { NOTHING } else { 0 });
        }
    }
    let lock = Mux::launch_lock()?;
    check_server(&mux)?;
    if asked.yes && !asked.shared && agent != "shell" {
        // Under the lock, so that two scripts cannot both find the folder free.
        let notice = sharing(&mux, &folder);
        if !notice.is_empty() {
            eprintln!("{}", fill(Msg::LaunchTaken.text(lang), &[notice.trim()]));
            return Ok(NOTHING);
        }
    }
    if !super::enterable(&folder) {
        return Err(io::Error::other("Working directory disappeared"));
    }
    let name = format!("task-{}-{}", std::process::id(), super::lifecycle::now());
    let made = format!("={name}:");
    let cwd = super::literal(dir);
    let mut args = vec![
        "-f",
        "/dev/null",
        "new-session",
        "-d",
        "-s",
        &name,
        "-n",
        agent,
        "-c",
        &cwd,
        "-P",
        "-F",
        "#{session_id} #{pane_id}",
        "--",
        "/bin/sh",
        "-c",
        INTO,
        dir,
        &exe,
    ];
    if agent == "shell" {
        args.push("-i");
    } else {
        args.extend(["--", task]);
    }
    if asked.wait {
        // In the same breath, so that also a program that ends at once leaves its last line. When the
        // look itself fails, because the server has gone, the option goes with its pane.
        args.extend([";", "set-option", "-p", "-t", &made, "remain-on-exit", "on"]);
    }
    let created = mux.query(&args)?;
    let (sid, pane) = created
        .split_once(' ')
        .filter(|(s, p)| valid_id(s, '$') && valid_id(p, '%'))
        .ok_or_else(|| {
            io::Error::other("Could not identify the new session. Inspect Home before retrying.")
        })?;
    if !asked.wait {
        println!("{}", fill(Msg::LaunchCreated.text(lang), &[&name, pane]));
    }
    mux.anchor = Some(format!("{sid}:"));
    let marked = mark(&mut mux, sid, pane, agent, task);
    drop(lock);
    // A program can end before, between and after the marks, and a pane that is dead takes none.
    // With --wait that is an outcome like the others, and no fault of ours.
    if !(asked.wait && marked.is_err() && dead(&mux, pane)) {
        marked?;
    }
    if asked.wait {
        let new = New {
            name: &name,
            sid,
            pane,
            agent,
            task,
        };
        return confirm(&mux, &new, &asked);
    }
    let status = Command::new(crate::core_path())
        .args(&mux.socket)
        .args(["-N", "attach-session", "-E", "-t", sid])
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "Check session {name} before retrying"
        )));
    }
    Ok(0)
}

fn mark(mux: &mut Mux, sid: &str, pane: &str, agent: &str, task: &str) -> io::Result<()> {
    mux.task(pane, task)?;
    if agent != "shell" {
        // #39: the pane names its agent, whatever process name the agent shows.
        mux.query(&["set-option", "-p", "-t", pane, "@kovan-agent", agent])?;
    }
    mux.dress(sid, "1")?;
    mux.open_locked()
}

fn dead(mux: &Mux, pane: &str) -> bool {
    mux.query(&["-N", "display-message", "-p", "-t", pane, "#{pane_dead}"])
        .is_ok_and(|said| said.trim_end() == "1")
}

struct New<'a> {
    name: &'a str,
    sid: &'a str,
    pane: &'a str,
    agent: &'a str,
    task: &'a str,
}

/// Says how the start came out. The agent goes on whatever is said; only a program that has
/// ended already is cleared away, with the session that was made for it.
fn confirm(mux: &Mux, new: &New<'_>, asked: &Asked) -> io::Result<u8> {
    let start = Instant::now();
    let (how, state) = outcome(mux, new.pane, new.agent, asked.timeout)?;
    let mut last = String::new();
    let mut question = None;
    if how == Outcome::Ended {
        // tmux writes a line of its own below the agent's last one, and what stood on top can scroll away.
        let screen = mux
            .query(&["-N", "capture-pane", "-p", "-S", "-", "-t", new.pane])
            .unwrap_or_default();
        last = screen
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty() && !line.starts_with("Pane is dead"))
            .map(|line| clean(line).chars().take(200).collect())
            .unwrap_or_default();
        mux.query(&["-N", "kill-session", "-t", new.sid])?;
    } else {
        mux.query(&[
            "-N",
            "set-option",
            "-p",
            "-u",
            "-t",
            new.pane,
            "remain-on-exit",
        ])?;
        if how == Outcome::NeedsYou {
            question = asks(mux, new.pane, new.agent);
        }
    }
    let New {
        name,
        pane,
        agent,
        task,
        ..
    } = new;
    if asked.json {
        println!(
            "{}",
            serde_json::json!({"session":name,"id":pane,"agent":agent,"task":task,"state":state,
            "outcome":how.word(),"question":question,"last_line":last,"elapsed_ms":start.elapsed().as_millis()})
        );
        return Ok(how.code());
    }
    let (open, at) = (format!("kovan start {name}"), format!("{name} {pane}"));
    let lang = Lang::from_env();
    let say = |text: Msg, values: &[&str]| fill(text.text(lang), values);
    match how {
        Outcome::Begun if *agent == "shell" => {
            println!("{}", say(Msg::LaunchShellBegun, &[&at, &open]));
        }
        Outcome::Begun => println!("{}", say(Msg::LaunchBegun, &[&at, agent, &open])),
        Outcome::NeedsYou => {
            println!("{}", say(Msg::LaunchNeedsYou, &[&at, agent, &open]));
            if let Some(question) = question {
                println!("{}", say(Msg::LaunchAsks, &[&clean(&question.title)]));
            }
        }
        Outcome::Ended => eprintln!("{}", say(Msg::LaunchEnded, &[agent, &last])),
        Outcome::NotKnown => {
            eprintln!("{}", say(Msg::LaunchNotKnown, &[&at, agent, &state, &open]));
        }
    }
    Ok(how.code())
}

pub(super) fn check_server(mux: &Mux) -> io::Result<()> {
    let socket = match mux.query(&["-N", "list-sessions", "-F", "#{socket_path}"]) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotConnected => String::new(),
        Err(e) => return Err(e),
    };
    if home::desk::managed(socket.lines().next().unwrap_or_default()) {
        return Err(io::Error::other(
            "Use an unmanaged server for new workspaces",
        ));
    }
    Ok(())
}

/// #37: agents the rail may offer. Only names `program` resolves, and only when installed.
pub(super) fn agents() -> Vec<String> {
    ["claude", "codex"]
        .into_iter()
        .filter(|agent| program(agent).is_ok())
        .map(str::to_owned)
        .collect()
}

/// #37: start `agent` in a new pane beside `target`, in `dir`. The same program lookup, folder
/// rule and managed-server refusal as `run`. No task is sent; no existing pane receives keys.
pub(super) fn pane(mux: &Mux, target: &str, agent: &str, dir: &str) -> io::Result<String> {
    let folder = Path::new(dir).canonicalize()?;
    let dir = folder
        .to_str()
        .filter(|s| super::enterable(&folder) && journal::printable(s, 4096) && !s.ends_with(';'))
        .ok_or_else(|| io::Error::other(NO_FOLDER))?;
    let exe = program(agent)?;
    if !journal::printable(&exe, 4096) {
        return Err(io::Error::other("Expected a printable executable path"));
    }
    check_server(mux)?;
    let args = pane_args(target, &exe, dir);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let created = mux.query(&args)?;
    created
        .trim()
        .split_once(' ')
        .filter(|(s, p)| valid_id(s, '$') && valid_id(p, '%'))
        .map(|(s, p)| format!("{s}/{p}"))
        .ok_or_else(|| io::Error::other("Could not identify the new pane. Inspect the desk."))
}

fn pane_args(target: &str, exe: &str, dir: &str) -> Vec<String> {
    // Folder and program are arguments of their own: in a single command string a shell would read them.
    let cwd = super::literal(dir);
    [
        "-N",
        "split-window",
        "-t",
        target,
        "-c",
        cwd.as_str(),
        "-P",
        "-F",
        "#{session_id} #{pane_id}",
        "--",
        "/bin/sh",
        "-c",
        INTO,
        dir,
        exe,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_pane_splits_in_the_folder_and_execs_the_program_directly() {
        let args = pane_args("$1:@2.%3", "/opt/my tools/codex", "/work/#37");
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(
            args,
            [
                "-N",
                "split-window",
                "-t",
                "$1:@2.%3",
                "-c",
                "/work/##37",
                "-P",
                "-F",
                "#{session_id} #{pane_id}",
                "--",
                "/bin/sh",
                "-c",
                "cd \"$0\" && exec \"$@\"",
                "/work/#37",
                "/opt/my tools/codex",
            ]
        );
        // Only agents the launch path can resolve are ever offered.
        assert!(agents().iter().all(|a| a == "claude" || a == "codex"));
    }

    fn row(fields: [&str; 8]) -> String {
        fields.join("\t")
    }
    #[test]
    fn only_a_record_of_a_prompt_says_that_the_task_was_taken() {
        let record = |signal: &str| format!("2/5/claude/{signal}/0/0/0/6.7/1/1/0/-/-\n");
        for signal in ["working", "executing", "done", "interrupted", "failed"] {
            assert!(taken(&record(signal)), "{signal}");
        }
        // At the start of an agent its hook says that it rests; that is no prompt yet.
        for signal in ["idle", "ended", "unknown", "approved"] {
            assert!(!taken(&record(signal)), "{signal}");
        }
        assert!(!taken("") && !taken("\n") && !taken("done"));
    }

    #[test]
    fn a_state_that_shows_no_turn_is_no_beginning() {
        for state in ["idle", "unknown", "paused", ""] {
            assert_eq!(Outcome::of(state), Outcome::NotKnown, "{state}");
        }
        assert_eq!(Outcome::of("blocked").code(), 3);
        assert_eq!(Outcome::of("waiting").code(), 3);
        assert_eq!(Outcome::of("down").code(), 1);
        assert_eq!(Outcome::of("working").code(), 0);
        assert_eq!(Outcome::NotKnown.code(), 124);
    }

    #[test]
    fn shared_row_keeps_only_live_agent_panes_of_the_folder() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let here = dir.to_str().unwrap();
        let sub = dir.join("kovan-shared-row-sub");
        std::fs::create_dir_all(&sub).unwrap();
        let below = sub.to_str().unwrap();
        let live = |tag, cmd, path| row(["0", "0", tag, cmd, "1", "s", "%1", path]);
        assert_eq!(
            shared_row(&live("codex", "sleep", here), &dir, Lang::En).as_deref(),
            Some("codex in s %1")
        );
        assert_eq!(
            shared_row(&live("", "claude", here), &dir, Lang::En).as_deref(),
            Some("claude in s %1")
        );
        assert_eq!(
            shared_row(&live("claude", "2.1.332", below), &dir, Lang::En).as_deref(),
            Some("claude in s %1 (in a subfolder)")
        );
        assert_eq!(
            shared_row(&live("codex", "codex", here), &sub, Lang::En).as_deref(),
            Some("codex in s %1 (in a parent folder)")
        );
        // dead with a matching path, sidebar, no agent, other agents, short rows
        assert_eq!(
            shared_row(
                &row(["1", "0", "codex", "codex", "1", "s", "%1", here]),
                &dir,
                Lang::En
            ),
            None
        );
        assert_eq!(
            shared_row(
                &row(["0", "1", "codex", "codex", "1", "s", "%1", here]),
                &dir,
                Lang::En
            ),
            None
        );
        assert_eq!(shared_row(&live("", "zsh", here), &dir, Lang::En), None);
        assert_eq!(
            shared_row(&live("gemini", "gemini", here), &dir, Lang::En),
            None
        );
        assert_eq!(shared_row("0\t0\tcodex", &dir, Lang::En), None);
        let _ = std::fs::remove_dir(&sub);
    }
    /// A fresh, canonical directory for one test.
    fn scratch(name: &str) -> std::path::PathBuf {
        let leaf = format!("kovan-share-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(leaf);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }
    #[test]
    fn shared_row_compares_whole_path_components() {
        let root = scratch("component");
        let real = root.join("project");
        let twin = root.join("project-2");
        std::fs::create_dir(&real).unwrap();
        std::fs::create_dir(&twin).unwrap();
        let live = |path: &std::path::Path| {
            let path = path.to_str().unwrap();
            row(["0", "0", "claude", "sleep", "0", "s", "%1", path])
        };
        // review item 4: "project-2" begins with the text "project" but is not inside it
        assert_eq!(shared_row(&live(&twin), &real, Lang::En), None);
        assert_eq!(shared_row(&live(&real), &twin, Lang::En), None);
        assert_eq!(
            shared_row(&live(&real), &real, Lang::En).as_deref(),
            Some("claude in s %1")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn sharing_notice_says_when_the_check_could_not_be_made() {
        let root = scratch("notice");
        let here = root.to_str().unwrap();
        let agent = row(["0", "0", "codex", "sleep", "0", "s", "%1", here]);
        let dead = row(["1", "0", "codex", "sleep", "0", "s", "%2", here]);
        // no server, or no matching pane: nothing to say
        let gone = std::io::Error::new(std::io::ErrorKind::NotConnected, "no server");
        assert!(sharing_notice(Err(gone), &root, Lang::En).is_empty());
        let quiet = sharing_notice(Ok(format!("{dead}\n\n")), &root, Lang::En);
        assert!(quiet.is_empty());
        // review item 6: any other failure is said
        let failed = sharing_notice(Err(std::io::Error::other("unknown flag")), &root, Lang::En);
        assert_eq!(
            failed,
            "Could not check this folder for other agents: unknown flag\n\n"
        );
        let named = sharing_notice(Ok(format!("{dead}\n{agent}\n")), &root, Lang::En);
        assert_eq!(
            named,
            "Warning: an agent is open in this folder: codex in s %1.\n\
             Two agents in one folder can overwrite each other's files.\n\n"
        );
        // review item 6: rows that are not pane rows are counted, a readable match is kept
        let mixed = sharing_notice(Ok(format!("0_0_codex_sleep\n{agent}\n")), &root, Lang::En);
        assert_eq!(
            mixed,
            "Warning: an agent is open in this folder: codex in s %1.\n\
             Two agents in one folder can overwrite each other's files.\n\n\
             Could not read 1 pane(s) while checking for other agents.\n\n"
        );
        let lost = sharing_notice(Ok("0_0_codex_sleep\n0_0\n".into()), &root, Lang::En);
        assert_eq!(
            lost,
            "Could not read 2 pane(s) while checking for other agents.\n\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
