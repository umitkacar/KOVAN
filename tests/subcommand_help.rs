#![cfg(unix)]

use std::process::Command;

#[test]
fn targeted_help_needs_no_live_server() {
    let socket = format!("kovan-no-server-{}", std::process::id());
    for command in ["list", "preview", "desk", "inbox", "save-workspace"] {
        for flag in ["--help", "-h"] {
            let run = |targeted| {
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_kovan"));
                if targeted {
                    cmd.args(["-L", &socket, "-t", "missing"]);
                }
                cmd.env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .args([command, flag])
                    .output()
                    .unwrap()
            };
            let expected = run(false);
            assert!(expected.status.success(), "{command}: {expected:?}");
            let actual = run(true);
            assert_eq!(actual, expected, "{command} {flag}");
        }
    }
}

/// #68: `desk --help` and `board --help` printed the global help with rc 1, and
/// `start --help` treated `--help` as a session name. Each prints its own usage, rc 0.
#[test]
fn subcommand_help_prints_that_command_and_exits_zero() {
    let root = std::env::temp_dir().join(format!("kovan-help-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for command in [
        "desk", "board", "start", "wait", "history", "launch", "observe",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_kovan"))
            .args([command, "--help"])
            .env("TMUX_TMPDIR", &root)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{command}: {output:?}");
        assert!(
            stdout.contains(&format!("kovan {command}")),
            "{command}: {stdout}"
        );
        assert!(
            !stdout.contains("Kovan • a local agent sidebar"),
            "{command}: global help"
        );
    }
    let _ = std::fs::remove_dir(&root);
}
