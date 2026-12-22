//! Opt-in evidence projection. No event authorizes work or writes to a pane.
//! Only fixed labels leave this module, including on malformed input.
use serde_json::{json, Value};
use std::io::{self, IsTerminal, Read, Write};

const LIMIT: u64 = 2 * 1024 * 1024;

mod basic;
mod claude;
mod codex;
pub(crate) mod history;
pub(crate) mod hook;
mod petri;
mod timeline;
use claude::claude;
use codex::codex;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected Claude agent array or Codex thread notification (max 2 MiB)",
    )
}

fn read_input(input: impl Read) -> io::Result<Value> {
    let mut bytes = Vec::new();
    input.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

fn project(provider: &str, data: &Value) -> io::Result<Value> {
    let observations = match provider {
        "claude" => {
            let rows = data.as_array().ok_or_else(invalid)?;
            if rows.len() > 4096 || !rows.iter().all(Value::is_object) {
                return Err(invalid());
            }
            rows.iter().map(claude).collect::<Vec<_>>()
        }
        "codex" => vec![codex(data)?],
        _ => return Err(invalid()),
    };
    Ok(json!({"version":1,"provider":provider,"dispatch":false,"observations":observations}))
}

pub enum Mode {
    Legacy,
    Snapshot,
    Replay,
    Timeline,
}

pub fn catalog() {
    if let Err(error) = writeln!(io::stdout().lock(), "{}", basic::catalog()) {
        let _ = writeln!(io::stderr().lock(), "kovan: {error}");
        std::process::exit(1);
    }
}

pub fn run(provider: &str, mode: Mode) -> io::Result<()> {
    let input = io::stdin();
    if input.is_terminal() {
        return Err(invalid());
    }
    let data = read_input(input.lock())?;
    let result = match mode {
        Mode::Timeline => timeline::project(provider, &data)?,
        Mode::Legacy => project(provider, &data)?,
        Mode::Snapshot => basic::normalize(project(provider, &data)?, None),
        Mode::Replay => {
            let task = petri::replay(&data)?;
            let snapshot = project(provider, &data["snapshot"])?;
            if snapshot["observations"].as_array().map(Vec::len) != Some(1) {
                return Err(invalid());
            }
            basic::normalize(snapshot, Some(task))
        }
    };
    writeln!(io::stdout().lock(), "{result}")
}

#[cfg(test)]
mod tests {
    use super::codex::{started_item, thread};
    use super::*;

    fn project(provider: &str, input: impl Read) -> io::Result<Value> {
        super::project(provider, &read_input(input)?)
    }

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
