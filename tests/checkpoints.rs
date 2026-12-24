//! Exercise the real command with private state and two unrelated tmux servers.
#![cfg(unix)]
mod common;

use std::fs::{self, File};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

fn private() -> common::Root {
    let root = std::env::temp_dir().join(format!(
        "kv-cp-{}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    common::Root(root)
}

fn command(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kovan"));
    cmd.env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("KOVAN_CHECKPOINTS")
        .env("HOME", dir)
        .env("XDG_STATE_HOME", dir)
        .env("SHELL", "/bin/sh");
    cmd
}

fn checked(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{cmd:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn make(dir: &Path, leaf: &str, age: u64) -> PathBuf {
    let path = dir.join(leaf);
    fs::write(&path, "sensitive data").unwrap();
    File::open(&path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(age))
        .unwrap();
    path
}

struct Server(PathBuf);

impl Server {
    fn tmux(&self) -> Command {
        let mut cmd = Command::new("tmux");
        cmd.env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .arg("-S")
            .arg(&self.0);
        cmd
    }

    fn start(root: &Path, socket: &str) -> Self {
        let server = Self(root.join(socket));
        checked(
            server
                .tmux()
                .env("HOME", root)
                .env("XDG_STATE_HOME", root)
                .env_remove("KOVAN_CHECKPOINTS")
                .args([
                    "-f",
                    "/dev/null",
                    "new-session",
                    "-d",
                    "-s",
                    "studio",
                    "-x",
                    "140",
                    "-y",
                    "30",
                    "/bin/cat",
                ]),
        );
        server
    }

    fn identity(&self) -> String {
        checked(
            self.tmux()
                .args(["display-message", "-p", "#{start_time}-#{pid}"]),
        )
        .trim()
        .to_owned()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.tmux().args(["kill-session", "-t", "=studio"]).output();
    }
}

#[test]
fn cleanup_is_explicit_and_preserves_every_unrelated_entry() {
    let root = private();
    let live = Server::start(&root.0, "live");
    let gone = Server::start(&root.0, "gone");
    let live_id = live.identity();
    let dead_id = gone.identity();
    drop(gone);
    // tmux can return from the last kill-session before its server exits.
    let pid = rustix::process::Pid::from_raw(dead_id.split_once('-').unwrap().1.parse().unwrap())
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while rustix::process::test_kill_process(pid) != Err(rustix::io::Errno::SRCH) {
        assert!(std::time::Instant::now() < deadline, "server still present");
        std::thread::sleep(Duration::from_millis(20));
    }
    let dir = root.0.join("kovan");
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let age = 8 * 86400;
    // Backdate the start fields along with the files while retaining real PIDs.
    let old = format!(
        "workspace-v1-auto-abcdef12-100-{}-private",
        dead_id.split_once('-').unwrap().1
    );
    let current = format!(
        "workspace-v1-auto-12345678-100-{}-live",
        live_id.split_once('-').unwrap().1
    );
    let expired = make(&dir, &format!("{old}.json"), age);
    let partial = make(&dir, &format!("{old}.4321.tmp"), 3700);
    // The small file beside a checkpoint goes and stays by the same rules.
    let beside = make(&dir, &format!("{old}.agents"), age);
    // One whose checkpoint is gone, on a socket of its own: it is no layout that somebody could lose.
    let orphan = make(
        &dir,
        &format!("{}.agents", old.replace("abcdef12", "99999999")),
        age,
    );
    let beside_partial = make(&dir, &format!("{old}.agents.4321.tmp"), 3700);
    let keep = [
        make(&dir, &format!("{current}.json"), age),
        make(&dir, &format!("{current}.4321.tmp"), age),
        make(&dir, &format!("{current}.agents"), age),
        make(&dir, "workspace-v1-manual.agents", age),
        make(&dir, &format!("{old}-young.json"), 6 * 86400),
        make(&dir, &format!("{old}.4322.tmp"), 3590),
        make(&dir, &format!("{old}-later.json"), 0),
        make(&dir, "workspace-v1-manual.json", age),
        make(&dir, "workspace-v1-manual.4321.tmp", age),
        make(&dir, "handoffs.json", age),
        make(&dir, "flow-v1.json", age),
        make(&dir, "workspace-v1-auto-bad-123-44-x.json", age),
        make(&dir, &format!("{old}.tmp"), age),
        make(&dir, &format!("{old}.json.bak"), age),
        make(&dir, "workspace-v1-auto-abcdef12-123-0-x.json", age),
        make(&root.0, &format!("{old}.json"), age),
    ];
    let folder = dir.join(format!("{old}-dir.json"));
    fs::create_dir(&folder).unwrap();
    let nested = make(&folder, &format!("{old}.json"), age);
    let run = |args: &[&str]| checked(command(&root.0).arg("checkpoints").args(args));
    let list = run(&[]);
    assert!(
        list.contains("154 bytes") && list.contains("age") && list.contains("11 files"),
        "{list}"
    );
    let preview = run(&["--clean"]);
    assert!(preview.contains("Would remove 5"), "{preview}");
    assert!(!preview.contains("last saved layout"), "{preview}");
    for report in [&list, &preview] {
        assert!(
            !report.contains("private") && !report.contains("sensitive") && !report.contains('/')
        );
    }
    for args in [vec!["--apply"], vec!["--clean", "--apply", "extra"]] {
        assert!(!command(&root.0)
            .arg("checkpoints")
            .args(args)
            .output()
            .unwrap()
            .status
            .success());
    }
    assert!(expired.exists() && partial.exists());
    assert!(run(&["--clean", "--apply"]).contains("Removed 5"));
    assert!(!beside.exists() && !beside_partial.exists() && !orphan.exists());
    assert!(!expired.exists() && !partial.exists());
    for path in keep.iter().chain([&nested]) {
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "sensitive data",
            "{path:?}"
        );
    }
    assert!(run(&["--clean", "--apply"]).contains("Removed 0"));
}

#[test]
fn cleanup_keeps_files_predating_the_recorded_server() {
    let root = private();
    let dir = root.0.join("kovan");
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let mut child = Command::new("/usr/bin/true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for start in [now - 86400, now + 86400] {
        for suffix in ["json", "42.tmp"] {
            make(
                &dir,
                &format!("workspace-v1-auto-1234abcd-{start}-{pid}-demo.{suffix}"),
                8 * 86400,
            );
        }
    }
    let out = checked(command(&root.0).args(["checkpoints", "--clean", "--apply"]));
    assert!(out.contains("Removed 0"), "{out}");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
}

#[test]
fn preview_counts_last_layouts_per_socket_not_per_file() {
    let root = private();
    let dir = root.0.join("kovan");
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let mut child = Command::new("/usr/bin/true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    let stale = 8 * 86400;
    for (hash, suffix, age) in [
        ("11111111", "one.json", stale),
        ("11111111", "two.json", stale),
        ("22222222", "one.json", stale),
        ("22222222", "two.json", 0),
        ("33333333", "one.42.tmp", stale),
        ("44444444", "one.json", stale),
        ("44444444", "two.42.tmp", 0),
    ] {
        make(
            &dir,
            &format!("workspace-v1-auto-{hash}-100-{pid}-{suffix}"),
            age,
        );
    }
    let preview = checked(command(&root.0).args(["checkpoints", "--clean"]));
    assert!(preview.contains("Would remove 5"), "{preview}");
    assert!(
        preview.contains("last saved layout of 2 sockets"),
        "{preview}"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 7);
}

#[test]
fn opening_again_without_off_resumes_saving_on_the_same_server() {
    let root = private();
    let server = Server(root.0.join("switch"));
    checked(
        command(&root.0)
            .env("KOVAN_CHECKPOINTS", "off")
            .arg("-S")
            .arg(&server.0)
            .args(["start", "--detach", "studio"]),
    );
    let before = server.identity();
    let panes = checked(
        server
            .tmux()
            .args(["list-panes", "-F", "#{pane_id} #{@kovan-sidebar}"]),
    );
    let side = panes
        .lines()
        .find_map(|row| row.strip_suffix(" 1"))
        .unwrap();
    checked(server.tmux().args(["kill-pane", "-t", side]));
    checked(
        command(&root.0)
            .arg("-S")
            .arg(&server.0)
            .args(["-t", "studio", "open"]),
    );
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let dir = root.0.join("kovan");
    while !fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with("-studio.json"))
    {
        assert!(
            std::time::Instant::now() < until,
            "saving stayed disabled after reopening"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(server.identity(), before);
}

#[test]
fn no_directory_created_and_public_storage_refused() {
    let root = private();
    let dir = root.0.join("kovan");
    assert!(checked(command(&root.0).arg("checkpoints")).contains("0 files"));
    assert!(!dir.exists());
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let old = make(
        &dir,
        "workspace-v1-auto-12345678-100-2147483647-a.json",
        8 * 86400,
    );
    assert!(!command(&root.0)
        .args(["checkpoints", "--clean", "--apply"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(old.exists());
}

#[test]
fn start_prunes_only_its_socket_and_recovery_retires_its_source() {
    let root = private();
    let dir = root.0.join("kovan");
    let first = Server::start(&root.0, "prior");
    checked(
        command(&root.0)
            .arg("-S")
            .arg(&first.0)
            .args(["-t", "studio", "open"]),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    let saved = loop {
        if let Some(p) = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|s| s == "json"))
        {
            break p;
        }
        assert!(std::time::Instant::now() < deadline, "no automatic save");
        std::thread::sleep(Duration::from_millis(50));
    };
    let name = saved
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .strip_prefix("workspace-v1-")
        .unwrap();
    let hash = name.split('-').nth(1).unwrap();
    drop(first);
    let mut earlier = Vec::new();
    for start in 1..=5 {
        earlier.push(make(
            &dir,
            &format!("workspace-v1-auto-{hash}-{start}-123-studio.json"),
            8 * 86400,
        ));
    }
    let stale_partial = make(
        &dir,
        &format!("workspace-v1-auto-{hash}-1-123-studio.456.tmp"),
        7200,
    );
    let other = if hash == "00000000" {
        "ffffffff"
    } else {
        "00000000"
    };
    let other_saved = make(
        &dir,
        &format!("workspace-v1-auto-{other}-1-123-studio.json"),
        8 * 86400,
    );
    let other_partial = make(
        &dir,
        &format!("workspace-v1-auto-{other}-1-123-studio.456.tmp"),
        7200,
    );
    let next = Server(root.0.join("prior"));
    checked(
        command(&root.0)
            .arg("-S")
            .arg(&next.0)
            .args(["start", "--detach", "studio"]),
    );
    // The actual checkpoint plus the two most recent fixtures survive.
    assert!(saved.exists());
    assert!(earlier[..3].iter().all(|path| !path.exists()));
    assert!(earlier[3..].iter().all(|path| path.exists()));
    assert!(!stale_partial.exists());
    assert!(other_saved.exists() && other_partial.exists());
    let recovery = Server(root.0.join("fresh"));
    checked(command(&root.0).arg("-S").arg(&recovery.0).args([
        "recover-workspace",
        name,
        "studio",
    ]));
    assert!(!saved.exists());
    assert!(other_saved.exists() && other_partial.exists());
}

#[test]
fn off_on_an_existing_server_keeps_manual_save_available() {
    let root = private();
    let server = Server::start(&root.0, "existing");
    let run = |args: &[&str]| {
        checked(
            command(&root.0)
                .env("KOVAN_CHECKPOINTS", "off")
                .arg("-S")
                .arg(&server.0)
                .args(["-t", "studio"])
                .args(args),
        )
    };
    run(&["open"]);
    run(&["save-workspace", "manual"]);
    let dir = root.0.join("kovan");
    assert!(dir.join("workspace-v1-manual.json").is_file());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert!(checked(
        server
            .tmux()
            .args(["list-panes", "-F", "#{@kovan-sidebar}"])
    )
    .lines()
    .any(|s| s == "1"));
}
