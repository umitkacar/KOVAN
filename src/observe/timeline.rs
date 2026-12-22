//! Offline, single-subject status histories. Never echo provider-controlled text.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected 1–4096 ordered samples for a single subject",
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    at_ms: u64,
    row: Value,
    evidence: Option<Evidence>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Evidence {
    Duty {
        until_ms: u64,
    },
    Schedule {
        due_ms: u64,
    },
    Endpoint {
        failed_probes: u32,
        until_ms: u64,
    },
    Progress {
        last_ms: u64,
        deadline_ms: u64,
        heartbeat_until_ms: u64,
    },
}

#[derive(Serialize)]
struct Segment {
    first_ms: u64,
    last_ms: u64,
    samples: usize,
    signal: &'static str,
    primary: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: Option<&'static str>,
}

fn signal(source: &str, raw: &str) -> &'static str {
    let allowed: &[&'static str] = match source {
        "herdr" => &["idle", "working", "blocked", "done"],
        "orca" => &[
            "idle",
            "working",
            "waiting",
            "blocked",
            "done",
            "interrupted",
            "failed",
        ],
        "ruflo" => &["registered", "idle", "busy", "active", "terminated"],
        "ruflo-task" => &[
            "pending",
            "queued",
            "assigned",
            "running",
            "completed",
            "failed",
            "cancelled",
        ],
        "t3" => &[
            "running",
            "idle",
            "waiting",
            "queued",
            "starting",
            "completed",
            "failed",
            "interrupted",
            "cancelled",
            "paused",
            "offline",
            "connecting",
            "reconnecting",
            "limited",
            "approval",
            "input",
            "ready",
        ],
        "kovan" => &[
            "idle",
            "working",
            "blocked",
            "done",
            "down",
            "waiting",
            "background",
        ],
        _ => &[],
    };
    allowed
        .iter()
        .copied()
        .find(|s| *s == raw)
        .unwrap_or("unknown")
}

fn canonical(source: &str, signal: &'static str, row: &Value) -> &'static str {
    if source == "herdr"
        && signal == "idle"
        && row.get("interactive_ready").is_some_and(|v| v != true)
    {
        return "unknown";
    }
    if source == "t3"
        && matches!(
            signal,
            "idle" | "running" | "waiting" | "ready" | "queued" | "starting"
        )
    {
        if row["hasPendingApprovals"] == true {
            return "approval";
        }
        if row["blockedOnThreadWait"] == true
            || row["waitingForInput"] == true
            || row["hasPendingUserInput"] == true
        {
            return "waiting";
        }
        if row["pendingRequestCount"].as_u64().is_some_and(|x| x > 0) {
            return "waiting";
        }
    }
    if source == "kovan" && signal == "working" {
        match row["work_mode"].as_str() {
            Some("background") => return "background",
            Some("waiting") => return "waiting",
            _ => {}
        }
    }
    match signal {
        "busy" | "running" => "working",
        "completed" => "done",
        "pending" | "assigned" => "queued",
        "input" => "waiting",
        "limited" => "blocked",
        "registered" | "active" | "starting" | "ready" | "connecting" | "reconnecting" => "unknown",
        "terminated" => "down",
        other => other,
    }
}

fn apply(sample: &Sample, base: &'static str) -> &'static str {
    let now = sample.at_ms;
    match sample.evidence {
        Some(Evidence::Duty { until_ms }) if base == "idle" && now < until_ms => "standby",
        Some(Evidence::Schedule { due_ms }) if base == "idle" && now < due_ms => "scheduled",
        Some(Evidence::Endpoint {
            failed_probes,
            until_ms,
        }) if sample.row.is_null() && failed_probes >= 2 && now < until_ms => "offline",
        Some(Evidence::Progress {
            last_ms,
            deadline_ms,
            heartbeat_until_ms,
        }) if base == "working"
            && last_ms < deadline_ms
            && deadline_ms <= now
            && now < heartbeat_until_ms =>
        {
            "stalled"
        }
        _ => base,
    }
}

// Only classify the structured error field, never an assistant's message.
fn context_rejected(row: &Value) -> bool {
    let Some(text) = row["error"]
        .as_str()
        .and_then(|s| s.strip_prefix("API Error: 400 request ("))
    else {
        return false;
    };
    let Some((requested, rest)) = text.split_once(" tokens) exceeds the available context size (")
    else {
        return false;
    };
    let Some((limit, _)) = rest.split_once(" tokens)") else {
        return false;
    };
    matches!((requested.parse::<u64>(),limit.parse::<u64>()),(Ok(n), Ok(cap)) if n>cap && cap>0)
}

pub(super) fn project(source: &str, data: &Value) -> io::Result<Value> {
    let (key, field) = match source {
        "herdr" => ("pane_id", "agent_status"),
        "orca" => ("orcaSessionId", "state"),
        "t3" => ("threadId", "status"),
        "ruflo" => ("agentId", "status"),
        "ruflo-task" => ("taskId", "status"),
        "kovan" => ("id", "state"),
        _ => return Err(invalid()),
    };
    let samples = data
        .as_array()
        .filter(|s| (1..=4096).contains(&s.len()))
        .ok_or_else(invalid)?;
    let mut subject: Option<String> = None;
    let mut segments: Vec<Segment> = vec![];
    for value in samples {
        if !value.is_object()
            || value
                .get("evidence")
                .is_some_and(|v| !v.is_null() && !v.is_object())
        {
            return Err(invalid());
        }
        let s = Sample::deserialize(value).map_err(|_| invalid())?;
        let row = if source == "t3" && s.row.get("thread").is_some() {
            &s.row["thread"]
        } else {
            &s.row
        };
        let raw = if s.row.is_null() {
            "missing"
        } else {
            let id = row[key]
                .as_str()
                .filter(|v| !v.trim().is_empty() && v.len() <= 256)
                .ok_or_else(invalid)?;
            if subject.as_deref().is_some_and(|old| old != id) {
                return Err(invalid());
            }
            subject = Some(id.to_owned());
            signal(source, row[field].as_str().ok_or_else(invalid)?)
        };
        let base = if raw == "missing" {
            "unknown"
        } else {
            canonical(source, raw, row)
        };
        let primary = apply(&s, base);
        let cause = (source == "t3"
            && raw == "failed"
            && (context_rejected(row) || context_rejected(&s.row)))
        .then_some("context_limit");
        if let Some(last) = segments.last_mut() {
            if s.at_ms <= last.last_ms {
                return Err(invalid());
            }
            if last.signal == raw && last.primary == primary && last.cause == cause {
                last.last_ms = s.at_ms;
                last.samples += 1;
                continue;
            }
        }
        segments.push(Segment {
            first_ms: s.at_ms,
            last_ms: s.at_ms,
            samples: 1,
            signal: raw,
            primary,
            cause,
        });
    }
    Ok(
        json!({"version":2,"source":source,"samples":samples.len(),"segments":segments,"verification":"unverified","dispatch":false}),
    )
}
