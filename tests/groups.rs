//! Real tmux integration for the read-only Home grouping view.
#![cfg(unix)]

mod common;

use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Deserialize)]
struct Group {
    group: Option<String>,
    session: String,
    panes: Vec<Pane>,
}

#[derive(Deserialize)]
struct Pane {
    id: String,
}

struct Studio {
    root: PathBuf,
    socket: PathBuf,
}

fn output(command: &mut Command) -> String {
    let result = command.output().expect("launch test command");
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn private_root(stamp: u128) -> PathBuf {
    // Parallel tests can have identical timestamps on systems where the clock ticks in microseconds.
    // So no name is given twice, also not after its folder is gone: a test that looks whether its
    // root was removed must not find the root of another one there.
    let mut base = env::temp_dir();
    if !base.is_absolute() || base.as_os_str().len() > 55 {
        base = PathBuf::from("/tmp");
    }
    let name = format!("kg-{}-{stamp:x}-{}", std::process::id(), common::next_id());
    let path = base.join(name);
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&path) {
        panic!("cannot create test root {path:?}: {e}");
    }
    path
}

#[test]
fn a_name_does_not_come_back_when_its_root_is_gone() {
    let first = private_root(7);
    drop(common::Root(first.clone()));
    let second = common::Root(private_root(7));
    assert_ne!(first, second.0);
}

#[test]
fn identical_clock_ticks_get_distinct_roots() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros();
    let first = common::Root(private_root(stamp));
    let second = common::Root(private_root(stamp));
    assert_ne!(first.0, second.0);
    for dir in [&first.0, &second.0] {
        assert!(dir.join("sock").as_os_str().len() < 104);
    }
}

impl Studio {
    fn start() -> Option<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros();
        let root = private_root(nonce);
        let socket = root.join("sock");
        let studio = Self { root, socket };
        let check = studio.command("tmux").arg("-V").output();
        if matches!(&check, Err(e) if e.kind() == ErrorKind::NotFound) {
            eprintln!("SKIP groups integration: tmux is not installed");
            return None;
        }
        assert!(check.unwrap().status.success(), "tmux version check failed");
        // Multiple program arguments make tmux exec cat directly. Neither
        // pane needs shell input or an agent to participate in grouping.
        studio.tmux(&[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            "studio",
            "-n",
            "one",
            "/bin/cat",
            "-u",
        ]);
        studio.tmux(&[
            "new-window",
            "-d",
            "-t",
            "studio:",
            "-n",
            "one-more",
            "/bin/cat",
            "-u",
        ]);
        Some(studio)
    }

    fn command(&self, executable: &str) -> Command {
        let mut cmd = Command::new(executable);
        let core = PathBuf::from(env!("CARGO_BIN_EXE_kovan"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("core");
        let inherited = env::var_os("PATH").unwrap_or_default();
        let path = env::join_paths(std::iter::once(core).chain(env::split_paths(&inherited)))
            .expect("valid tmux search path");
        cmd.current_dir(&self.root)
            .stdin(Stdio::null())
            .env("PATH", path)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", &self.root)
            .env("TMPDIR", &self.root)
            .arg("-S")
            .arg(&self.socket);
        cmd
    }

    fn tmux(&self, args: &[&str]) -> String {
        output(self.command("tmux").args(args))
    }

    fn focus(&self) -> String {
        self.tmux(&[
            "display-message",
            "-p",
            "-t",
            "studio:",
            "#{window_id} #{pane_id}",
        ])
    }

    fn pane(&self, window: &str) -> String {
        self.tmux(&[
            "display-message",
            "-p",
            "-t",
            &format!("studio:={window}"),
            "#{pane_id}",
        ])
    }

    fn groups(&self, config: &str) -> BTreeMap<String, Option<String>> {
        let file = self.root.join("groups.toml");
        fs::write(&file, config).unwrap();
        let before = self.focus();
        let json = output(
            self.command(env!("CARGO_BIN_EXE_kovan"))
                .args(["home", "--groups"])
                .arg(file)
                .arg("--json"),
        );
        assert_eq!(self.focus(), before, "Home changed window or pane focus");
        let mut assignments = BTreeMap::new();
        for group in serde_json::from_str::<Vec<Group>>(&json).unwrap() {
            assert_eq!(group.session, "studio");
            for pane in group.panes {
                assert!(
                    assignments
                        .insert(pane.id.clone(), group.group.clone())
                        .is_none(),
                    "duplicate pane {} in {json}",
                    pane.id
                );
            }
        }
        assert_eq!(assignments.len(), 2, "{json}");
        assignments
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let mut ok = true;
        if fs::symlink_metadata(&self.socket).is_ok_and(|m| m.file_type().is_socket()) {
            let teardown = self
                .command("tmux")
                .args(["kill-session", "-t", "=studio"])
                .output();
            ok = teardown.is_ok_and(|out| out.status.success());
            if !ok {
                // #78: never unlink the socket under a live private server; stop that server first.
                let _ = self.command("tmux").arg("kill-server").output();
            }
        }
        // #78: the private root (socket, HOME, TMPDIR of the test) goes on every path; remove_root
        // retries and fails the test if it stays.
        common::remove_root(&self.root);
        if !std::thread::panicking() {
            assert!(ok, "test session teardown failed");
        }
    }
}

const DESIGN: &str = r#"
[[group]]
name = "Design"
session = "studio"
windows = ["one"]
"#;

#[test]
fn a_test_root_goes_when_its_guard_drops_also_after_a_failed_assert() {
    // #78: the guard removes the root on a normal drop and while a test panics.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros();
    let path = private_root(stamp);
    let kept = path.clone();
    drop(common::Root(path));
    assert!(!kept.exists(), "{kept:?}");
    let path = private_root(stamp);
    let kept = path.clone();
    let failed = std::panic::catch_unwind(move || {
        let _root = common::Root(path);
        panic!("planted test failure");
    });
    assert!(failed.is_err());
    assert!(!kept.exists(), "{kept:?}");
}

#[test]
fn a_studio_removes_its_private_root_when_dropped() {
    // #78: the root (socket, HOME, TMPDIR) of a tmux studio is gone after the studio drops.
    let Some(studio) = Studio::start() else {
        return;
    };
    let root = studio.root.clone();
    assert!(root.join("sock").exists());
    drop(studio);
    assert!(!root.exists(), "{root:?}");
}

#[test]
fn exact_window_names_do_not_drop_or_capture_similar_names() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let one = studio.pane("one");
    let more = studio.pane("one-more");
    assert_ne!(one, more);
    let mapped = studio.groups(DESIGN);
    assert_eq!(mapped[&one].as_deref(), Some("Design"));
    assert_ne!(mapped[&more].as_deref(), Some("Design"));

    let both = format!("{DESIGN}\n[[group]]\nname='QA'\nsession='studio'\nwindows=['one-more']");
    let mapped = studio.groups(&both);
    assert_eq!(mapped[&one].as_deref(), Some("Design"));
    assert_eq!(mapped[&more].as_deref(), Some("QA"));
}

#[test]
fn session_catchall_preserves_specific_window_assignment() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let config = format!("{DESIGN}\n[[group]]\nname='Other'\nsession='studio'");
    let mapped = studio.groups(&config);
    assert_eq!(mapped[&studio.pane("one")].as_deref(), Some("Design"));
    assert_eq!(mapped[&studio.pane("one-more")].as_deref(), Some("Other"));
}
