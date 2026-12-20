use serde_json::{json, Value};
fn known<'a>(field: &Value, choices: &[&'a str]) -> &'a str {
    choices
        .iter()
        .copied()
        .find(|v| field.as_str() == Some(*v))
        .unwrap_or("unknown")
}

pub(super) fn claude(row: &Value) -> Value {
    let kind = known(&row["kind"], &["interactive", "background"]);
    let process = if row["pid"]
        .as_u64()
        .is_some_and(|p| p > 0 && p <= i32::MAX as u64)
    {
        known(&row["status"], &["idle", "waiting", "busy"])
    } else {
        "unknown"
    };
    let job = if kind == "background" {
        known(
            &row["state"],
            &["working", "blocked", "done", "failed", "stopped"],
        )
    } else {
        "unknown"
    };
    let attention = if process == "waiting" {
        match row["waitingFor"].as_str() {
            Some("permission prompt" | "sandbox request") => "approval",
            Some("input needed") => "input",
            Some("worker request") => "worker",
            Some("dialog open") => "dialog",
            _ => "waiting",
        }
    } else if job == "blocked" {
        "blocked"
    } else {
        "unknown"
    };
    json!({"kind":kind,"process":process,"job":job,"attention":attention})
}
