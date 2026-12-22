use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn observe(args: &[&str], input: Value, success: bool) -> Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kovan"));
    let mut child = cmd
        .arg("observe")
        .args(args)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if !input.is_null() {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let result = child.wait_with_output().unwrap();
    for bytes in [&result.stdout, &result.stderr] {
        assert!(!String::from_utf8_lossy(bytes).contains("PRIVATE"));
    }
    assert_eq!(result.status.success(), success, "{result:?}");
    if !success {
        assert!(result.stdout.is_empty());
        return Value::Null;
    }
    let out: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(out["dispatch"], false);
    out
}

#[test]
fn basic_is_complete_without_addons_and_v1_is_unchanged() {
    let catalog = observe(&["--catalog"], Value::Null, true);
    let rows = catalog["states"].as_array().unwrap();
    let names: std::collections::BTreeSet<_> =
        rows.iter().map(|r| r["state"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 20);
    assert_eq!(rows.len(), 20);
    for name in names {
        assert!(include_str!("../docs/agent-state-v2.md")
            .contains(&format!("| {} |", name.to_uppercase())));
    }
    let snapshot =
        json!([{"kind":"background","pid":12,"status":"busy","state":"blocked","cwd":"PRIVATE"}]);
    assert_eq!(
        observe(&["claude"], snapshot.clone(), true),
        json!({
        "provider":"claude","version":1,"dispatch":false,
        "observations":[{"kind":"background","process":"busy","job":"blocked","attention":"blocked"}]})
    );
    let out = observe(&["--v2", "claude"], snapshot, true);
    assert_eq!(out["observations"][0]["primary"], "blocked");
    assert_eq!(out["observations"][0]["signals"]["process"], "busy");
    assert_eq!(out["version"], 2);
}

fn replay(names: &[&str]) -> Value {
    let events: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| json!({"attempt":"PRIVATE","seq":i+1,"event":name}))
        .collect();
    json!({"attempt":"PRIVATE","events":events,
        "snapshot":{"method":"turn/completed","params":{"threadId":"PRIVATE","turn":{"status":"completed"}}}})
}

#[test]
fn turn_completion_does_not_verify_a_task_or_finish_its_child() {
    for (events, state) in [
        (vec!["queued"], "queued"),
        (vec!["queued", "started"], "unknown"),
        (vec!["queued", "started", "delegated"], "waiting"),
        (vec!["queued", "started", "test_started"], "testing"),
        (vec!["queued", "started", "review_started"], "reviewing"),
        (
            vec!["queued", "started", "test_started", "test_failed"],
            "failed",
        ),
    ] {
        let out = observe(&["--replay", "codex"], replay(&events), true);
        assert_eq!(out["observations"][0]["primary"], state);
        assert_eq!(out["task"]["verified"], false);
    }
    let data = replay(&["queued", "started", "delegated", "child_started"]);
    let out = observe(&["--replay", "codex"], data, true);
    assert_eq!(out["observations"][0]["signals"]["signal"], "done");
    assert_eq!(out["task"]["child"], "running");
    assert_eq!(out["task"]["verified"], false);
    let out = observe(&["--replay", "codex"], verified_replay(), true);
    assert_eq!(out["task"]["verified"], true);
    assert_eq!(out["observations"][0]["primary"], "done");
}

fn verified_replay() -> Value {
    replay(&[
        "queued",
        "started",
        "review_started",
        "test_started",
        "test_passed",
        "review_passed",
        "verified",
    ])
}

#[test]
fn verified_replay_preserves_live_activity() {
    let mut data = verified_replay();
    for (status, primary) in [("busy", "working"), ("idle", "done")] {
        data["snapshot"] = json!([{"kind":"interactive","pid":10,"status":status}]);
        let out = observe(&["--replay", "claude"], data.clone(), true);
        assert_eq!(out["task"]["verified"], true);
        assert_eq!(out["observations"][0]["signals"]["process"], status);
        assert_eq!(out["observations"][0]["primary"], primary);
    }
    data["snapshot"] = json!({"method":"turn/started","params":{
        "threadId":"PRIVATE","turn":{"status":"inProgress"}}});
    let out = observe(&["--replay", "codex"], data, true);
    assert_eq!(out["task"]["verified"], true);
    assert_eq!(out["observations"][0]["primary"], "working");
}

#[test]
fn reject_unmatched_or_unordered_evidence() {
    let args = ["--replay", "codex"];
    for mut bad in [
        replay(&["queued", "started"]),
        replay(&["queued", "started", "verified"]),
    ] {
        if bad["events"].as_array().unwrap().len() == 2 {
            bad["events"][1]["seq"] = json!(1);
        }
        observe(&args, bad, false);
    }
    let mut other = replay(&["queued", "started"]);
    other["events"][1]["attempt"] = json!("other");
    observe(&args, other, false);
    for events in [
        vec!["started"],
        vec!["queued", "started", "child_started"],
        vec!["queued", "started", "test_passed"],
        vec![
            "queued",
            "started",
            "test_started",
            "test_failed",
            "started",
        ],
        vec!["queued", "started", "watch_started", "watch_started"],
        vec!["queued", "started", "PRIVATE"],
    ] {
        observe(&args, replay(&events), false);
    }
}

#[test]
fn attention_wins_over_a_running_watch() {
    let mut data = replay(&["queued", "started", "watch_started"]);
    data["snapshot"] =
        json!([{"kind":"interactive","pid":7,"status":"waiting","waitingFor":"permission prompt"}]);
    let out = observe(&["--replay", "claude"], data.clone(), true);
    assert_eq!(out["task"]["monitoring"], true);
    assert_eq!(out["observations"][0]["primary"], "approval");
    data["snapshot"][0]["status"] = json!("idle");
    let out = observe(&["--replay", "claude"], data.clone(), true);
    assert_eq!(out["observations"][0]["primary"], "monitoring");
    assert_eq!(out["observations"][0]["signals"]["process"], "idle");
    data["snapshot"] = json!([{}, {}]);
    observe(&["--replay", "claude"], data, false);
}

#[test]
fn hunt_positional_replay_cannot_claim_verification() {
    let mut input = verified_replay();
    for event in input["events"].as_array_mut().unwrap() {
        *event = json!([event["attempt"], event["seq"], event["event"]]);
    }
    observe(&["--replay", "codex"], input, false);
}

#[cfg(target_os = "linux")]
#[test]
fn hunt_full_output_device_returns_an_error_without_panicking() {
    for args in [["observe", "--catalog"], ["observe", "claude"]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kovan"))
            .args(args)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .stdin(Stdio::piped())
            .stdout(
                std::fs::OpenOptions::new()
                    .write(true)
                    .open("/dev/full")
                    .unwrap(),
            )
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if args[1] == "claude" {
            child.stdin.take().unwrap().write_all(b"[]").unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"));
    }
}
