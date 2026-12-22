#![cfg(unix)]

mod common;

use serde_json::json;
use std::{env, fs, process::Command};

fn check_snapshot(state: &str, handoff: bool) {
    let path = env::temp_dir().join(format!(
        "kv-fleet-{}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::create_dir(&path).unwrap();
    let root = common::Root(path);
    let file = root.0.join("inbox.json");
    let mut item = json!({
        "state":state, "session":"studio", "task":"Check <output>", "note":"PRIVATE",
        "kind":"pane", "id":"%2", "name":"Editor", "window":"work", "active":false
    });
    if handoff {
        item = json!({
            "state":state, "session":"studio", "task":"Check <output>", "note":"PRIVATE",
            "kind":"handoff", "id":"h1", "from":"%1", "to":"%2", "stage":"verify",
            "age_ms":123, "needs_review":true
        });
        if state == "orphaned" {
            item["reason"] = json!("session gone");
        }
    }
    let snapshot = json!({
        "scope":"all", "captured_ms":1, "complete":true, "items":[item],
        "working":0, "idle":0, "unknown":0
    });
    fs::write(&file, snapshot.to_string()).unwrap();
    for html in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kovan"));
        command.args(["fleet", &format!("local={}", file.display())]);
        if html {
            command.arg("--html");
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{state}: {output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(state));
        assert!(text.contains(if html {
            "Check &lt;output&gt;"
        } else {
            "Check <output>"
        }));
        assert!(!text.contains("PRIVATE"));
        if handoff {
            assert!(text.contains("%1 → %2 · verify · age_ms=123 · needs_review=true"));
            if state == "orphaned" {
                assert!(text.contains("session gone"));
            }
        } else {
            assert!(text.contains("Editor"));
        }
    }
}

#[test]
fn fleet_shows_unresolved_handoffs() {
    for state in ["orphaned", "expired", "assigning"] {
        check_snapshot(state, true);
    }
}

#[test]
fn fleet_shows_unsent_input() {
    check_snapshot("unsent input", false);
}

#[test]
fn fleet_shows_failed_turns() {
    check_snapshot("turn failed", false);
}
