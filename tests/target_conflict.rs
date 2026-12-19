#![cfg(unix)]

use std::process::Command;

/// #77: `-t SESSION inbox --all` is an argument conflict. It must be reported as
/// such even when the named server does not exist, before any socket lookup.
#[test]
fn target_and_all_conflict_is_reported_before_any_server_lookup() {
    let root = std::env::temp_dir().join(format!("kovan-conflict-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kovan"))
        .args([
            "-L",
            "kovan-no-such-server-77",
            "-t",
            "studio",
            "inbox",
            "--all",
        ])
        .env("TMUX_TMPDIR", &root)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir(&root);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("choose either -t SESSION or --all"),
        "stderr: {stderr}"
    );
}
