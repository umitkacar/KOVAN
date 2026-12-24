//! Home and a tmux server that stands still: its rows stay and read STALE, they are fresh when it goes on,
//! and they leave the list when it has ended. The server beside it is not touched by any of that.
//! The rail of an interactive desk keeps its rows, too, and `q` ends that desk.
#![cfg(unix)]

mod common;

use std::{
    env, fs,
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const KOVAN: &str = env!("CARGO_BIN_EXE_kovan");
/// What Home says when somebody wants to open a STALE row, and after an attempt that ran out of time.
const STILL: &str = "Server does not answer. Enter: try anyway";
const GAVE_UP: &str = "This server does not answer now. r retries.";
const EMPTY: &str = "No local sessions yet";
/// What Home says when it knows nothing of a server that does not answer.
const MISSING: &str = "A workspace could not be read. r retries.";

/// `default` and `kovan` are the two servers that Home looks at, `screen` is the terminal that shows Home.
struct Desk {
    dir: PathBuf,
    stopped: Option<String>,
}

impl Desk {
    fn start() -> Option<Self> {
        let mut base = env::temp_dir();
        // The path of a socket may have 103 bytes on macOS, and the server of a desk has a name of 40.
        if !base.is_absolute() || base.as_os_str().len() > 20 {
            base = PathBuf::from("/tmp");
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("ks-{}-{stamp:x}-{}", std::process::id(), common::next_id());
        let dir = base.join(name);
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let desk = Self { dir, stopped: None };
        let version = desk.command("tmux").arg("-V").output();
        if matches!(&version, Err(e) if e.kind() == ErrorKind::NotFound) {
            common::skip("still server: tmux unavailable");
            return None;
        }
        Some(desk)
    }

    fn command(&self, exe: &str) -> Command {
        let target = Path::new(KOVAN).parent().unwrap().parent().unwrap();
        let path = env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(target.join("core")).chain(env::split_paths(&path));
        let mut command = Command::new(exe);
        command
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .env("HOME", &self.dir)
            .env("XDG_STATE_HOME", &self.dir)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("TMUX_TMPDIR", &self.dir)
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("KOVAN_LANGUAGE", "en")
            .env("PATH", env::join_paths(dirs).unwrap());
        command
    }

    fn ask(&self, server: &str, args: &[&str]) -> Output {
        let mut command = self.command("tmux");
        command.args(["-L", server, "-f", "/dev/null"]).args(args);
        command.output().unwrap()
    }

    fn tmux(&self, server: &str, args: &[&str]) -> String {
        let output = self.ask(server, args);
        assert!(
            output.status.success(),
            "{server} {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim_end().into()
    }

    fn signal(&self, name: &str, pid: &str) {
        let done = self.command("kill").args([name, pid]).status().unwrap();
        assert!(done.success(), "kill {name} {pid}");
    }

    /// Opens Home in a terminal of its own.
    fn open(&self, screen: &str) {
        self.run(screen, &[]);
    }

    fn run(&self, screen: &str, args: &[&str]) {
        let size = ["-x", "100", "-y", "24"];
        let clean = ["/usr/bin/env", "-u", "TMUX", "-u", "TMUX_PANE", KOVAN];
        let start = ["new-session", "-d", "-s", screen];
        self.tmux(
            "screen",
            &[&start[..], &size[..], &clean[..], args].concat(),
        );
    }

    fn press(&self, screen: &str, keys: &[&str]) {
        let target = format!("={screen}:");
        self.tmux(
            "screen",
            &[&["send-keys", "-t", target.as_str()][..], keys].concat(),
        );
    }

    fn shown(&self, screen: &str) -> String {
        let target = format!("={screen}:");
        self.tmux("screen", &["capture-pane", "-p", "-t", &target])
    }

    /// The row of Home that names this window.
    fn row(&self, window: &str) -> Option<String> {
        self.shown("early")
            .lines()
            .find(|line| line.contains(window))
            .map(str::to_owned)
    }

    /// Asks Home to read again until `done`; a scan may take its whole budget of two seconds.
    fn eventually_in(&self, screen: &str, what: &str, done: impl Fn(&str) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        let target = format!("={screen}:");
        loop {
            let shown = self.shown(screen);
            if done(&shown) {
                return;
            }
            assert!(Instant::now() < end, "no {what}:\n{shown}");
            self.tmux("screen", &["send-keys", "-t", &target, "r"]);
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn eventually(&self, what: &str, done: impl Fn() -> bool) {
        self.eventually_in("early", what, |_| done());
    }

    /// Waits without a key: a key would make the view draw again.
    fn until(&self, screen: &str, what: &str, done: impl Fn(&str) -> bool) {
        let end = Instant::now() + Duration::from_secs(12);
        loop {
            let shown = self.shown(screen);
            if done(&shown) {
                return;
            }
            assert!(Instant::now() < end, "no {what}:\n{shown}");
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn fresh(&self, window: &str) -> bool {
        self.row(window).is_some_and(|row| !row.contains("STALE"))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(pid) = self.stopped.take() {
            let _ = self.command("kill").args(["-CONT", &pid]).status();
        }
        for (server, session) in [
            ("screen", "early"),
            ("screen", "late"),
            ("screen", "desk"),
            ("screen", "beside"),
            ("default", "lively"),
            ("kovan", "quiet"),
            ("kovan", "second"),
            ("kovan", "stays"),
        ] {
            self.ask(server, &["kill-session", "-t", &format!("={session}")]);
        }
        common::remove_root(&self.dir);
    }
}

#[test]
fn a_server_that_stands_still_keeps_its_rows_until_it_answers_or_ends() {
    let Some(mut desk) = Desk::start() else {
        return;
    };
    for (server, session, window) in [
        ("default", "lively", "goes-on"),
        ("kovan", "quiet", "stands-still"),
    ] {
        desk.tmux(
            server,
            &["new-session", "-d", "-s", session, "-n", window, "/bin/cat"],
        );
    }
    desk.open("early");
    desk.eventually("both rows", || {
        desk.fresh("goes-on") && desk.fresh("stands-still")
    });

    let pid = desk.tmux(
        "kovan",
        &["display-message", "-p", "-t", "=quiet:", "#{pid}"],
    );
    desk.signal("-STOP", &pid);
    desk.stopped = Some(pid.clone());
    desk.eventually("row that reads STALE", || {
        desk.row("stands-still")
            .is_some_and(|row| row.contains("STALE"))
    });
    // It stays over several scans, and the other server is read as ever.
    for _ in 0..12 {
        desk.tmux("screen", &["send-keys", "-t", "=early:", "r"]);
        thread::sleep(Duration::from_millis(500));
        let row = desk.row("stands-still").expect("the row has left the list");
        assert!(row.contains("STALE"), "{row}");
        assert!(desk.fresh("goes-on"));
    }
    // Enter does not leave Home for a server that will not answer.
    desk.press("early", &["End", "Enter"]);
    for step in 0..20 {
        thread::sleep(Duration::from_millis(200));
        let shown = desk.shown("early");
        assert!(shown.contains(STILL), "{step}:\n{shown}");
        assert!(shown.contains("stands-still") && shown.contains("goes-on"));
    }
    // Another Enter tries all the same, since the server could be only slow. This one is not: tmux gives up.
    desk.press("early", &["Enter"]);
    let end = Instant::now() + Duration::from_secs(20);
    while !desk.shown("early").contains(GAVE_UP) {
        assert!(Instant::now() < end, "{}", desk.shown("early"));
        thread::sleep(Duration::from_millis(100));
    }
    // Whoever opens Home only now has no row of it to see, and reads that something is missing.
    // Before the first reading is there, Home does not say that nothing runs.
    desk.open("late");
    let end = Instant::now() + Duration::from_secs(20);
    let mut reads = false;
    loop {
        let shown = desk.shown("late");
        assert!(!shown.contains(EMPTY), "{shown}");
        reads |= shown.contains("Loading terminals");
        if shown.contains("goes-on") {
            break;
        }
        assert!(Instant::now() < end, "no first reading:\n{shown}");
        thread::sleep(Duration::from_millis(50));
    }
    assert!(reads, "Home did not say that it reads");
    desk.eventually_in("late", "sentence about the missing server", |shown| {
        shown.contains("goes-on") && shown.contains(MISSING) && !shown.contains("stands-still")
    });

    desk.signal("-CONT", &pid);
    desk.stopped = None;
    desk.eventually("fresh row", || desk.fresh("stands-still"));
    desk.eventually_in("late", "list of both servers", |shown| {
        shown.contains("stands-still") && !shown.contains(MISSING) && !shown.contains("STALE")
    });
    // The same row opens as ever.
    assert!(!desk.shown("early").contains(STILL));
    desk.press("late", &["End", "Enter"]);
    desk.eventually_in("late", "view of the session", |shown| {
        shown.contains("[quiet]") && !shown.contains("Workspaces")
    });

    desk.tmux("kovan", &["kill-session", "-t", "=quiet"]);
    desk.eventually("list without the ended server", || {
        desk.row("stands-still").is_none() && desk.fresh("goes-on")
    });
}

#[test]
fn a_desk_beside_a_server_that_stands_still_keeps_its_rows_and_ends_with_q() {
    let Some(mut desk) = Desk::start() else {
        return;
    };
    let quiet = ["new-session", "-d", "-s", "quiet", "-n", "stands-still"];
    desk.tmux("kovan", &[&quiet[..], &["/bin/cat"]].concat());
    let second = ["new-session", "-d", "-s", "second", "-n", "beside-it"];
    desk.tmux("kovan", &[&second[..], &["/bin/cat"]].concat());
    // A session that stays: the server of the screens does not end with the desk.
    desk.tmux("screen", &["new-session", "-d", "-s", "beside", "/bin/cat"]);
    let args = ["-L", "kovan", "-t", "quiet", "desk", "--interactive"];
    desk.run("desk", &args);
    // The rail is on the left. The same name stands in the status line of the terminal on the right.
    let row = |shown: &str, state: &str| {
        shown
            .lines()
            .filter_map(|line| line.split_once('│'))
            .any(|(rail, _)| rail.contains("stands-still") && rail.contains(state))
    };
    let end = Instant::now() + Duration::from_secs(20);
    while !row(&desk.shown("desk"), "SHELL") {
        assert!(Instant::now() < end, "{}", desk.shown("desk"));
        thread::sleep(Duration::from_millis(100));
    }
    desk.press("desk", &["F9"]);

    let pid = ["display-message", "-p", "-t", "=quiet:", "#{pid}"];
    let pid = desk.tmux("kovan", &pid);
    desk.signal("-STOP", &pid);
    desk.stopped = Some(pid.clone());
    desk.eventually_in("desk", "row that reads STALE", |shown| {
        assert!(row(shown, ""), "the row has left the rail:\n{shown}");
        row(shown, "STALE")
    });
    // A pane that is chosen by the search does not open now. The rail names the key that helps, and it does help.
    let wait_for = |words: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !desk.shown("desk").contains(words) {
            assert!(Instant::now() < end, "no {words}:\n{}", desk.shown("desk"));
            thread::sleep(Duration::from_millis(100));
        }
    };
    desk.press("desk", &["/"]);
    desk.press("desk", &["-l", "beside-it"]);
    desk.press("desk", &["Enter"]);
    wait_for("No answer. Try Enter.");
    assert!(!desk.shown("desk").contains("[second]"));
    desk.signal("-CONT", &pid);
    desk.press("desk", &["Enter"]);
    wait_for("[second]");
    desk.press("desk", &["F9"]);
    desk.eventually_in("desk", "fresh row", |shown| row(shown, "SHELL"));

    // Whoever wants to leave gets out, although the server says nothing.
    desk.signal("-STOP", &pid);
    desk.press("desk", &["q"]);
    let end = Instant::now() + Duration::from_secs(20);
    let there = ["has-session", "-t", "=desk"];
    while desk.ask("screen", &there).status.success() {
        assert!(Instant::now() < end, "q does not end the desk");
        thread::sleep(Duration::from_millis(100));
    }
}

/// While the rail waits for an answer, somebody presses a key and the window grows: it finds both at once.
#[test]
fn a_rail_sees_that_its_window_has_grown_when_a_key_comes_with_it() {
    let Some(mut desk) = Desk::start() else {
        return;
    };
    for (session, window) in [("quiet", "stands-still"), ("second", "beside-it")] {
        let new = ["new-session", "-d", "-s", session, "-n", window, "/bin/cat"];
        desk.tmux("kovan", &new);
    }
    desk.tmux("screen", &["new-session", "-d", "-s", "beside", "/bin/cat"]);
    let args = ["-L", "kovan", "-t", "quiet", "desk", "--interactive"];
    desk.run("desk", &args);
    // The last row of the rail holds its keys.
    let fills = |rows: usize| {
        move |shown: &str| {
            let last = shown.lines().nth(rows - 1);
            last.and_then(|line| line.split_once('│'))
                .is_some_and(|(rail, _)| !rail.trim().is_empty())
        }
    };
    desk.until("desk", "list", |shown| {
        shown.contains("beside-it") && fills(24)(shown)
    });
    let pid = ["display-message", "-p", "-t", "=quiet:", "#{pid}"];
    let pid = desk.tmux("kovan", &pid);
    desk.press("desk", &["F9"]);
    desk.press("desk", &["/"]);
    desk.press("desk", &["-l", "beside-it"]);
    desk.until("desk", "search", |shown| shown.contains("/ beside-it"));

    desk.signal("-STOP", &pid);
    desk.stopped = Some(pid);
    // The opening waits three seconds for this server. The key comes first, then the size.
    desk.press("desk", &["Enter"]);
    thread::sleep(Duration::from_millis(500));
    desk.press("desk", &["BSpace"]);
    thread::sleep(Duration::from_millis(300));
    let grow = ["resize-window", "-t", "=desk:", "-x", "100", "-y", "34"];
    desk.tmux("screen", &grow);
    thread::sleep(Duration::from_secs(3));
    desk.until("desk", "rail as high as its window", fills(34));
}

/// Without a name the desk takes the session that was used last. Another one may begin while it opens.
#[test]
fn a_desk_opens_while_another_session_begins() {
    let Some(desk) = Desk::start() else {
        return;
    };
    // One session stays on each server, so that neither ends between two rounds.
    desk.tmux("screen", &["new-session", "-d", "-s", "beside", "/bin/cat"]);
    desk.tmux("kovan", &["new-session", "-d", "-s", "stays", "/bin/cat"]);
    // The moment between two questions is short, so it is met more than once.
    for round in 0..5 {
        let quiet = ["new-session", "-d", "-s", "quiet", "-n", "stands-still"];
        desk.tmux("kovan", &[&quiet[..], &["/bin/cat"]].concat());
        desk.run("desk", &["-L", "kovan", "desk"]);
        let mut start = desk.command(KOVAN);
        start.args(["-L", "kovan", "start", "--detach", "second"]);
        assert!(start.output().unwrap().status.success());
        let end = Instant::now() + Duration::from_secs(20);
        let there = ["has-session", "-t", "=desk"];
        loop {
            let stands = desk.ask("screen", &there).status.success();
            assert!(stands, "the desk ended while it opened, round {round}");
            if desk.shown("desk").contains("stands-still") {
                break;
            }
            assert!(Instant::now() < end, "{}", desk.shown("desk"));
            thread::sleep(Duration::from_millis(50));
        }
        desk.press("desk", &["q"]);
        while desk.ask("screen", &there).status.success() {
            assert!(Instant::now() < end, "q does not end the desk");
            thread::sleep(Duration::from_millis(50));
        }
        for session in ["=quiet", "=second"] {
            desk.tmux("kovan", &["kill-session", "-t", session]);
        }
    }
}
