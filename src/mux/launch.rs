//! Start one new terminal from an explicit user action. Never type into an existing pane.
use super::{home, journal, valid_id, Mux};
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
}
