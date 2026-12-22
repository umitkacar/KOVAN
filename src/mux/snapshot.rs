//! `kovan snapshot`: identity, state, reason and read time of every pane, from one pass.
//!
//! `list` has the state without the server, `machine-inventory` the identity without the reason.
//! A client that joined the two would join two moments, so this read carries both.
use super::{home::activity::Feed, home::activity::WorkMode, inbox::clean, lifecycle, Kind, Mux};
use serde::Serialize;
use std::{
    collections::HashSet,
    io::{self, Write},
    time::Duration,
};

const VERSION: u8 = 1;
const IDENTITY: &str = "#{pid} #{start_time} #{session_id} #{window_id} #{pane_id} #{pane_pid}";

/// The same six numbers, under the same names, as the pin of `machines --json`.
/// A pane is the same subject only while all six are equal: tmux gives `%N` out again.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
struct Pin {
    server: u32,
    started: u64,
    session: u32,
    window: u32,
    pane: u32,
    pid: u32,
}

impl Pin {
    fn parse(row: &str) -> io::Result<Self> {
        let bad = || io::Error::other("invalid pane identity");
        let fields: Vec<&str> = row.split(' ').collect();
        let &[server, started, session, window, pane, pid] = fields.as_slice() else {
            return Err(bad());
        };
        let id = |value: &str, mark: char| {
            value
                .strip_prefix(mark)
                .and_then(|n| n.parse::<u32>().ok())
                .ok_or_else(bad)
        };
        let pin = Self {
            server: server.parse().map_err(|_| bad())?,
            started: started.parse().map_err(|_| bad())?,
            session: id(session, '$')?,
            window: id(window, '@')?,
            pane: id(pane, '%')?,
            pid: pid.parse().map_err(|_| bad())?,
        };
        if pin.server == 0 || pin.started == 0 {
            return Err(bad());
        }
        Ok(pin)
    }
}

/// No task title, report text or screen line: those can hold a prompt.
#[derive(Debug, Serialize)]
struct Row {
    pin: Pin,
    /// Nothing in this row was read before this moment.
    captured_ms: u64,
    session: String,
    window: String,
    name: String,
    agent: Option<String>,
    kind: Kind,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_mode: Option<WorkMode>,
    pane_state: String,
    state_source: &'static str,
    state_reason: String,
    active: bool,
}

#[derive(Debug, Serialize)]
struct Snapshot {
    version: u8,
    captured_ms: u64,
    finished_ms: u64,
    /// Panes that ended or changed their identity during the pass, or have no process number.
    /// They are not in `panes`.
    skipped: usize,
    panes: Vec<Row>,
}

/// Keep the rows whose identity is still there after the screens were read. The state of a pane
/// that was replaced in between belongs to neither the old process nor the new one.
fn settle(rows: Vec<Row>, after: &HashSet<Pin>) -> (Vec<Row>, usize) {
    let before = rows.len();
    let kept: Vec<Row> = rows
        .into_iter()
        .filter(|row| row.pin.pid != 0 && after.contains(&row.pin))
        .collect();
    let skipped = before - kept.len();
    (kept, skipped)
}

fn identities(raw: &str) -> io::Result<HashSet<Pin>> {
    raw.lines().map(Pin::parse).collect()
}

fn read(mux: &Mux) -> io::Result<Snapshot> {
    let captured_ms = lifecycle::now();
    let format = format!("{IDENTITY}\x1f{}", super::PANE_FORMAT);
    let raw = mux.query(&["-N", "list-panes", "-a", "-F", &format])?;
    let feed = Feed::load();
    let mut rows = Vec::new();
    for (prefix, entry) in super::parse_rows(&raw, true)? {
        let pin = Pin::parse(prefix)?;
        let pane = mux.classify_entry(&entry, captured_ms, Duration::from_secs(2), &feed);
        rows.push(Row {
            pin,
            captured_ms,
            session: clean(entry.session_name),
            window: clean(&pane.window),
            name: clean(&pane.name),
            agent: pane.agent,
            kind: pane.kind,
            state: pane.state,
            work_mode: pane.activity.work_mode,
            pane_state: pane.activity.pane_state,
            state_source: pane.activity.state_source,
            state_reason: clean(&pane.activity.state_reason),
            active: pane.active,
        });
    }
    let after = identities(&mux.query(&["-N", "list-panes", "-a", "-F", IDENTITY])?)?;
    let (panes, skipped) = settle(rows, &after);
    Ok(Snapshot {
        version: VERSION,
        captured_ms,
        finished_ms: lifecycle::now(),
        skipped,
        panes,
    })
}

pub(super) fn run(mux: &Mux) -> io::Result<()> {
    // The document is complete before its first byte is written: a failure prints no JSON.
    let mut text = serde_json::to_vec(&read(mux)?)?;
    text.push(b'\n');
    io::stdout().lock().write_all(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(identity: &str) -> Row {
        Row {
            pin: Pin::parse(identity).unwrap(),
            captured_ms: 5,
            session: "main".into(),
            window: "0 work".into(),
            name: "codex %0".into(),
            agent: Some("codex".into()),
            kind: Kind::Agent,
            state: "working".into(),
            work_mode: None,
            pane_state: "working".into(),
            state_source: "pane",
            state_reason: "osc_title_working".into(),
            active: true,
        }
    }

    #[test]
    fn a_state_never_moves_to_another_life_of_the_same_pane_id() {
        let seen = "10 1700000000 $0 @0 %0 500";
        for (case, after, kept) in [
            ("unchanged", seen, 1),
            ("another server", "11 1700000000 $0 @0 %0 500", 0),
            ("the server was restarted", "10 1700000009 $0 @0 %0 500", 0),
            (
                "another process in the pane",
                "10 1700000000 $0 @0 %0 501",
                0,
            ),
            (
                "the pane moved to another window",
                "10 1700000000 $0 @4 %0 500",
                0,
            ),
            ("the pane is gone", "10 1700000000 $0 @0 %1 500", 0),
        ] {
            let (rows, skipped) = settle(vec![row(seen)], &identities(after).unwrap());
            assert_eq!((rows.len(), skipped), (kept, 1 - kept), "{case}");
        }
        // Without a process number two lives cannot be told apart.
        let none = "10 1700000000 $0 @0 %0 0";
        assert_eq!(settle(vec![row(none)], &identities(none).unwrap()).1, 1);
    }

    #[test]
    fn an_incomplete_identity_is_an_error() {
        for bad in [
            "",
            "10 1700000000 $0 @0 %0",
            "10 1700000000 $0 @0 %0 500 9",
            "0 1700000000 $0 @0 %0 500",
            "10 0 $0 @0 %0 500",
            "10 1700000000 0 @0 %0 500",
            "10 1700000000 $0 %0 @0 500",
            "10 1700000000 $0 @0 %x 500",
        ] {
            assert!(Pin::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_document_has_a_version_a_time_and_no_free_text() {
        let value = serde_json::to_value(Snapshot {
            version: VERSION,
            captured_ms: 5,
            finished_ms: 6,
            skipped: 0,
            panes: vec![row("10 1700000000 $0 @0 %0 500")],
        })
        .unwrap();
        assert_eq!(value["version"], 1);
        let pane = value["panes"][0].as_object().unwrap();
        assert_eq!(
            pane["pin"],
            serde_json::json!({"server": 10, "started": 1_700_000_000_u64, "session": 0,
                               "window": 0, "pane": 0, "pid": 500})
        );
        let mut keys: Vec<&str> = pane.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "active",
                "agent",
                "captured_ms",
                "kind",
                "name",
                "pane_state",
                "pin",
                "session",
                "state",
                "state_reason",
                "state_source",
                "window"
            ]
        );
    }
}
