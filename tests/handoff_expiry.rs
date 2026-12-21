// Issue #23: an expired handoff is refused by `kovan accept` before any tmux write, still reads
// "expired" in history, and can still be cancelled. Needs no tmux server: both refusals happen
// before kovan talks to tmux, and a bare cancel works after server exit.
mod common;

use std::{
    env, fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    process::{Command, Output},
};

/// A private state root, created atomically and removed when dropped, also after a failed
/// assert (#78: the roots used to stay in the temp directory).
struct StateDir(PathBuf);

impl Drop for StateDir {
    fn drop(&mut self) {
        common::remove_root(&self.0);
    }
}

fn state_dir(tag: &str) -> StateDir {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = env::temp_dir().join(format!(
        "kovan-handoff-{tag}-{}-{nanos}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let dir = root.join("kovan");
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    // Created at 1000 ms after the epoch: far past any expiry limit.
    let record = r#"[{"id":"h1","session":"lab","from":"%0","to":"%1","task":"test","note":"n","stage":"build","state":"pending","created":1000,"updated":1000,"target":{"server":"1:1","session_id":"$1","window":"@1","pid":1},"parent":null}]"#;
    let file = dir.join("handoffs.json");
    fs::write(&file, record).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    StateDir(root)
}

fn kovan(state: &StateDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kovan"))
        .env("XDG_STATE_HOME", &state.0)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("KOVAN_HANDOFF_EXPIRE_HOURS")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn an_expired_handoff_is_refused_shown_expired_and_cancellable() {
    let state = state_dir("expired");
    let accept = kovan(&state, &["accept", "h1"]);
    assert!(!accept.status.success());
    let err = String::from_utf8_lossy(&accept.stderr);
    assert!(
        err.contains("handoff expired; cancel it or send it again"),
        "{err}"
    );

    let history = kovan(&state, &["history", "h1"]);
    let out = String::from_utf8_lossy(&history.stdout);
    assert!(out.starts_with("h1  expired  build"), "{out}");

    let json = kovan(&state, &["history", "h1", "--json"]);
    let out = String::from_utf8_lossy(&json.stdout);
    assert!(out.contains(r#""state":"expired""#), "{out}");
    assert!(!out.contains(r#""state":"pending""#), "{out}");

    let cancel = kovan(&state, &["cancel", "h1"]);
    assert!(
        cancel.status.success(),
        "{}",
        String::from_utf8_lossy(&cancel.stderr)
    );
    let history = kovan(&state, &["history", "h1"]);
    let out = String::from_utf8_lossy(&history.stdout);
    assert!(out.starts_with("h1  cancelled  build"), "{out}");
}
