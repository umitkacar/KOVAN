//! Opt-in evidence projection. No event authorizes work or writes to a pane.
//! Only fixed labels leave this module, including on malformed input.
use serde_json::{json, Value};
use std::io::{self, IsTerminal, Read};

const LIMIT: u64 = 2 * 1024 * 1024;

fn known<'a>(field: &Value, choices: &[&'a str]) -> &'a str {
    choices
        .iter()
        .copied()
        .find(|v| field.as_str() == Some(*v))
        .unwrap_or("unknown")
}

fn claude(row: &Value) -> Value {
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

fn thread(status: &Value) -> &'static str {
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

fn started_item(item: &Value) -> &'static str {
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

fn codex(message: &Value) -> io::Result<Value> {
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

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected Claude agent array or Codex thread notification (max 2 MiB)",
    )
}

fn project(provider: &str, input: impl Read) -> io::Result<Value> {
    let mut bytes = Vec::new();
    input.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    let observations = match provider {
        "claude" => {
            let rows = data.as_array().ok_or_else(invalid)?;
            if rows.len() > 4096 || !rows.iter().all(Value::is_object) {
                return Err(invalid());
            }
            rows.iter().map(claude).collect::<Vec<_>>()
        }
        "codex" => vec![codex(&data)?],
        _ => return Err(invalid()),
    };
    Ok(json!({"version":1,"provider":provider,"dispatch":false,"observations":observations}))
}

pub fn run(provider: &str) -> io::Result<()> {
    let input = io::stdin();
    if input.is_terminal() {
        return Err(invalid());
    }
    println!("{}", project(provider, input.lock())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_and_session_are_independent() {
        let data = json!([
            {"kind":"background","pid":71,"status":"busy","state":"blocked","name":"private"},
            {"kind":"background","state":"working","cwd":"private"},
            {"kind":"interactive","pid":72,"status":"waiting","waitingFor":"permission prompt"},
            {"kind":"interactive","pid":73,"status":"idle","state":"working"}
        ]);
        let text = data.to_string();
        let result = project("claude", text.as_bytes()).unwrap();
        let rows = &result["observations"];
        assert_eq!(rows[0]["process"], "busy");
        assert_eq!(rows[0]["attention"], "blocked");
        assert_eq!(rows[1]["process"], "unknown");
        assert_eq!(rows[1]["job"], "working");
        assert_eq!(rows[2]["attention"], "approval");
        assert_eq!(rows[3]["job"], "unknown");
        assert_eq!(result["dispatch"], false);
        assert!(!result.to_string().contains("private"));
    }

    #[test]
    fn active_can_mean_waiting() {
        for (flags, want) in [
            (json!([]), "working"),
            (json!(["waitingOnUserInput"]), "waiting"),
            (
                json!(["waitingOnUserInput", "waitingOnApproval"]),
                "approval",
            ),
            (json!(["futureFlag"]), "unknown"),
            (Value::Null, "unknown"),
        ] {
            assert_eq!(thread(&json!({"type":"active","activeFlags":flags})), want);
        }
        assert_eq!(thread(&json!({"type":"notLoaded"})), "unknown");
    }

    #[test]
    fn turn_and_item_evidence_stays_scoped() {
        let t = json!({"method":"turn/completed","params":{"threadId":"private","turn":{"status":"interrupted"}}});
        assert_eq!(
            codex(&t).unwrap(),
            json!({"scope":"turn","signal":"interrupted"})
        );
        assert_eq!(
            started_item(&json!({"type":"commandExecution","command":"echo test"})),
            "executing"
        );
        assert_eq!(started_item(&json!({"type":"reasoning"})), "thinking");
        assert_eq!(
            started_item(&json!({"type":"collabAgentToolCall","tool":"wait"})),
            "waiting"
        );
        assert_eq!(codex(&json!({"method":"thread/goal/updated","params":{"threadId":"t","goal":{"status":"paused"}}})).unwrap()["signal"],"paused");
    }

    #[test]
    fn bad_input_is_not_an_empty_or_ready_result() {
        assert!(project("claude", &b"private"[..]).is_err());
        assert!(project("claude", &b"[null]"[..]).is_err());
        assert!(project("codex", &b"{}"[..]).is_err());
        assert!(project("claude", io::repeat(b' ')).is_err());
    }
}
