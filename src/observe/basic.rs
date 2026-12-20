//! Provider observations and task evidence remain independently inspectable.
//! All public labels are available without a subscription or a running server.
use super::petri::Task;
use serde_json::{json, Value};

const STATES: &[(&str, &str)] = &[
    ("idle", "provider"),
    ("standby", "duty_record"),
    ("queued", "replay"),
    ("scheduled", "schedule"),
    ("working", "provider"),
    ("thinking", "provider"),
    ("executing", "provider"),
    ("testing", "replay"),
    ("reviewing", "provider_or_replay"),
    ("background", "provider"),
    ("monitoring", "replay"),
    ("delegated", "replay"),
    ("waiting", "provider"),
    ("approval", "provider"),
    ("paused", "provider"),
    ("blocked", "provider"),
    ("stalled", "progress_deadline"),
    ("done", "provider"),
    ("failed", "provider_or_replay"),
    ("offline", "endpoint_health"),
];

pub(super) fn catalog() -> Value {
    let rows: Vec<_> = STATES
        .iter()
        .map(|(state, source)| {
            json!({
                "state":state, "evidence":source,
                "supported":true,
                "requires_external_evidence":matches!(*source,"duty_record"|"schedule"|"progress_deadline"|"endpoint_health")
            })
        })
        .collect();
    json!({"version":2,"dispatch":false,"states":rows})
}

fn observed(row: &Value) -> &str {
    if let Some(signal) = row["signal"].as_str() {
        return signal;
    }
    match row["attention"].as_str() {
        Some("approval") => return "approval",
        Some("input" | "worker" | "dialog" | "waiting") => return "waiting",
        _ => {}
    }
    match row["job"].as_str() {
        Some("blocked") => "blocked",
        Some("failed") => "failed",
        Some("done") => "done",
        Some("stopped") => "stopped",
        Some("working") => "background",
        _ => match row["process"].as_str() {
            Some("idle") => "idle",
            Some("busy") if row["kind"] == "background" => "background",
            Some("busy") => "working",
            _ => "unknown",
        },
    }
}

fn primary<'a>(signal: &'a str, task: Option<&Task>) -> &'a str {
    let Some(task) = task else { return signal };
    match signal {
        "approval" | "waiting" | "blocked" | "paused" | "interrupted" | "stopped" | "failed"
        | "unknown" => signal,
        _ if task.phase == "failed" => "failed",
        "idle" | "done" if task.verified => "done",
        _ if task.verified => signal,
        _ if task.phase == "queued" => "queued",
        _ if task.testing => "testing",
        _ if task.reviewing => "reviewing",
        _ if task.child == "running" => "delegated",
        _ if task.child == "sent" => "waiting",
        "idle" | "working" | "done" | "background" if task.monitoring => "monitoring",
        "done" => "unknown",
        _ => signal,
    }
}

pub(super) fn normalize(mut result: Value, task: Option<Task>) -> Value {
    result["version"] = json!(2);
    for row in result["observations"]
        .as_array_mut()
        .expect("validated snapshot")
    {
        let signals = row.take();
        let label = primary(observed(&signals), task.as_ref());
        *row = json!({"primary":label,"signals":signals});
    }
    if let Some(task) = task {
        result["task"] = json!(task);
    }
    result
}
