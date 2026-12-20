use super::invalid;
use serde_json::{json, Value};
use std::io;
pub(super) fn thread(status: &Value) -> &'static str {
    match status["type"].as_str() {
        Some("idle") => "idle",
        Some("active") => {
            let Some(flags) = status["activeFlags"].as_array() else {
                return "unknown";
            };
            if flags.iter().any(|v| v == "waitingOnApproval") {
                "approval"
            } else if flags.iter().any(|v| v == "waitingOnUserInput") {
                "waiting"
            } else if flags.is_empty() {
                "working"
            } else {
                "unknown"
            }
        }
        // notLoaded describes the server cache, not endpoint health.
        _ => "unknown",
    }
}

pub(super) fn started_item(item: &Value) -> &'static str {
    match item["type"].as_str() {
        Some("reasoning") => "thinking",
        Some("enteredReviewMode") => "reviewing",
        Some("sleep") => "waiting",
        Some("collabAgentToolCall") if item["tool"] == "wait" => "waiting",
        Some(
            "commandExecution"
            | "fileChange"
            | "mcpToolCall"
            | "dynamicToolCall"
            | "webSearch"
            | "imageGeneration"
            | "collabAgentToolCall",
        ) => "executing",
        _ => "unknown",
    }
}

pub(super) fn codex(message: &Value) -> io::Result<Value> {
    let p = &message["params"];
    let method = message["method"].as_str().ok_or_else(invalid)?;
    if !p["threadId"].as_str().is_some_and(|s| !s.trim().is_empty()) {
        return Err(invalid());
    }
    let (scope, signal) = match method {
        "thread/status/changed" => ("thread", thread(&p["status"])),
        "turn/started" if p["turn"]["status"] == "inProgress" => ("turn", "working"),
        "turn/completed" => (
            "turn",
            match p["turn"]["status"].as_str() {
                Some("completed") => "done",
                Some("interrupted") => "interrupted",
                Some("failed") => "failed",
                _ => "unknown",
            },
        ),
        "item/started" => ("item", started_item(&p["item"])),
        "thread/goal/updated" => (
            "goal",
            match p["goal"]["status"].as_str() {
                Some("paused") => "paused",
                Some("blocked" | "usageLimited" | "budgetLimited") => "blocked",
                Some("complete") => "done",
                _ => "unknown",
            },
        ),
        _ => ("unknown", "unknown"),
    };
    Ok(json!({"scope":scope,"signal":signal}))
}
