//! Real tmux regression for a sidebar that went away (#41): the session says
//! how to bring it back, and nothing is reopened behind the user's back.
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

/// Two test-only servers: `work` holds the managed session, `screen` is the
/// terminal of one attached client. Only the test's own sidebar receives a key.
struct Studio {
    dir: PathBuf,
}

impl Studio {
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
            "kh-{}-{stamp:x}-{}",
            std::process::id(),
            common::next_id()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let studio = Self { dir };
        let version = studio.command("tmux", "work").arg("-V").output();
        if matches!(&version, Err(e) if e.kind() == ErrorKind::NotFound) {
            common::skip("sidebar hint integration: tmux unavailable");
            return None;
        }
        Some(studio)
    }

    fn socket(&self, server: &str) -> PathBuf {
        self.dir.join(server)
    }

    fn command(&self, exe: &str, server: &str) -> Command {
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
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", &self.dir)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("TMPDIR", &self.dir)
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("KOVAN_LANGUAGE", "en")
            .env("PATH", search)
            .arg("-S")
            .arg(self.socket(server));
        command
    }

    fn run(&self, exe: &str, server: &str, args: &[&str]) -> String {
        let output = self.command(exe, server).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "{exe} {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim_end().into()
    }

    fn tmux(&self, args: &[&str]) -> String {
        self.run("tmux", "work", args)
    }

    /// The status line as tmux would draw it for the session's current window.
    fn status(&self) -> String {
        self.tmux(&[
            "display-message",
            "-p",
            "-t",
            "=garden:",
            "#{T:status-right}",
        ])
    }

    fn sidebars(&self) -> Vec<String> {
        self.tmux(&[
            "list-panes",
            "-t",
            "=garden:",
            "-F",
            "#{pane_id} #{?@kovan-sidebar,1,0}",
        ])
        .lines()
        .filter_map(|row| row.strip_suffix(" 1").map(str::to_owned))
        .collect()
    }

    fn eventually(&self, what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(8);
        while !done() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(40));
        }
    }

    /// Draws a client of `session` (on `work`) in session `screen` of the
    /// `screen` server and waits until tmux lists that client.
    fn attach(&self, screen: &str, session: &str) {
        let core = Path::new(KOVAN).parent().unwrap().parent().unwrap();
        let tmux = core.join("core").join("tmux");
        let tmux = if tmux.is_file() {
            tmux.to_str().unwrap().to_owned()
        } else {
            "tmux".to_owned()
        };
        let work = self.socket("work");
        let target = format!("={session}");
        self.run(
            "tmux",
            "screen",
            &[
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                screen,
                "-x",
                "110",
                "-y",
                "30",
                "/usr/bin/env",
                "-u",
                "TMUX",
                "-u",
                "TMUX_PANE",
                &tmux,
                "-S",
                work.to_str().unwrap(),
                "attach-session",
                "-t",
                &target,
            ],
        );
        self.eventually("the client to attach", || {
            !self
                .tmux(&["list-clients", "-t", &target, "-F", "#{client_name}"])
                .is_empty()
        });
    }

    /// What the client drawn in session `screen` shows right now.
    fn screen(&self, screen: &str) -> String {
        let target = format!("={screen}:");
        self.run("tmux", "screen", &["capture-pane", "-p", "-t", &target])
    }
}

#[test]
fn a_turkish_client_can_open_a_sidebar_on_an_english_server() {
    let Some(studio) = Studio::start() else {
        return;
    };
    studio.tmux(&[
        "-f",
        "/dev/null",
        "new-session",
        "-d",
        "-s",
        "garden",
        "-x",
        "104",
        "-y",
        "32",
        "/bin/cat",
    ]);
    let turkish = |args: &[&str]| {
        let result = studio
            .command(KOVAN, "work")
            .env("KOVAN_LANGUAGE", "tr")
            .args(["-t", "garden"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    turkish(&["open"]);
    studio.eventually("the Turkish sidebar", || {
        let Some(id) = studio.sidebars().into_iter().next() else {
            return false;
        };
        let pane = studio.tmux(&["capture-pane", "-p", "-t", &id]);
        pane.contains("ajanlar") && pane.contains("pencereler") && pane.contains("Tuşlar")
    });
    let report = turkish(&["board", "--print"]);
    for heading in [
        "GÖREV PANOSU",
        "YAPILACAK",
        "YAPILIYOR",
        "İNCELEME",
        "BİTTİ",
    ] {
        assert!(report.contains(heading), "{heading} in {report}");
    }
    let english = studio.run(KOVAN, "work", &["-t", "garden", "board", "--print"]);
    assert!(english.contains("TASK BOARD") && english.contains("REVIEW"));
    // The interactive board draws a different layout from the printed summary.
    let source = studio.socket("work");
    studio.run(
        "tmux",
        "screen",
        &[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            "screen",
            "-x",
            "76",
            "-y",
            "22",
            "/usr/bin/env",
            "-u",
            "TMUX",
            "-u",
            "TMUX_PANE",
            "KOVAN_LANGUAGE=tr",
            KOVAN,
            "-S",
            source.to_str().unwrap(),
            "-t",
            "garden",
            "board",
        ],
    );
    studio.eventually("the Turkish board and its controls", || {
        let view = studio.screen("screen");
        [
            "GÖREV PANOSU",
            "YAPILACAK",
            "YAPILIYOR",
            "İNCELEME",
            "BİTTİ",
            "q  Çık",
        ]
        .iter()
        .all(|word| view.contains(word))
    });
    assert_eq!(
        studio.tmux(&["show-environment", "-g", "KOVAN_LANGUAGE"]),
        "KOVAN_LANGUAGE=en"
    );
}

impl Drop for Studio {
    fn drop(&mut self) {
        for (server, session) in [
            ("screen", "=screen"),
            ("screen", "=screen2"),
            ("work", "=other"),
            ("work", "=garden"),
        ] {
            if fs::symlink_metadata(self.socket(server)).is_ok_and(|m| m.file_type().is_socket()) {
                let stopped = self
                    .command("tmux", server)
                    .args(["kill-session", "-t", session])
                    .output()
                    .is_ok_and(|out| out.status.success());
                if !stopped {
                    // #78: never leave a private server running under a root that is about to go.
                    let _ = self.command("tmux", server).arg("kill-server").output();
                }
            }
        }
        // #78: the private root (sockets, HOME, TMPDIR of the test) goes on every path; remove_root
        // retries and fails the test if it stays.
        common::remove_root(&self.dir);
    }
}

#[test]
fn a_window_without_its_sidebar_names_kovan_open() {
    let Some(studio) = Studio::start() else {
        return;
    };
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    let side = studio.sidebars();
    assert_eq!(side.len(), 1, "{side:?}");
    assert!(
        !studio.status().contains("kovan open"),
        "{}",
        studio.status()
    );
    // While it is there, the line names the keys that lead into it.
    let resize = |cells: &str| studio.tmux(&["resize-window", "-t", "=garden:", "-x", cells]);
    resize("110");
    assert!(
        studio.status().contains("Ctrl-b ←  Sidebar"),
        "{}",
        studio.status()
    );
    // In a narrow window it would push the way out of the session off the screen.
    resize("72");
    assert!(!studio.status().contains("Ctrl-b ←") && studio.status().contains("Ctrl-b d"));
    resize("110");
    let panes = studio.tmux(&["list-panes", "-s", "-t", "=garden:", "-F", "#{pane_id}"]);

    // Killed from outside: the sidebar process gets no chance to say anything.
    studio.tmux(&["kill-pane", "-t", &side[0]]);
    studio.eventually("the sidebar pane to go", || studio.sidebars().is_empty());
    let status = studio.status();
    assert!(status.contains("kovan open"), "no hint in: {status}");
    assert!(status.contains("Ctrl-b d"), "{status}");
    assert!(!status.contains("Ctrl-b ←"), "a way into nothing: {status}");
    // A hint only: no pane was created to replace the sidebar.
    let left = studio.tmux(&["list-panes", "-s", "-t", "=garden:", "-F", "#{pane_id}"]);
    assert_eq!(left.lines().count() + 1, panes.lines().count(), "{left}");

    // The named command brings it back and the hint goes away.
    studio.run(KOVAN, "work", &["-t", "garden", "open"]);
    assert_eq!(studio.sidebars().len(), 1);
    assert!(
        !studio.status().contains("kovan open"),
        "{}",
        studio.status()
    );
}

#[test]
fn closing_the_sidebar_tells_the_attached_client_how_to_reopen() {
    close_with("q");
}

/// The docs promise the hint for **q** and for **Esc** (#140 defect 3).
#[test]
fn closing_with_escape_tells_the_attached_client_too() {
    close_with("Escape");
}

fn close_with(key: &str) {
    let Some(studio) = Studio::start() else {
        return;
    };
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    let side = studio.sidebars();
    assert_eq!(side.len(), 1, "{side:?}");
    let core = Path::new(KOVAN).parent().unwrap().parent().unwrap();
    let tmux = core.join("core").join("tmux");
    let tmux = if tmux.is_file() {
        tmux.to_str().unwrap().to_owned()
    } else {
        "tmux".to_owned()
    };
    let work = studio.socket("work");
    studio.run(
        "tmux",
        "screen",
        &[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            "screen",
            "-x",
            "110",
            "-y",
            "30",
            "/usr/bin/env",
            "-u",
            "TMUX",
            "-u",
            "TMUX_PANE",
            &tmux,
            "-S",
            work.to_str().unwrap(),
            "attach-session",
            "-t",
            "=garden",
        ],
    );
    let screen = || studio.run("tmux", "screen", &["capture-pane", "-p", "-t", "=screen:"]);
    studio.eventually("the client to draw the sidebar", || {
        screen().contains("KOVAN") && screen().contains("agents")
    });
    assert!(!screen().contains("Sidebar closed"), "{}", screen());

    studio.tmux(&["send-keys", "-t", &side[0], key]);
    studio.eventually("the closing hint", || {
        screen().contains("Sidebar closed. Run kovan open to bring it back")
    });
    studio.eventually("the sidebar pane to go", || studio.sidebars().is_empty());
}

#[test]
fn resuming_adds_the_hint_only_to_an_untouched_status_line() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let option = || studio.tmux(&["show-options", "-v", "-t", "=garden:", "status-right"]);
    let set = |value: &str| studio.tmux(&["set-option", "-t", "=garden:", "status-right", value]);
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    // A session created before the hint existed carries exactly this line.
    let before = "#[fg=colour244]Ctrl-b d  Detach  #[fg=colour220]%H:%M ";
    set(before);
    studio.tmux(&["kill-pane", "-t", &studio.sidebars()[0]]);
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    assert!(option().contains("kovan open"), "{}", option());
    // `kovan start NAME` was already the explicit way back: it reopens the sidebar.
    assert_eq!(studio.sidebars().len(), 1);
    assert!(
        !studio.status().contains("kovan open"),
        "{}",
        studio.status()
    );
    // The line of alpha.6, which named no way into the sidebar, is KOVAN's own too.
    set(concat!(
        "#{?#{P:#{?@kovan-sidebar,#{?pane_dead,,1},}},,",
        "#[fg=colour220]kovan open#[fg=colour244]  Sidebar   }",
        "#[fg=colour244]Ctrl-b d  Detach  #[fg=colour220]%H:%M "
    ));
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    assert!(option().contains("Ctrl-b ←"), "{}", option());
    set("mine");
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    assert_eq!(option(), "mine");
}

/// Review round 2: the text and the length of the status line are separate
/// settings. A length the user chose survives a resume.
#[test]
fn resuming_keeps_a_status_length_the_user_chose() {
    let Some(studio) = Studio::start() else {
        return;
    };
    let option = |key: &str| studio.tmux(&["show-options", "-v", "-t", "=garden:", key]);
    let set = |key: &str, value: &str| studio.tmux(&["set-option", "-t", "=garden:", key, value]);
    let resume = || studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    let before = "#[fg=colour244]Ctrl-b d  Detach  #[fg=colour220]%H:%M ";
    resume();

    // Wide enough for the hint: the hint is added and 60 stays 60.
    set("status-right", before);
    set("status-right-length", "60");
    resume();
    assert_eq!(option("status-right-length"), "60");
    assert!(option("status-right").contains("kovan open"));

    // Too narrow for the hint: neither setting is touched.
    set("status-right", before);
    set("status-right-length", "30");
    resume();
    assert_eq!(option("status-right-length"), "30");
    // The helper drops the trailing space of tmux's answer.
    assert_eq!(option("status-right"), before.trim_end());

    // Still exactly what KOVAN wrote: both move together, as before.
    set("status-right-length", "38");
    resume();
    assert_eq!(option("status-right-length"), "48");
    assert!(option("status-right").contains("kovan open"));

    // The user's own text with KOVAN's old length: nothing is theirs to lose.
    set("status-right", "mine");
    set("status-right-length", "38");
    resume();
    assert_eq!(option("status-right"), "mine");
    assert_eq!(option("status-right-length"), "38");
}

/// Review round 2: a sidebar pane kept on screen after its process died
/// (remain-on-exit) still carries the marker. It is not a sidebar.
#[test]
fn a_dead_sidebar_pane_does_not_hide_the_hint() {
    let Some(studio) = Studio::start() else {
        return;
    };
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    let side = studio.sidebars();
    assert_eq!(side.len(), 1, "{side:?}");
    let pane = side[0].as_str();
    let dead = || studio.tmux(&["display-message", "-p", "-t", pane, "#{pane_dead}"]);
    // KOVAN switches remain-on-exit off for its sidebar pane. Someone turned it on.
    studio.tmux(&["set-option", "-p", "-t", pane, "remain-on-exit", "on"]);
    let pid = studio.tmux(&["display-message", "-p", "-t", pane, "#{pane_pid}"]);
    assert!(pid.parse::<u32>().is_ok_and(|pid| pid > 1), "{pid}");
    let killed = Command::new("kill").args(["-9", &pid]).status().unwrap();
    assert!(killed.success());
    studio.eventually("the sidebar process to die", || dead() == "1");
    // The marker is still there, on a pane that shows nothing.
    assert_eq!(studio.sidebars(), side);
    let status = studio.status();
    assert!(status.contains("kovan open"), "no hint in: {status}");

    // The named command opens a live sidebar and the hint goes away.
    studio.run(KOVAN, "work", &["-t", "garden", "open"]);
    assert_eq!(studio.sidebars().len(), 2);
    assert!(
        !studio.status().contains("kovan open"),
        "{}",
        studio.status()
    );
}

/// Review of #140, defect 2: the closing message is sent without `-c`. It must
/// reach the client of the sidebar's own session, also when another session of
/// the same server was used more recently.
#[test]
fn the_closing_hint_goes_to_the_client_of_its_own_session() {
    let Some(studio) = Studio::start() else {
        return;
    };
    studio.run(KOVAN, "work", &["start", "--detach", "garden"]);
    let side = studio.sidebars();
    assert_eq!(side.len(), 1, "{side:?}");
    studio.tmux(&["new-session", "-d", "-s", "other", "-x", "110", "-y", "30"]);
    studio.attach("screen", "garden");
    studio.eventually("the client to draw the sidebar", || {
        let screen = studio.screen("screen");
        screen.contains("KOVAN") && screen.contains("agents")
    });
    // Attached last: `other` is now the most recently used session.
    studio.attach("screen2", "other");

    studio.tmux(&["send-keys", "-t", &side[0], "q"]);
    studio.eventually("the closing hint on its own client", || {
        studio
            .screen("screen")
            .contains("Sidebar closed. Run kovan open to bring it back")
    });
    let other = studio.screen("screen2");
    assert!(!other.contains("Sidebar closed"), "{other}");
}

#[test]
fn a_strict_run_refuses_to_skip() {
    assert!(!common::strict(None));
    assert!(!common::strict(Some("".into())));
    assert!(!common::strict(Some("0".into())));
    assert!(common::strict(Some("1".into())));
}
