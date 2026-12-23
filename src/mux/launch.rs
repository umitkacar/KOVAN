//! Start one new terminal from an explicit user action. Never type into an existing pane.
use super::{home, journal, valid_id, Mux};
use crate::detect;
use crate::i18n::{fill, Lang, Msg};
use std::{
    env,
    io::{self, IsTerminal, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
};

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
    "#{s/[\x01-\x1f\x7f]/ /:session_name}\t#{pane_id}\t#{pane_current_path}"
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
/// print the format as asked, so it must not pass for "no agent here".
fn shared_rows(rows: &str, folder: &Path, lang: Lang) -> (Vec<String>, usize) {
    let mut shared = Vec::new();
    let mut unread = 0;
    for row in rows.lines().filter(|row| !row.is_empty()) {
        if row.matches('\t').count() < 7 {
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

pub(super) const SHARING_QUERY: &[&str] = &["-N", "list-panes", "-a", "-F", SHARING_FORMAT];

pub(super) fn run(agent: &str, dir: &str, title: &str) -> io::Result<()> {
    let task = title.trim();
    if !journal::printable(task, 120) || task.ends_with(';') || task.starts_with('-') {
        return Err(io::Error::other(
            "Use a printable task, 1–120 characters, without initial '-' or final ';'",
        ));
    }
    let folder = Path::new(dir).canonicalize()?;
    let dir = folder
        .to_str()
        .filter(|s| folder.is_dir() && journal::printable(s, 4096) && !s.ends_with(';'))
        .ok_or_else(|| io::Error::other("Choose an existing directory with a printable path"))?;
    let exe = program(agent)?;
    if !journal::printable(&exe, 4096) {
        return Err(io::Error::other("Expected a printable executable path"));
    }
    if env::var_os("TMUX").is_some() || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "Launch from a regular terminal outside tmux",
        ));
    }
    let mut mux = Mux {
        socket: vec!["-L".into(), "kovan".into()],
        anchor: None,
    };
    let lang = Lang::from_env();
    println!("{}", fill(Msg::LaunchCard.text(lang), &[&exe, dir, task]));
    if agent != "shell" {
        print!("{}", sharing(&mux, &folder));
    }
    if agent == "shell" {
        println!("{}", Msg::LaunchShell.text(lang));
    } else {
        println!("{}", Msg::LaunchAgent.text(lang));
    }
    print!("{}", Msg::LaunchAsk.text(lang));
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    if !matches!(line.as_str(), "\n" | "\r\n") {
        println!("{}", Msg::LaunchCancelled.text(lang));
        return Ok(());
    }
    let lock = Mux::launch_lock()?;
    check_server(&mux)?;
    if !folder.is_dir() {
        return Err(io::Error::other("Working directory disappeared"));
    }
    let name = format!("task-{}-{}", std::process::id(), super::lifecycle::now());
    let cwd = dir.replace('#', "##");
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
        &exe,
    ];
    if agent == "shell" {
        args.push("-i");
    } else {
        args.extend(["--", task]);
    }
    let created = mux.query(&args)?;
    let (sid, pane) = created
        .split_once(' ')
        .filter(|(s, p)| valid_id(s, '$') && valid_id(p, '%'))
        .ok_or_else(|| {
            io::Error::other("Could not identify the new session. Inspect Home before retrying.")
        })?;
    println!("{}", fill(Msg::LaunchCreated.text(lang), &[&name, pane]));
    mux.anchor = Some(format!("{sid}:"));
    mux.task(pane, task)?;
    if agent != "shell" {
        // #39: the pane names its agent, whatever process name the agent shows.
        mux.query(&["set-option", "-p", "-t", pane, "@kovan-agent", agent])?;
    }
    mux.query(&["set-option", "-t", sid, "@kovan-session", "1"])?;
    mux.query(&["set-option", "-t", sid, "mouse", "on"])?;
    mux.open_locked()?;
    drop(lock);
    let status = Command::new(crate::core_path())
        .args(&mux.socket)
        .args(["-N", "attach-session", "-E", "-t", sid])
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "Check session {name} before retrying"
        )));
    }
    Ok(())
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
        .filter(|s| folder.is_dir() && journal::printable(s, 4096) && !s.ends_with(';'))
        .ok_or_else(|| io::Error::other("Choose an existing directory with a printable path"))?;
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
    // -c is a format, so '#' is doubled as in `run`. The program is its own argument: a single
    // command string would be parsed by a shell.
    let cwd = dir.replace('#', "##");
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
        "exec \"$0\"",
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
                "exec \"$0\"",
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
