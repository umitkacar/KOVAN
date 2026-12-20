#![cfg(unix)]

use std::process::Command;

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
