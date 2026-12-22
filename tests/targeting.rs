//! Real tmux regressions for a window that moves or gains a second session.
#![cfg(unix)]

mod common;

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

struct Server {
    socket: PathBuf,
    /// The private root `start` created (`<root>/sock` is the socket); the only path Drop removes (#78).
    root: PathBuf,
    sessions: Vec<&'static str>,
}

/// Copy a system program to `exe`, a path of the test's choosing. macOS kills a copied
/// platform binary at exec (SIGKILL: its Apple signature belongs to the system path), so
/// there the copy is re-signed ad hoc and runs as an ordinary program.
fn stand_in(program: &str, exe: &Path) {
    fs::copy(program, exe).unwrap();
    if cfg!(target_os = "macos") {
        let signed = Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(exe)
            .stderr(Stdio::null())
            .status();
        assert!(
            matches!(signed, Ok(status) if status.success()),
            "codesign could not re-sign {}",
            exe.display()
        );
    }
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
        let dir = base.join(format!(
            "kt-{}-{stamp:x}-{}",
            std::process::id(),
            common::next_id()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let server = Self {
            socket: dir.join("sock"),
            root: dir,
            sessions: Vec::new(),
        };
        let version = server.command("tmux").arg("-V").output();
        if matches!(&version,Err(e) if e.kind()==ErrorKind::NotFound) {
            eprintln!("SKIP targeting integration: tmux unavailable");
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

    fn session(&mut self, name: &'static str, window: &str) {
        self.tmux(&[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            name,
            "-n",
            window,
            "-x",
            "120",
            "-y",
            "30",
            "/bin/cat",
            "-u",
        ]);
        self.sessions.push(name);
    }

    fn open(&self) -> Output {
        self.command(KOVAN)
            .args(["-t", "origin", "open"])
            .output()
            .unwrap()
    }

    fn wait_for_sidebar(&self, side: &str, expected: &str, forbidden: &str) {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let frame = self.tmux(&["capture-pane", "-p", "-t", side]);
            assert!(
                !frame.contains(forbidden),
                "foreign pane in sidebar:\n{frame}"
            );
            if frame.contains(expected) {
                return;
            }
            assert!(
                Instant::now() < end,
                "missing {expected} in sidebar:\n{frame}"
            );
            thread::sleep(Duration::from_millis(40));
        }
    }
}

#[test]
fn accept_recovers_an_already_written_handoff() {
    let Some(mut server) = Server::start() else {
        common::skip("handoff recovery needs tmux");
        return;
    };
    server.session("origin", "source");
    server.tmux(&["new-window", "-d", "-t", "origin:", "/bin/cat", "-u"]);
    let cli = |args: &[&str]| {
        server
            .command(KOVAN)
            .env("XDG_STATE_HOME", &server.root)
            .args(["-t", "origin"])
            .args(args)
            .output()
            .unwrap()
    };
    checked(cli(&["task", "%0", "Review"]));
    let proposal = checked(cli(&["handoff", "%0", "%1", "--note", "Inspect", "--json"]));
    let item: serde_json::Value = serde_json::from_str(&proposal).unwrap();
    let id = item["id"].as_str().unwrap();
    // Reproduce the persisted intent and real pane title left by an
    // interruption after the write but before the final journal save.
    let journal = server.root.join("kovan/handoffs.json");
    let mut rows: serde_json::Value = serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
    rows[0]["state"] = "assigning".into();
    rows[0]["updated"] = 1.into();
    fs::write(&journal, serde_json::to_vec(&rows).unwrap()).unwrap();
    checked(cli(&["task", "%1", "Review"]));
    checked(cli(&["accept", id]));
    let saved: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["id"], id);
    assert_eq!(saved[0]["state"], "accepted");
    assert!(!cli(&["accept", id]).status.success());
}

#[test]
fn closing_session_does_not_hide_healthy_sessions() {
    let Some(mut server) = Server::start() else {
        common::skip("server inventory needs tmux");
        return;
    };
    server.session("healthy", "work");
    server.session("closing", "work");
    server.tmux(&["set-option", "-t", "closing", "@kovan-ending", "1"]);
    for verb in ["snapshot", "machine-inventory"] {
        let raw = checked(server.command(KOVAN).arg(verb).output().unwrap());
        let data: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let panes = data["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 1, "{verb}: {raw}");
        assert_eq!(panes[0]["pin"]["pane"], 0, "{verb}: {raw}");
    }
    assert!(!server
        .command(KOVAN)
        .args(["-t", "closing", "list"])
        .status()
        .unwrap()
        .success());
}

#[test]
fn wait_survives_a_silent_private_server_until_its_own_deadline() {
    use rustix::process::{kill_process, Pid, Signal};

    let Some(mut server) = Server::start() else {
        common::skip("wait recovery needs tmux");
        return;
    };
    let wait = |server: &Server, ms: &str| {
        server
            .command(KOVAN)
            .args([
                "wait",
                "%0",
                "--until",
                "unknown",
                "--timeout-ms",
                ms,
                "--json",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let missing = wait(&server, "20000").wait_with_output().unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    server.session("quiet", "work");
    let pid = server.tmux(&["display-message", "-pt", "%0", "#{pid}"]);
    let pid = Pid::from_raw(pid.parse().unwrap()).unwrap();
    // Ensure even a failed spawn resumes this private server before teardown.
    struct Resume(Pid);
    impl Drop for Resume {
        fn drop(&mut self) {
            kill_process(self.0, Signal::CONT).unwrap();
        }
    }
    kill_process(pid, Signal::STOP).unwrap();
    let resume = Resume(pid);
    let long = wait(&server, "20000");
    let short = wait(&server, "4000");
    thread::sleep(Duration::from_secs(5));
    drop(resume);
    let long = long.wait_with_output().unwrap();
    let short = short.wait_with_output().unwrap();
    let matched: serde_json::Value = serde_json::from_str(&checked(long)).unwrap();
    assert_eq!(matched["matched"], true);
    assert_eq!(short.status.code(), Some(124));
    let expired: serde_json::Value = serde_json::from_slice(&short.stdout).unwrap();
    assert_eq!(expired["timed_out"], true);
    assert!(expired["elapsed_ms"].as_u64().unwrap() >= 4000);
}

impl Drop for Server {
    fn drop(&mut self) {
        let mut ok = true;
        if fs::symlink_metadata(&self.socket).is_ok_and(|m| m.file_type().is_socket()) {
            for session in self.sessions.iter().rev() {
                let result = self
                    .command("tmux")
                    .args(["kill-session", "-t", &format!("={session}")])
                    .output();
                ok &= result.is_ok_and(|o| o.status.success());
            }
            if !ok {
                // #78: never unlink the socket under a live private server; stop that server first.
                let _ = self.command("tmux").arg("kill-server").output();
            }
        }
        // #78: the root this test created goes on every path (also a skip without tmux, or a failed
        // test); remove_root retries and fails the test if it stays.
        common::remove_root(&self.root);
        if !thread::panicking() {
            assert!(ok, "private test session teardown failed");
        }
    }
}

#[test]
fn preview_returns_a_bounded_read_only_tail_of_one_session_pane() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("origin", "base");
    let id = server.tmux(&[
        "new-window", "-d", "-P", "-F", "#{pane_id}", "-t", "origin:",
        "/bin/sh", "-c",
        "i=1; while [ $i -le 43 ]; do echo row-$i; i=$((i+1)); done; printf '%140s\\nlast' x; exec /bin/cat",
    ]);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !server
        .tmux(&["capture-pane", "-p", "-t", &id])
        .ends_with("last")
    {
        assert!(Instant::now() < deadline, "receiver did not produce output");
        thread::sleep(Duration::from_millis(20));
    }
    server.tmux(&["copy-mode", "-t", &id]);
    let state = || {
        server.tmux(&[
            "display-message",
            "-p",
            "-t",
            &id,
            "#{pane_in_mode}:#{window_active}:#{pane_pid}",
        ])
    };
    let before = state();
    assert!(before.starts_with("1:0:"));
    let preview = |args: &[&str]| {
        let output = server
            .command(KOVAN)
            .args(["-t", "origin", "preview", &id])
            .args(args)
            .output()
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&checked(output)).unwrap()
    };
    let implicit = server
        .command(KOVAN)
        .args(["preview", &id, "--json", "--lines", "1"])
        .output()
        .unwrap();
    let one: serde_json::Value = serde_json::from_str(&checked(implicit)).unwrap();
    assert_eq!(one["lines"], serde_json::json!(["last"]));
    assert_eq!(one["truncated"], true);
    let tail = preview(&["--json", "--lines", "2"]);
    assert_eq!(
        tail,
        serde_json::json!({"version":1,"pane":id,"lines":[format!("{:>140}", "x"),"last"],"truncated":true})
    );
    let default = preview(&["--json"]);
    assert_eq!(default["lines"].as_array().unwrap().len(), 40);
    assert_eq!(default["lines"][0], "row-6");
    assert_eq!(default["truncated"], true);
    let full = preview(&["--json", "--lines", "500"]);
    assert_eq!(full["lines"].as_array().unwrap().len(), 45);
    assert_eq!(full["truncated"], false);
    assert_eq!(preview(&["--json", "--lines", "45"]), full);
    assert_eq!(state(), before);
}

#[test]
fn preview_rejects_invalid_limits_and_out_of_scope_panes() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("origin", "base");
    server.session("peer", "foreign");
    let pane = |session| server.tmux(&["display-message", "-p", "-t", session, "#{pane_id}"]);
    let local = pane("origin:");
    let foreign = pane("peer:");
    let refuse = |id: &str, args: &[&str]| {
        let output = server
            .command(KOVAN)
            .args(["-t", "origin", "preview", id])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    };
    for limit in ["0", "501", "-1", "abc", "18446744073709551616"] {
        refuse(&local, &["--json", "--lines", limit]);
    }
    refuse(&local, &[]);
    refuse(&local, &["--json", "--lines"]);
    refuse(&local, &["--json", "--json"]);
    for id in [&foreign[..], "%99999999", "origin:", ""] {
        refuse(id, &["--json"]);
    }
    server.tmux(&["set-option", "-p", "-t", &local, "@kovan-sidebar", "1"]);
    refuse(&local, &["--json"]);
}

#[test]
fn a_server_removes_the_root_it_created_when_dropped() {
    // #78: Drop removes the stored root (not a path derived from the socket) on every path.
    let Some(server) = Server::start() else {
        return;
    };
    let root = server.root.clone();
    assert_eq!(server.socket, root.join("sock"));
    drop(server);
    assert!(!root.exists(), "{root:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn foreground_timeout_and_shell_chains_preserve_agent_hints() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("wrapped", "base");
    let executable = server.root.join("codex");
    stand_in("/bin/cat", &executable);
    let script = server.root.join("test-runner");
    fs::write(
        &script,
        "#!/bin/sh\ntimeout --foreground 20 \"$1\" -u\nexit $?\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let path = executable.to_str().unwrap();
    for (name, command) in [
        ("timer", vec!["timeout", "20", path, "-u"]),
        ("script", vec![script.to_str().unwrap(), path]),
        (
            "limit",
            vec![
                "timeout",
                "20",
                "timeout",
                "--foreground",
                "20",
                "timeout",
                "--foreground",
                "20",
                "timeout",
                "--foreground",
                "20",
                path,
                "-u",
            ],
        ),
        (
            "deep",
            vec![
                "timeout",
                "20",
                "timeout",
                "--foreground",
                "20",
                "timeout",
                "--foreground",
                "20",
                "timeout",
                "--foreground",
                "20",
                "timeout",
                "--foreground",
                "20",
                path,
                "-u",
            ],
        ),
        (
            "nested",
            vec![
                "bash",
                "-c",
                "sh -c 'timeout --foreground 20 \"$1\" -u; :' sh \"$1\"; :",
                "bash",
                path,
            ],
        ),
        (
            "separate",
            vec!["bash", "-c", "timeout 20 \"$1\" -u; :", "bash", path],
        ),
    ] {
        let mut args = vec!["new-window", "-d", "-t", "wrapped:", "-n", name];
        args.extend(command);
        server.tmux(&args);
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let text = checked(
            server
                .command(KOVAN)
                .args(["-t", "wrapped", "list"])
                .output()
                .unwrap(),
        );
        let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
        let row = |name: &str| {
            rows.iter()
                .find(|r| r["window"].as_str().unwrap().ends_with(name))
                .unwrap()
        };
        assert!(row(" separate")["agent"].is_null());
        assert!(row(" deep")["agent"].is_null());
        if [" timer", " script", " nested", " limit"]
            .iter()
            .all(|name| row(name)["agent"] == "codex")
        {
            break;
        }
        assert!(Instant::now() < deadline, "{text}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn native_version_requires_the_claude_install_path() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("origin", "base");
    for (dir, name) in [("claude/versions", "native"), ("unrelated", "control")] {
        let folder = server.root.join(dir);
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("2.1.220");
        stand_in("/bin/cat", &exe);
        server.tmux(&[
            "new-window",
            "-d",
            "-t",
            "origin:",
            "-n",
            name,
            exe.to_str().unwrap(),
            "-u",
        ]);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let text = checked(
            server
                .command(KOVAN)
                .args(["-t", "origin", "list"])
                .output()
                .unwrap(),
        );
        let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
        let native = rows
            .iter()
            .find(|r| r["window"].as_str().unwrap().ends_with(" native"))
            .unwrap();
        let control = rows
            .iter()
            .find(|r| r["window"].as_str().unwrap().ends_with(" control"))
            .unwrap();
        assert!(control["agent"].is_null());
        if native["agent"] == "claude" && control["name"].as_str().unwrap().starts_with("2.1.220 ")
        {
            break;
        }
        assert!(Instant::now() < deadline, "{text}");
        thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn linked_window_keeps_the_original_sidebar_inventory() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("origin", "shared");
    server.tmux(&[
        "new-window",
        "-d",
        "-t",
        "origin:",
        "-n",
        "origin-only",
        "/bin/cat",
        "-u",
    ]);
    checked(server.open());
    let panes = server.tmux(&[
        "list-panes",
        "-t",
        "origin:shared",
        "-F",
        "#{pane_id} #{@kovan-sidebar}",
    ]);
    let side = panes
        .lines()
        .find_map(|s| s.strip_suffix(" 1"))
        .expect("sidebar pane");
    server.wait_for_sidebar(side, "origin-only", "peer-only");

    server.session("peer", "peer-only");
    server.tmux(&["link-window", "-d", "-s", "origin:shared", "-t", "peer:"]);
    let peer = server.tmux(&["list-windows", "-t", "peer", "-F", "#{window_name}"]);
    assert!(peer.lines().any(|s| s == "shared") && peer.lines().any(|s| s == "peer-only"));
    // Demand a fresh frame. The pre-link screen must not satisfy the assertion.
    server.tmux(&[
        "set-option",
        "-p",
        "-t",
        "origin:origin-only",
        "@kovan-name",
        "OriginUpdated",
    ]);
    server.wait_for_sidebar(side, "OriginUpdated", "peer-only");
}

#[test]
fn open_refuses_a_window_moved_after_inventory() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("origin", "stay");
    let id = server.tmux(&[
        "new-window",
        "-P",
        "-F",
        "#{window_id}",
        "-t",
        "origin:",
        "-n",
        "transit",
        "/bin/cat",
        "-u",
    ]);
    server.session("peer", "other");
    // The hook moves exactly the target after the caller inspected it.
    server.tmux(&[
        "set-hook",
        "-t",
        "origin",
        "after-list-panes",
        "move-window -d -s origin:transit -t peer:",
    ]);
    let result = server.open();
    let moved = server.tmux(&[
        "display-message",
        "-p",
        "-t",
        "peer:transit",
        "#{window_id}",
    ]);
    assert_eq!(moved, id, "the test did not trigger the intended move");
    let panes = server.tmux(&[
        "list-panes",
        "-a",
        "-F",
        "#{session_name} #{window_name} #{?@kovan-sidebar,1,0}",
    ]);
    assert_eq!(panes.lines().count(), 3, "unexpected split:\n{panes}");
    assert!(
        panes.lines().all(|p| p.ends_with(" 0")),
        "unexpected sidebar:\n{panes}"
    );
    assert!(!result.status.success(), "stale target reported success");
}

#[cfg(target_os = "linux")]
#[test]
fn live_nested_shells_keep_foreground_codex_visible() {
    let Some(mut server) = Server::start() else {
        return;
    };
    server.session("depth", "base");
    let agent = server.root.join("codex");
    let launcher = server.root.join("node");
    stand_in("/bin/cat", &agent);
    stand_in("/bin/sh", &launcher);
    let script = server.root.join("nested.bash");
    fs::write(
        &script,
        r#"
if (( $1 > 1 )); then
    bash "$0" "$(($1-1))" "$2" "$3"
else
    "$2" -c '"$1" -u; :' node "$3"
fi
:
"#,
    )
    .unwrap();
    server.tmux(&[
        "new-window",
        "-d",
        "-t",
        "depth:",
        "-n",
        "stack",
        "bash",
        script.to_str().unwrap(),
        "6",
        launcher.to_str().unwrap(),
        agent.to_str().unwrap(),
    ]);
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let text = checked(
            server
                .command(KOVAN)
                .args(["-t", "depth", "list"])
                .output()
                .unwrap(),
        );
        let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
        let row = rows
            .iter()
            .find(|r| r["window"].as_str().unwrap().ends_with(" stack"))
            .unwrap();
        if row["agent"] == "codex" {
            assert_eq!(row["kind"], "agent");
            break;
        }
        assert!(Instant::now() < deadline, "{row}");
        thread::sleep(Duration::from_millis(50));
    }
}
