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

/// What may stand behind `launch AGENT DIR`. A task never begins with '-', so what does is an option.
struct Asked<'a> {
    task: Option<&'a str>,
    session: Option<&'a str>,
    yes: bool,
    shared: bool,
    wait: bool,
    timeout: Duration,
    json: bool,
    /// With `json`: one more object, as soon as the pane is there.
    started: bool,
}

const USAGE: &str = "launch AGENT DIR [TASK] [--session NAME] [--yes [--shared]] [--wait [--timeout-ms N] [--json [--started]]]";
/// Nothing was started: a person said no, or with `--yes`, where nobody reads the preview, what it
/// warns of.
const NOTHING: u8 = 4;

fn parse<'a>(words: &[&'a str]) -> io::Result<Asked<'a>> {
    let wrong = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    let (task, flags) = match words {
        [task, flags @ ..] if !task.starts_with('-') => (Some(task.trim()), flags),
        flags => (None, flags),
    };
    let mut asked = Asked {
        task,
        session: None,
        yes: false,
        shared: false,
        wait: false,
        timeout: Duration::from_secs(60),
        json: false,
        started: false,
    };
    let (mut rest, mut timed) = (flags, false);
    while !rest.is_empty() {
        rest = match rest {
            ["--session", name, more @ ..] if asked.session.is_none() => {
                asked.session = Some(name);
                more
            }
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
            ["--started", more @ ..] if !asked.started => {
                asked.started = true;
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
    let alone = (!asked.wait && (timed || asked.json))
        || (asked.shared && !asked.yes)
        || (asked.started && !asked.json);
    if alone {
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
/// begun only when a record says that it took the task: it rests before it reads the task, too. One
/// without a task has nothing to take, so there its rest is the sign. A shell is there as soon as its
/// program runs, since no agent stands in it.
fn outcome(mux: &Mux, pane: &str, agent: &str, asked: &Asked<'_>) -> io::Result<(Outcome, String)> {
    const SIGNS: [&str; 7] = [
        "working",
        "background",
        "waiting",
        "done",
        "blocked",
        "down",
        "idle",
    ];
    let (signs, limit) = (
        &SIGNS[..if asked.task.is_some() { 6 } else { 7 }],
        asked.timeout,
    );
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
        let seen = wait::first(mux, pane, signs, left().min(Duration::from_secs(2)))?;
        if seen.matched && seen.state == "idle" {
            return Ok((Outcome::Begun, seen.state));
        }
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

fn name_taken(name: &str) -> io::Error {
    io::Error::other(format!(
        "There is a session {name} already. Choose another name"
    ))
}

/// Whether a session can have this name. One whose programs have all ended still stands there, with KOVAN's own sidebars alone in
/// it. These are named here and end in the very command that makes the new session (`endings`): who opens a window there
/// meanwhile keeps it, and tmux refuses the name.
fn left_behind(mux: &Mux, name: &str) -> io::Result<Vec<String>> {
    let target = format!("={name}:");
    let format = "#{?#{==:#{@kovan-session},1},kovan,}#{?@kovan-sidebar,, work} #{pane_id}";
    let rows = match mux.query(&["-N", "list-panes", "-s", "-t", &target, "-F", format]) {
        Ok(rows) => rows,
        // No such session, or no server yet. Whatever else it was, the start itself says it again.
        Err(_) => return Ok(vec![]),
    };
    let sidebar = |row: &str| {
        let id = row.strip_prefix("kovan ")?;
        valid_id(id, '%').then(|| id.to_owned())
    };
    let sidebars: Option<Vec<_>> = rows.lines().map(sidebar).collect();
    sidebars
        .filter(|sidebars| !sidebars.is_empty())
        .ok_or_else(|| name_taken(name))
}

/// Each of them ends by its number, and only while it still is a sidebar.
fn endings(sidebars: &[String]) -> Vec<String> {
    let one = |id: &String| {
        let look = ["if-shell", "-F", "-t", id, "#{@kovan-sidebar}"];
        let end = [format!("kill-pane -t {id}"), ";".to_owned()];
        look.map(str::to_owned).into_iter().chain(end)
    };
    sidebars.iter().flat_map(one).collect()
}

const NO_FOLDER: &str = "Choose an existing directory that you can enter, with a printable path";

/// A program goes into its folder itself, or does not begin: a folder can go between the look and the start.
const INTO: &str = r#"cd "$0" && exec "$@""#;

pub(super) fn run(agent: &str, dir: &str, words: &[&str]) -> io::Result<u8> {
    let asked = parse(words)?;
    if let Some(name) = asked.session {
        super::session_name(name)?;
    }
    if !asked.task.is_none_or(takes) {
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
    let shown = asked.task.unwrap_or(Msg::LaunchNoTask.text(lang));
    say(fill(Msg::LaunchCard.text(lang), &[&exe, dir, shown]) + "\n");
    if agent == "shell" {
        line(Msg::LaunchShell);
    } else {
        say(sharing(&mux, &folder));
        line(if asked.task.is_some() {
            Msg::LaunchAgent
        } else {
            Msg::LaunchRests
        });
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
    let name = match asked.session {
        Some(name) => name.to_owned(),
        None => format!("task-{}-{}", std::process::id(), super::lifecycle::now()),
    };
    let made = format!("={name}:");
    let cwd = super::literal(dir);
    // The server has the PATH of whoever began it. A program that is a script looks for its own interpreter there, so the pane
    // gets the PATH on which the program was found.
    let path = env::var("PATH").map(|path| format!("PATH={path}")).ok();
    let mut args = vec![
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
    ];
    if let Some(path) = &path {
        args.extend(["-e", path]);
    }
    args.extend(["--", "/bin/sh", "-c", INTO, dir, &exe]);
    match asked.task {
        _ if agent == "shell" => args.push("-i"),
        Some(task) => args.extend(["--", task]),
        None => {}
    }
    if asked.wait {
        // In the same breath, so that also a program that ends at once leaves its last line. When the
        // look itself fails, because the server has gone, the option goes with its pane.
        args.extend([";", "set-option", "-p", "-t", &made, "remain-on-exit", "on"]);
    }
    let mut looks = 0;
    let created = loop {
        let old = match asked.session {
            Some(name) => endings(&left_behind(&mux, name)?),
            None => vec![],
        };
        let mut all = vec!["-f", "/dev/null"];
        all.extend(old.iter().map(String::as_str));
        all.extend(&args);
        looks += 1;
        match mux.query(&all) {
            // A sidebar has ended by itself since the look, and nothing was made.
            Err(e) if looks < 4 && e.to_string().contains("can't find pane") => {}
            Err(e) if e.to_string().contains("duplicate session") => return Err(name_taken(&name)),
            created => break created?,
        }
    };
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
    let marked = mark(&mut mux, sid, pane, agent, asked.task);
    drop(lock);
    // A program can end before, between and after the marks, and a pane that is dead takes none.
    // With --wait that is an outcome like the others, and no fault of ours.
    if !(asked.wait && marked.is_err() && dead(&mux, pane)) {
        marked?;
    }
    if asked.wait {
        if asked.started {
            // Before anybody waits, so that a program can show the terminal while the agent comes up.
            println!(
                "{}",
                serde_json::json!({"session":name,"id":pane,"agent":agent,"outcome":"started"})
            );
            io::stdout().flush()?;
        }
        let new = New {
            name: &name,
            pane,
            agent,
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

fn mark(mux: &mut Mux, sid: &str, pane: &str, agent: &str, task: Option<&str>) -> io::Result<()> {
    if let Some(task) = task {
        mux.task(pane, task)?;
    }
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
    pane: &'a str,
    agent: &'a str,
}

/// The pane of a program that has ended, and the sidebar beside it when nobody else is in that window. All in one command: a window
/// or a pane that somebody has opened there meanwhile stays, and a session without a window goes by itself.
fn clear_away(mux: &Mux, pane: &str) -> io::Result<()> {
    let sidebars = "#{?@kovan-sidebar,#{pane_id},}";
    let cleared = mux
        .query(&["-N", "list-panes", "-t", pane, "-F", sidebars])
        .and_then(|beside| {
            let ends: Vec<_> = beside
                .lines()
                .filter(|id| valid_id(id, '%'))
                .map(|id| (id, format!("kill-pane -t {id}")))
                .collect();
            let mut all = vec!["-N", "kill-pane", "-t", pane];
            for (id, end) in &ends {
                let alone = "#{&&:#{@kovan-sidebar},#{==:#{window_panes},1}}";
                all.extend([";", "if-shell", "-F", "-t", id, alone, end]);
            }
            mux.query(&all)
        });
    match cleared {
        // Somebody has closed it already.
        Err(e) if !e.to_string().contains("can't find") => Err(e),
        _ => Ok(()),
    }
}

/// Says how the start came out. The agent goes on whatever is said; only a program that has
/// ended already is cleared away.
fn confirm(mux: &Mux, new: &New<'_>, asked: &Asked<'_>) -> io::Result<u8> {
    let start = Instant::now();
    let (how, state) = outcome(mux, new.pane, new.agent, asked)?;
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
        clear_away(mux, new.pane)?;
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
    let New { name, pane, agent } = new;
    let task = asked.task;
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
    fn a_task_can_stay_away_and_never_looks_like_an_option() -> io::Result<()> {
        let asked = parse(&["Look around", "--session", "shop", "--yes", "--wait"])?;
        assert_eq!(
            (asked.task, asked.session),
            (Some("Look around"), Some("shop"))
        );
        assert!(asked.yes && asked.wait && !asked.shared);
        let asked = parse(&["--wait", "--session", "shop", "--json"])?;
        assert_eq!((asked.task, asked.session), (None, Some("shop")));
        assert_eq!(parse(&[])?.task, None);
        for wrong in [
            &["-x"][..],
            &["--session"],
            &["--session", "a", "--session", "b"],
            &["one", "two"],
            &["--wait", "--started"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
        Ok(())
    }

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
