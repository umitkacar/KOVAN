//! Start one new terminal from an explicit user action. Never type into an existing pane.
use super::{home, journal, valid_id, Mux};
use crate::detect;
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
    "#{pane_dead}\x1f#{?@kovan-sidebar,1,0}\x1f#{s/[\x01-\x1f\x7f]/ /:@kovan-agent}\x1f",
    "#{s/[\x01-\x1f\x7f]/ /:pane_current_command}\x1f#{pane_pid}\x1f",
    "#{s/[\x01-\x1f\x7f]/ /:session_name}\x1f#{pane_id}\x1f#{pane_current_path}"
);

/// #39: one `SHARING_FORMAT` row as "AGENT in SESSION PANE" when it is a live, non-sidebar
/// Claude or Codex pane whose working directory is `folder`, a folder inside it, or a
/// folder that contains it. The agent comes from `@kovan-agent`, else the command, else the
/// pane's process (the same order as `kovan list`).
fn shared_row(row: &str, folder: &Path) -> Option<String> {
    let [dead, sidebar, tag, command, pid, session, pane, path] =
        row.splitn(8, '\x1f').collect::<Vec<_>>()[..]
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
        " (in a subfolder)"
    } else if folder.starts_with(&other) {
        " (in a parent folder)"
    } else {
        return None;
    };
    Some(format!("{kind} in {session} {pane}{place}"))
}

/// #39: agent panes on the personal server that share `folder` (see `shared_row`). No
/// server means none; any other failure is returned so the preview can say so.
fn sharing(mux: &Mux, folder: &Path) -> io::Result<Vec<String>> {
    match mux.query(&["-N", "list-panes", "-a", "-F", SHARING_FORMAT]) {
        Ok(rows) => Ok(rows
            .lines()
            .filter_map(|row| shared_row(row, folder))
            .collect()),
        Err(e) if e.kind() == io::ErrorKind::NotConnected => Ok(vec![]),
        Err(e) => Err(e),
    }
}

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
    println!("\nKOVAN  /  New task\n\n  Program  {exe}\n  Folder   {dir}\n  Task     {task}\n");
    match if agent == "shell" {
        Ok(vec![])
    } else {
        sharing(&mux, &folder)
    } {
        Ok(shared) if !shared.is_empty() => println!(
            "Warning: an agent is open in this folder: {}.\n\
             Two agents in one folder can overwrite each other's files.\n",
            shared.join(", ")
        ),
        Ok(_) => {}
        Err(e) => println!("Could not check this folder for other agents: {e}\n"),
    }
    if agent == "shell" {
        println!("The shell opens with a task label only.");
    } else {
        println!("The task becomes the initial prompt. The provider may charge for this run.");
    }
    print!("Press Enter to launch or type q and Enter to cancel. ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    if !matches!(line.as_str(), "\n" | "\r\n") {
        println!("Cancelled.");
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
    println!("Created {name} {pane}. Work start is unconfirmed.");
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

#[cfg(test)]
mod tests {
    use super::*;
    fn row(fields: [&str; 8]) -> String {
        fields.join("\x1f")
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
            shared_row(&live("codex", "sleep", here), &dir).as_deref(),
            Some("codex in s %1")
        );
        assert_eq!(
            shared_row(&live("", "claude", here), &dir).as_deref(),
            Some("claude in s %1")
        );
        assert_eq!(
            shared_row(&live("claude", "2.1.332", below), &dir).as_deref(),
            Some("claude in s %1 (in a subfolder)")
        );
        assert_eq!(
            shared_row(&live("codex", "codex", here), &sub).as_deref(),
            Some("codex in s %1 (in a parent folder)")
        );
        // dead with a matching path, sidebar, no agent, other agents, short rows
        assert_eq!(
            shared_row(
                &row(["1", "0", "codex", "codex", "1", "s", "%1", here]),
                &dir
            ),
            None
        );
        assert_eq!(
            shared_row(
                &row(["0", "1", "codex", "codex", "1", "s", "%1", here]),
                &dir
            ),
            None
        );
        assert_eq!(shared_row(&live("", "zsh", here), &dir), None);
        assert_eq!(shared_row(&live("gemini", "gemini", here), &dir), None);
        assert_eq!(shared_row("0\x1f0\x1fcodex", &dir), None);
        let _ = std::fs::remove_dir(&sub);
    }
}
