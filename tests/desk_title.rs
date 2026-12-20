//! Real tmux regression for the desk window title (#32): it names the pane
//! shown on the right after a stable prefix, and is restored on close.
#![cfg(unix)]

mod common;

use std::{
    env, fs,
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, FileTypeExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const KOVAN: &str = env!("CARGO_BIN_EXE_kovan");
const PREFIX: &str = "KOVAN • Desk";

/// libtest hides the output of a passing test, so a skipped run and a real
/// pass look the same in a log. Set `KOVAN_TEST_STRICT=1` where the result is
/// used as evidence: a missing prerequisite then fails the test (#139 D2).
const STRICT: &str = "KOVAN_TEST_STRICT";

fn strict(flag: Option<std::ffi::OsString>) -> bool {
    flag.is_some_and(|value| !value.is_empty() && value != "0")
}

fn skip(why: &str) {
    assert!(
        !strict(env::var_os(STRICT)),
        "{STRICT} is set and this test cannot run: {why}"
    );
    eprintln!("SKIP {why}");
}

/// Three test-only servers, as in tests/desk.sh: `screen` plays the terminal
/// emulator, `work` is the source and the desk starts its own private layout.
/// The source runs only `cat`. Keys go to the desk rail, never to a source pane.
struct Studio {
    dir: PathBuf,
}

fn private_root(stamp: u128) -> PathBuf {
    let mut base = env::temp_dir();
    if !base.is_absolute() || base.as_os_str().len() > 55 {
        base = PathBuf::from("/tmp");
    }
    // Parallel tests can share a clock tick. Reserve each name atomically.
    for suffix in 0..100 {
        let dir = base.join(format!("kd-{}-{stamp:x}-{suffix}", std::process::id()));
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return dir,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("cannot create test root {dir:?}: {e}"),
        }
    }
    panic!("all temporary names in use")
}

#[test]
fn identical_clock_ticks_get_distinct_roots() {
    let first = common::Root(private_root(42));
    let second = common::Root(private_root(42));
    assert_ne!(first.0, second.0);
    for dir in [&first.0, &second.0] {
        assert!(dir.is_dir());
        assert!(dir.join("screen").as_os_str().len() < 104);
    }
}

impl Studio {
    fn start() -> Option<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = private_root(stamp);
        let studio = Self { dir };
        let version = studio.command("work").arg("-V").output();
        if matches!(&version, Err(e) if e.kind() == ErrorKind::NotFound) {
            skip("desk title integration: tmux unavailable");
            return None;
        }
        Some(studio)
    }

    fn socket(&self, server: &str) -> String {
        self.dir.join(server).to_str().unwrap().to_owned()
    }

    fn command(&self, server: &str) -> Command {
        let core = Path::new(KOVAN)
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("core");
        let path = env::var_os("PATH").unwrap_or_default();
        let search = env::join_paths(std::iter::once(core).chain(env::split_paths(&path))).unwrap();
        let mut command = Command::new("tmux");
        command
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .env_remove("KOVAN_OBSERVER")
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", &self.dir)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("TMPDIR", &self.dir)
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("PATH", search)
            .arg("-S")
            .arg(self.socket(server));
        command
    }

    fn tmux(&self, server: &str, args: &[&str]) -> String {
        let output = self.command(server).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "tmux {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim_end().into()
    }

    /// The title the desk asked the terminal emulator to show.
    fn title(&self) -> String {
        self.tmux(
            "screen",
            &["display-message", "-p", "-t", "=screen:", "#{pane_title}"],
        )
    }

    /// False once the command started by `launch` has exited.
    fn running(&self) -> bool {
        let dead = ["display-message", "-p", "-t", "=screen:", "#{pane_dead}"];
        self.tmux("screen", &dead) == "0"
    }

    /// Starts `command` in the `screen` terminal and returns the title that
    /// terminal had before. The command is held back until that title has been
    /// read, so a fast desk can never be mistaken for the original (#32 r2).
    fn launch(&self, command: &[&str]) -> String {
        let go = self.dir.join("go");
        let go = go.to_str().unwrap();
        let mut held = vec!["-f", "/dev/null", "new-session", "-d", "-s", "screen"];
        held.extend(["-x", "140", "-y", "32", "/bin/sh", "-c"]);
        held.extend([r#"until [ -e "$0" ]; do sleep 0.05; done; exec "$@""#, go]);
        held.extend(["/usr/bin/env", "-u", "TMUX", "-u", "TMUX_PANE"]);
        held.extend(command);
        self.tmux("screen", &held);
        self.tmux(
            "screen",
            &["set-option", "-t", "=screen:", "remain-on-exit", "on"],
        );
        let before = self.title();
        assert!(!before.starts_with("KOVAN"), "{before}");
        fs::write(go, "").unwrap();
        before
    }

    fn screen(&self) -> String {
        self.tmux("screen", &["capture-pane", "-p", "-t", "=screen:"])
    }

    fn keys(&self, keys: &[&str]) {
        let mut args = vec!["send-keys", "-t", "=screen:"];
        args.extend(keys);
        self.tmux("screen", &args);
    }

    fn eventually(&self, what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(
                Instant::now() < end,
                "timed out waiting for {what}; title {:?}; screen:\n{}",
                self.title(),
                self.screen()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        for (server, sessions) in [
            ("screen", &["=screen"][..]),
            ("work", &["=studio", "=other"]),
        ] {
            if !fs::symlink_metadata(self.socket(server)).is_ok_and(|m| m.file_type().is_socket()) {
                continue;
            }
            for session in sessions {
                let _ = self
                    .command(server)
                    .args(["kill-session", "-t", session])
                    .output();
            }
        }
        // #78: the test's own root (sockets, HOME, TMPDIR) goes too (#139 review D7).
        common::remove_root(&self.dir);
    }
}

#[test]
fn desk_title_follows_the_shown_pane_and_is_restored_on_close() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let cat = ["-x", "100", "-y", "24", "/bin/cat", "-u"];
    let mut first = vec!["-f", "/dev/null", "new-session", "-d", "-s", "studio"];
    first.extend(["-n", "first"]);
    first.extend(cat);
    studio.tmux("work", &first);
    // A window name is free text: tmux formats and a separator must stay literal.
    let mut second = vec!["new-session", "-d", "-s", "other", "-n", "100%H ##{pid}\\;"];
    second.extend(cat);
    studio.tmux("work", &second);
    let name = studio.tmux(
        "work",
        &["display-message", "-p", "-t", "=other:", "#{window_name}"],
    );
    assert_eq!(name, "100%H #{pid};");

    let work = studio.socket("work");
    let before = studio.launch(&[KOVAN, "-S", &work, "-t", "studio", "desk", "--interactive"]);

    studio.eventually("the rail", || studio.screen().contains("KOVAN"));
    let shown = format!("{PREFIX} — studio / first");
    studio.eventually(&shown, || studio.title() == shown);

    // Choose the pane of the other session from the rail.
    studio.keys(&["F9"]);
    thread::sleep(Duration::from_millis(150));
    studio.keys(&["/", "100"]);
    studio.eventually("the search", || studio.screen().contains("/ 100"));
    studio.keys(&["Enter"]);
    let shown = format!("{PREFIX} — other / 100%H #{{pid}}");
    studio.eventually(&shown, || studio.title() == shown);

    // The source client is moved by someone else: the title still follows.
    let client = studio.tmux("work", &["list-clients", "-F", "#{client_name}"]);
    assert_eq!(client.lines().count(), 1, "{client}");
    studio.tmux("work", &["switch-client", "-c", &client, "-t", "=studio:"]);
    let shown = format!("{PREFIX} — studio / first");
    studio.eventually(&shown, || studio.title() == shown);

    // Closing the desk gives the terminal its own title back.
    studio.keys(&["F9"]);
    thread::sleep(Duration::from_millis(150));
    studio.keys(&["q"]);
    studio.eventually("the restored title", || studio.title() == before);
    assert!(studio
        .tmux("work", &["list-clients", "-F", "#{client_name}"])
        .is_empty());
}

#[test]
fn a_launcher_can_name_the_stable_prefix() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let mut first = vec!["-f", "/dev/null", "new-session", "-d", "-s", "studio"];
    first.extend(["-n", "first", "-x", "100", "-y", "24", "/bin/cat", "-u"]);
    studio.tmux("work", &first);
    let work = studio.socket("work");
    studio.launch(&[
        "KOVAN_DESK_TITLE=KOVAN • Operator\x1b]2;x",
        KOVAN,
        "-S",
        &work,
        "-t",
        "studio",
        "desk",
        "--interactive",
    ]);
    let shown = "KOVAN • Operator]2;x — studio / first";
    studio.eventually(shown, || studio.title() == shown);
    // Close the desk, so its private server does not outlive the test (#139 review D7).
    studio.keys(&["F9"]);
    thread::sleep(Duration::from_millis(150));
    studio.keys(&["q"]);
    studio.eventually("the desk to close", || !studio.running());
}

/// The title follows a window switch made outside the desk, in a session
/// with more than one window (#139 review D3).
#[test]
fn desk_title_follows_a_foreign_window_switch() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let mut first = vec!["-f", "/dev/null", "new-session", "-d", "-s", "studio"];
    first.extend(["-n", "first", "-x", "100", "-y", "24", "/bin/cat", "-u"]);
    studio.tmux("work", &first);
    let second = [
        "new-window",
        "-d",
        "-t",
        "=studio:",
        "-n",
        "second",
        "/bin/cat",
        "-u",
    ];
    studio.tmux("work", &second);
    let work = studio.socket("work");
    let before = studio.launch(&[KOVAN, "-S", &work, "-t", "studio", "desk", "--interactive"]);
    let shown = format!("{PREFIX} — studio / first");
    studio.eventually(&shown, || studio.title() == shown);

    studio.tmux("work", &["select-window", "-t", "=studio:second"]);
    let shown = format!("{PREFIX} — studio / second");
    studio.eventually(&shown, || studio.title() == shown);
    studio.tmux("work", &["select-window", "-t", "=studio:first"]);
    let shown = format!("{PREFIX} — studio / first");
    studio.eventually(&shown, || studio.title() == shown);

    studio.keys(&["F9"]);
    thread::sleep(Duration::from_millis(150));
    studio.keys(&["q"]);
    studio.eventually("the restored title", || studio.title() == before);
}

/// A launcher that finds its window by title keeps its own name on the
/// operator desk: `KOVAN_DESK_TITLE` replaces the product prefix there too.
#[test]
fn the_operator_desk_keeps_a_launcher_prefix_and_restores_the_title() {
    use std::os::unix::fs::PermissionsExt;
    let Some(studio) = Studio::start() else {
        return;
    };
    let mut first = vec!["-f", "/dev/null", "new-session", "-d", "-s", "studio"];
    first.extend(["-n", "first", "-x", "100", "-y", "24", "/bin/cat", "-u"]);
    studio.tmux("work", &first);
    let work = studio.socket("work");

    // Operator keyboard access needs an installation with a grant for this
    // exact socket, as in tests/desk.sh.
    let core = Path::new(KOVAN).parent().unwrap().parent().unwrap();
    let core = core.join("core/tmux");
    if !core.is_file() {
        skip("operator desk title: no bundled tmux core");
        return;
    }
    let prefix = studio.dir.join("install");
    let lib = prefix.join("lib/kovan");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    fs::create_dir_all(&lib).unwrap();
    let bin = prefix.join("bin/kovan");
    fs::copy(KOVAN, &bin).unwrap();
    fs::copy(core, lib.join("tmux")).unwrap();
    let feed = studio.dir.join("observations.json");
    fs::write(
        lib.join("activity.toml"),
        format!("socket = \"{work}\"\nfile = \"{}\"\n", feed.display()),
    )
    .unwrap();
    let grant = lib.join("operator.toml");
    fs::write(&grant, format!("socket = \"{work}\"\nkeyboard = true\n")).unwrap();
    fs::set_permissions(&grant, fs::Permissions::from_mode(0o600)).unwrap();
    let groups = studio.dir.join("groups.toml");
    fs::write(&groups, "[[group]]\nname=\"Local\"\nsession=\"studio\"\n").unwrap();

    let before = studio.launch(&[
        "KOVAN_DESK_TITLE=KOVAN • Teams",
        bin.to_str().unwrap(),
        "-S",
        &work,
        "-t",
        "studio",
        "desk",
        "--operator",
        "--groups",
        groups.to_str().unwrap(),
    ]);
    studio.eventually("the rail", || studio.screen().contains("KOVAN"));
    studio.eventually("the operator title", || {
        studio.title().starts_with("KOVAN • Teams — ")
    });
    let title = studio.title();
    assert!(title.ends_with(" / first"), "{title}");
    assert!(!title.contains("Desk"), "{title}");
    assert_eq!(
        studio
            .tmux("work", &["list-clients", "-F", "#{client_name}"])
            .lines()
            .count(),
        1
    );

    // The operator layout starts on the rail, so `q` goes to the rail. F9
    // from the rail would wrap to the terminal on the right.
    studio.keys(&["q"]);
    studio.eventually("the restored title", || studio.title() == before);
    let typed = studio.tmux("work", &["capture-pane", "-p", "-t", "=studio:"]);
    assert!(typed.is_empty(), "{typed}");
    assert!(studio
        .tmux("work", &["list-clients", "-F", "#{client_name}"])
        .is_empty());
}

/// Plain `kovan desk` is the rail-only monitor. It starts no private layout
/// and attaches no client, so the terminal keeps the title it had (#139 D1).
#[test]
fn the_rail_only_desk_leaves_the_window_title_alone() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let mut first = vec!["-f", "/dev/null", "new-session", "-d", "-s", "studio"];
    first.extend(["-n", "first", "-x", "100", "-y", "24", "/bin/cat", "-u"]);
    studio.tmux("work", &first);
    let work = studio.socket("work");
    let before = studio.launch(&[KOVAN, "-S", &work, "-t", "studio", "desk"]);
    studio.eventually("the monitor", || !studio.screen().trim().is_empty());
    // A title would arrive with the first refresh. Watch well past it.
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        assert!(studio.running(), "the desk exited:\n{}", studio.screen());
        assert_eq!(studio.title(), before);
        thread::sleep(Duration::from_millis(50));
    }
    // Observers never attach: there is no source client whose pane to name.
    assert!(studio
        .tmux("work", &["list-clients", "-F", "#{client_name}"])
        .is_empty());
}

#[test]
fn a_strict_run_refuses_to_skip() {
    assert!(!strict(None));
    assert!(!strict(Some("".into())));
    assert!(!strict(Some("0".into())));
    assert!(strict(Some("1".into())));
}
