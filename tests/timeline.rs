use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run(source: &str, samples: Value, ok: bool) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kovan"))
        .args(["observe", "--timeline", source])
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(samples.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}");
    for data in [&out.stdout, &out.stderr] {
        assert!(!String::from_utf8_lossy(data).contains("PRIVATE"));
    }
    if !ok {
        assert!(out.stdout.is_empty());
        return Value::Null;
    }
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["dispatch"], false);
    result
}

#[test]
fn no_provider_label_claims_correctness() {
    for (source, id, field, inputs, want) in [
        (
            "herdr",
            "pane_id",
            "agent_status",
            vec!["idle", "working", "done", "idle"],
            vec!["idle", "working", "done", "idle"],
        ),
        (
            "orca",
            "orcaSessionId",
            "state",
            vec!["working", "waiting", "blocked", "done"],
            vec!["working", "waiting", "blocked", "done"],
        ),
        (
            "ruflo",
            "agentId",
            "status",
            vec!["idle", "busy", "busy", "idle"],
            vec!["idle", "working", "idle"],
        ),
        (
            "ruflo-task",
            "taskId",
            "status",
            vec!["pending", "assigned", "running", "cancelled"],
            vec!["queued", "queued", "working", "cancelled"],
        ),
        (
            "t3",
            "threadId",
            "status",
            vec!["running", "failed", "completed"],
            vec!["working", "failed", "done"],
        ),
        (
            "kovan",
            "id",
            "state",
            vec!["unknown", "working", "idle"],
            vec!["unknown", "working", "idle"],
        ),
    ] {
        let samples:Vec<_>=inputs.iter().enumerate().map(|(i,state)|json!({"at_ms":i,"row":{(id):"PRIVATE",(field):state,"title":"PRIVATE"}})).collect();
        let out = run(source, json!(samples), true);
        let segments = out["segments"].as_array().unwrap();
        assert_eq!(
            segments
                .iter()
                .map(|s| s["primary"].as_str().unwrap())
                .collect::<Vec<_>>(),
            want
        );
        assert_eq!(out["verification"], "unverified");
        assert_eq!(out["samples"], inputs.len());
        if source == "ruflo" {
            assert_eq!(segments[1]["first_ms"], 1);
            assert_eq!(segments[1]["last_ms"], 2);
            assert_eq!(segments[1]["samples"], 2);
        }
    }
}

#[test]
fn missing_and_incompatible_evidence_never_grants_readiness() {
    let out = run(
        "herdr",
        json!([
            {"at_ms":10,"row":{"pane_id":"p","agent_status":"idle","interactive_ready":false}},
            {"at_ms":11,"row":null},
            {"at_ms":12,"row":{"pane_id":"p","agent_status":"PRIVATE"}}
        ]),
        true,
    );
    assert!(out["segments"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["primary"] == "unknown"));
    for bad in [
        json!([]),
        json!([{"at_ms":0}]),
        json!([{"at_ms":2,"row":{"id":""}}]),
        json!([{"at_ms":1,"row":{"id":"p","state":"idle"}},{"at_ms":2,"row":{"id":"q","state":"done"}}]),
        json!([{"at_ms":2,"row":{"id":"p","state":"idle"}},{"at_ms":2,"row":null}]),
        json!([{"at_ms":2,"row":null},{"at_ms":1,"row":null}]),
    ] {
        run("kovan", bad, false);
    }
}

#[test]
fn context_errors_do_not_expose_messages_or_change_completed_runs() {
    let error="API Error: 400 request (42422 tokens) exceeds the available context size (16384 tokens), PRIVATE";
    let result = run(
        "t3",
        json!([
            {"at_ms":0,"row":{"thread":{"threadId":"PRIVATE","status":"failed"},"error":error}},
            {"at_ms":1,"row":{"thread":{"threadId":"PRIVATE","status":"failed"},"messages":[error]}},
            {"at_ms":2,"row":{"thread":{"threadId":"PRIVATE","status":"completed"},"error":error}}
        ]),
        true,
    );
    let s = &result["segments"];
    assert_eq!(s[0]["primary"], "failed");
    assert_eq!(s[0]["cause"], "context_limit");
    assert!(s[1].get("cause").is_none());
    assert!(s[2].get("cause").is_none());
    assert_eq!(s[2]["primary"], "done");
}

#[test]
fn evidence_is_scoped_and_expires() {
    let result = run(
        "t3",
        json!([
            {"at_ms":10,"row":{"threadId":"t","status":"running","blockedOnThreadWait":true}},
            {"at_ms":11,"row":{"threadId":"t","status":"running","hasPendingApprovals":true}},
            {"at_ms":12,"row":{"threadId":"t","status":"failed","error":"PRIVATE"}},
            {"at_ms":13,"row":{"threadId":"t","status":"idle"},"evidence":{"kind":"duty","until_ms":14}},
            {"at_ms":14,"row":{"threadId":"t","status":"idle"},"evidence":{"kind":"duty","until_ms":14}},
            {"at_ms":15,"row":{"threadId":"t","status":"idle"},"evidence":{"kind":"schedule","due_ms":17}},
            {"at_ms":16,"row":{"threadId":"t","status":"running"},"evidence":{"kind":"progress","last_ms":2,"deadline_ms":10,"heartbeat_until_ms":18}},
            {"at_ms":17,"row":{"threadId":"t","status":"running","blockedOnThreadWait":true},"evidence":{"kind":"progress","last_ms":2,"deadline_ms":10,"heartbeat_until_ms":18}},
            {"at_ms":18,"row":null,"evidence":{"kind":"endpoint","failed_probes":1,"until_ms":25}},
            {"at_ms":19,"row":null,"evidence":{"kind":"endpoint","failed_probes":2,"until_ms":25}}
        ]),
        true,
    );
    let states = result["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["primary"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        states,
        [
            "waiting",
            "approval",
            "failed",
            "standby",
            "idle",
            "scheduled",
            "stalled",
            "waiting",
            "unknown",
            "offline"
        ]
    );
}

#[test]
fn hunt_nested_thread_context_error_has_the_same_cause_as_a_flat_row() {
    let error = "API Error: 400 request (1025 tokens) exceeds the available context size (1024 tokens) PRIVATE";
    let row = json!({"threadId":"PRIVATE","status":"failed","error":error});
    let result = run(
        "t3",
        json!([
            {"at_ms":1,"row":row},
            {"at_ms":2,"row":{"thread":row}}
        ]),
        true,
    );
    assert_eq!(result["segments"][0]["cause"], "context_limit");
    assert_eq!(result["segments"][0]["samples"], 2);
}

#[test]
fn hunt_positional_sample_cannot_claim_offline() {
    run(
        "kovan",
        json!([[1,null,{"kind":"endpoint","failed_probes":2,"until_ms":20}]]),
        false,
    );
}

#[test]
fn packet_positional_evidence_is_not_an_endpoint() {
    run(
        "kovan",
        json!([{"at_ms":1,"row":null,"evidence":["endpoint",2,20]}]),
        false,
    );
    let good = run(
        "kovan",
        json!([{"at_ms":1,"row":null,"evidence":{"kind":"endpoint","failed_probes":2,"until_ms":20}}]),
        true,
    );
    assert_eq!(good["segments"][0]["primary"], "offline");
}
