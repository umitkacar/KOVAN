//! Real tmux regression: an OSC 9;4 progress bar reaches the classifier (#57).
#![cfg(unix)]

use std::{
    env, fs,
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, FileTypeExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const KOVAN: &str = env!("CARGO_BIN_EXE_kovan");
const SESSION: &str = "progress";

struct Server {
    socket: PathBuf,
}

fn checked(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

impl Server {
    fn start() -> Option<Self> {
        let mut base = env::temp_dir();
        if !base.is_absolute() || base.as_os_str().len() > 55 {
            base = PathBuf::from("/tmp");
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join(format!("kp-{}-{stamp:x}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let server = Self {
            socket: dir.join("sock"),
        };
        let version = server.command("tmux").arg("-V").output();
        if matches!(&version, Err(e) if e.kind() == ErrorKind::NotFound) {
            eprintln!("SKIP progress integration: tmux unavailable");
            return None;
        }
        checked(version.unwrap());
        Some(server)
    }

    fn command(&self, exe: &str) -> Command {
        let dir = self.socket.parent().unwrap();
        let core = Path::new(KOVAN)
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("core");
        let path = env::var_os("PATH").unwrap_or_default();
        let search = env::join_paths(std::iter::once(core).chain(env::split_paths(&path))).unwrap();
        let mut command = Command::new(exe);
        command
            .current_dir(dir)
            .stdin(Stdio::null())
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .env("HOME", dir)
            .env("XDG_CONFIG_HOME", dir)
            .env("TMPDIR", dir)
            .env("PATH", search)
            .arg("-S")
            .arg(&self.socket);
        command
    }

    fn tmux(&self, args: &[&str]) -> String {
        checked(self.command("tmux").args(args).output().unwrap())
    }

    /// A pane that emits `sequence` once and then only holds its terminal open.
    /// Several program arguments make tmux exec the program without a shell of its own.
    fn pane(&self, create: &[&str], sequence: &str) -> String {
        let script = format!("printf '{sequence}'; exec cat -u");
        let mut args = create.to_vec();
        args.extend(["-P", "-F", "#{pane_id}", "/bin/sh", "-c", &script]);
        let id = self.tmux(&args);
        self.tmux(&["set-option", "-p", "-t", &id, "@kovan-agent", "kiro"]);
        id
    }

    fn list(&self) -> serde_json::Value {
        let out = self
            .command(KOVAN)
            .args(["-t", SESSION, "list"])
            .output()
            .unwrap();
        serde_json::from_str(&checked(out)).unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if !fs::symlink_metadata(&self.socket).is_ok_and(|m| m.file_type().is_socket()) {
            return;
        }
        let result = self
            .command("tmux")
            .args(["kill-session", "-t", &format!("={SESSION}")])
            .output();
        if !thread::panicking() {
            assert!(
                result.is_ok_and(|o| o.status.success()),
                "private test session teardown failed"
            );
        }
    }
}

#[test]
fn a_progress_bar_set_by_the_pane_reaches_the_classifier() {
    let Some(server) = Server::start() else {
        return;
    };
    // Kiro's manifest reads an indeterminate bar (OSC 9;4;3) as working.
    let busy = server.pane(
        &[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            SESSION,
            "-x",
            "80",
            "-y",
            "24",
        ],
        r"\033]9;4;3\033\\",
    );
    // A pane that never set a bar gives no progress evidence at all.
    let quiet = server.pane(&["new-window", "-d", "-t", &format!("{SESSION}:")], "");

    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let state = server.tmux(&["display-message", "-p", "-t", &busy, "#{pane_pb_state}"]);
        if state == "indeterminate" {
            break;
        }
        assert!(Instant::now() < end, "tmux never saw the bar: {state:?}");
        thread::sleep(Duration::from_millis(40));
    }

    let rows = server.list();
    let row = |id: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id)
            .unwrap_or_else(|| panic!("{id} missing in {rows}"))
    };
    let pair = |id: &str| {
        (
            row(id)["state"].as_str().unwrap().to_owned(),
            row(id)["detail"].as_str().unwrap().to_owned(),
        )
    };
    assert_eq!(row(&busy)["agent"], "kiro");
    assert_eq!(
        pair(&busy),
        ("working".into(), "osc_progress_working".into()),
        "{rows}"
    );
    assert_eq!(
        pair(&quiet),
        ("unknown".into(), "no_match".into()),
        "{rows}"
    );
}
