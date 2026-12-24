//! Check only our own install. Never attach to an existing socket or run an agent.
use serde::Serialize;
use std::{
    borrow::Cow,
    env, fs,
    io::{self, IsTerminal, Read},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

#[derive(Serialize)]
struct Check {
    id: &'static str,
    status: &'static str,
    message: Cow<'static, str>,
    fix: &'static str,
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn lookup(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join(name))
        .find(|p| executable(p))
}

fn probe(args: &[&str]) -> io::Result<String> {
    let mut child = Command::new(crate::core_path())
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let Some(status) = child.wait_timeout(Duration::from_secs(3))? else {
        let _ = child.kill();
        child.wait()?;
        return Err(io::ErrorKind::TimedOut.into());
    };
    if !status.success() {
        return Err(io::Error::other("core failed"));
    }
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(256)
        .read_to_string(&mut output)?;
    Ok(output.trim().to_owned())
}

fn smoke() -> io::Result<()> {
    // Fixed-width suffix, independent of PID length. Exclusive mkdir below
    // must succeed before any tmux command can use this path.
    let mut nonce = [0; 4];
    fs::File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let root = env::temp_dir().join(format!("kv{:08x}", u32::from_ne_bytes(nonce)));
    let socket = root.join("s");
    // TMPDIR cannot contain NUL. Check the native sun_path byte capacity,
    // including room for the terminator, without binding a socket.
    std::os::unix::net::SocketAddr::from_pathname(&socket)
        .map_err(|_| rustix::io::Errno::NAMETOOLONG)?;
    let path = socket
        .to_str()
        .filter(|s| socket.is_absolute() && !s.ends_with(';'))
        .ok_or_else(|| io::Error::other("invalid socket path"))?;
    fs::DirBuilder::new().mode(0o700).create(&root)?;
    let result = probe(&[
        "-S",
        path,
        "-f",
        "/dev/null",
        "new-session",
        "-d",
        "-s",
        "probe",
        "-x",
        "80",
        "-y",
        "24",
        "/bin/cat",
        "-u",
    ])
    .and_then(|_| {
        probe(&[
            "-N",
            "-S",
            path,
            "list-panes",
            "-t",
            "=probe:",
            "-F",
            "#{session_name} #{pane_dead}",
        ])
    });
    let closed = probe(&["-N", "-S", path, "kill-session", "-t", "=probe"]);
    if result? != "probe 0" {
        return Err(io::Error::other("probe failed"));
    }
    closed?;
    // A detached tmux server can leave a socket node after its last session.
    // This is the unique probe socket in the private directory created above.
    use std::os::unix::fs::FileTypeExt;
    if socket
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
    {
        if let Err(e) = fs::remove_file(&socket) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
    }
    fs::remove_dir(root)
}

pub(crate) fn run(flags: &[&str]) -> io::Result<()> {
    if flags == ["--help"] || flags == ["-h"] {
        println!("kovan doctor [--json] [--smoke]   (alias: check-up)\nDefault checks are read-only. --smoke exercises a temporary tmux session.\nExit 0: runtime ready. Exit 1: required check failed. Optional tools never block startup.");
        return Ok(());
    }
    if flags.iter().any(|f| !matches!(*f, "--json" | "--smoke")) {
        return Err(io::Error::other("usage: kovan doctor [--json] [--smoke]"));
    }
    let mut checks = vec![];
    let core = crate::core_path();
    let fix = "Reinstall the matching KOVAN and tmux package in a fresh prefix.";
    let problem = if !core.is_file() {
        Some("Bundled tmux is missing")
    } else if !executable(core) {
        Some("Bundled tmux is not executable")
    } else {
        match probe(&["-V"]) {
            Ok(v) if v == "tmux 3.8a" => None,
            Ok(_) => Some("Wrong tmux version"),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Some("tmux version check timed out"),
            Err(_) => Some("tmux could not start. Check runtime libraries and permissions"),
        }
    };
    checks.push(Check {
        id: "core",
        status: if problem.is_some() { "fail" } else { "pass" },
        message: problem.unwrap_or("tmux 3.8a starts").into(),
        fix: if problem.is_some() { fix } else { "" },
    });
    let exe = env::current_exe()?.canonicalize()?;
    let same = lookup("kovan")
        .and_then(|p| p.canonicalize().ok())
        .is_some_and(|p| p == exe);
    checks.push(Check {
        id:"path",status:if same{"pass"}else{"info"},
        message:if same{"Shell resolves this installation"}else{"Bare kovan is missing or resolves another entry point"}.into(),
        fix:if same{""}else{"Use the full path or put this bin directory first on PATH. Wrappers may also cause this notice."}
    });
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    checks.push(Check {
        id: "terminal",
        status: if tty { "pass" } else { "info" },
        message: if tty {
            "Interactive terminal"
        } else {
            "Non-interactive input or output"
        }
        .into(),
        fix: if tty {
            ""
        } else {
            "Run the desktop demo in a terminal. JSON commands work in pipes."
        },
    });
    for (id, help) in [
        ("claude", "Install Claude Code to launch Claude."),
        ("codex", "Install Codex CLI to launch Codex."),
        ("git", "Install Git for local change review."),
        ("gh", "Install GitHub CLI for pull requests."),
        ("ssh", "Install OpenSSH for remote hosts."),
    ] {
        let found = lookup(id).is_some();
        checks.push(Check {
            id,
            status: if found { "pass" } else { "optional" },
            message: if found {
                "Found on PATH"
            } else {
                "Not on PATH"
            }
            .into(),
            fix: if found { "" } else { help },
        });
    }
    // The names that KOVAN knows are gone since its start. Names alone: a value can be a key.
    let names = env::vars_os().filter_map(|(name, _)| name.into_string().ok());
    let strange = crate::of_a_session::unknown(names);
    if !strange.is_empty() {
        checks.push(Check {
            id: "session",
            status: "info",
            message: format!("An agent's session may be passed on: {}", strange.join(", ")).into(),
            fix: "Start KOVAN from a terminal of your own and not from an agent, and report these names.",
        });
    }
    if flags.contains(&"--smoke") {
        let (status, message, fix) = match problem.is_none().then(smoke) {
            Some(Ok(())) => ("pass", "Isolated tmux session opened, read and closed", ""),
            Some(Err(e))
                if e.raw_os_error() == Some(rustix::io::Errno::NAMETOOLONG.raw_os_error()) =>
            {
                (
                    "fail",
                    "TMPDIR path is too long for the isolated tmux socket",
                    "Retry with a shorter temporary directory, for example TMPDIR=/tmp.",
                )
            }
            _ => (
                "fail",
                "Isolated session unavailable",
                "Check the core first, then retry with TMPDIR=/tmp.",
            ),
        };
        checks.push(Check {
            id: "smoke",
            status,
            message: message.into(),
            fix,
        });
    }
    let ready = !checks.iter().any(|c| c.status == "fail");
    let version = env!("CARGO_PKG_VERSION");
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    if flags.contains(&"--json") {
        println!(
            "{}",
            serde_json::json!({"schema":1,"version":version,"os":os,"arch":arch,"ready":ready,"checks":checks})
        );
    } else {
        println!(
            "KOVAN {version}   {os} / {arch}\nClient  {}\nCore    {}\n",
            exe.display(),
            core.display()
        );
        for c in checks {
            println!("{:8} {:10} {}", c.status.to_uppercase(), c.id, c.message);
            if !c.fix.is_empty() {
                println!("                    {}", c.fix);
            }
        }
        println!(
            "\n{}",
            if ready {
                "Runtime ready. Try kovan demo."
            } else {
                "Repair required."
            }
        );
    }
    if !ready {
        std::process::exit(1);
    }
    Ok(())
}
