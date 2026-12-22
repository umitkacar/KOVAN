//! One state from two witnesses: the screen of a pane, and what the hooks of its agent recorded.
//!
//! The rules are written down in docs/live-events.md. Two of them come before all others: an open
//! question to the operator is not hidden behind activity, and a hook never makes a pane `idle`
//! that the screen does not call idle. Without a record the screen decides alone, as before.
use super::home::activity::WorkMode;
use crate::observe::hook::{Question, Record};
use serde::Serialize;

/// The screen is drawn after the event. For so long the hook knows better.
const DRAWN_MS: u64 = 1_000;
/// A ready prompt has to stand still for so long before it ends a turn whose end was not reported.
const STILL_MS: u64 = 3_000;
/// Process starts are known to a hundredth of a second, on the clock of the record.
const START_MS: u64 = 50;

/// A single fact, kept beside the one state that is shown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(super) struct Signal {
    signal: &'static str,
    source: &'static str,
    confidence: &'static str,
    at_ms: u64,
}

/// What the screen says, and how long the window has printed nothing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Screen<'a> {
    pub state: &'a str,
    pub mode: Option<WorkMode>,
    pub still_ms: u64,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Verdict {
    pub state: &'static str,
    pub mode: Option<WorkMode>,
    pub reason: &'static str,
}

const fn verdict(state: &'static str, reason: &'static str) -> Option<Verdict> {
    Some(Verdict {
        state,
        mode: None,
        reason,
    })
}

const BACKGROUND: Verdict = Verdict {
    state: "working",
    mode: Some(WorkMode::Background),
    reason: "hook_background_work",
};

/// None: the screen stands as it is. `now_ms` and the times of the record count from the start of the
/// computer, and so do the start times of the processes below the agent. Those are asked for only
/// when they matter.
pub(super) fn join(
    screen: Screen<'_>,
    record: &Record,
    now_ms: u64,
    below: impl FnOnce() -> Option<Vec<u64>>,
) -> Option<Verdict> {
    if matches!(screen.state, "down" | "blocked") {
        return None;
    }
    let plain_work = screen.state == "working" && screen.mode.is_none();
    let age = |at: u64| now_ms.saturating_sub(at);
    let asked = record.asked.map(|(_, at)| at).max(record.sub_asked);
    if let Some(at) = asked {
        // Work on the screen is the only sign that a person has answered.
        if screen.state != "working" || age(at) <= DRAWN_MS {
            return verdict("blocked", "hook_question_open");
        }
    }
    if matches!(record.signal, "working" | "executing") {
        let ended_unseen =
            screen.state == "idle" && screen.still_ms >= STILL_MS && age(record.at_ms) >= STILL_MS;
        return if ended_unseen || plain_work {
            None
        } else {
            verdict("working", "hook_turn_open")
        };
    }
    if record.signal == "unknown" {
        return None;
    }
    // The turn is over. A new one can start by itself, so work on the screen counts, but not the
    // last picture of the turn that has just ended.
    if screen.state == "working" && (screen.mode.is_some() || age(record.at_ms) > DRAWN_MS) {
        return None;
    }
    if record.background > 0 {
        // Tasks inside the agent have no process. The screen names those by itself.
        return match below() {
            Some(starts) if starts.is_empty() => None,
            _ => Some(BACKGROUND),
        };
    }
    if let Some(first) = record.open.iter().map(|(_, at)| *at).min() {
        return left_running(first, record.turn_ms, below());
    }
    // Just ended, and the screen still shows the work.
    plain_work.then_some(Verdict {
        state: "unknown",
        mode: None,
        reason: "hook_turn_over",
    })
}

/// Codex does not say when a command that it left running ends. The command began between its
/// `PreToolUse` and the end of the turn, and lives below the agent.
fn left_running(first: u64, turn_end: u64, below: Option<Vec<u64>>) -> Option<Verdict> {
    let Some(starts) = below else {
        return verdict("unknown", "hook_background_not_certain");
    };
    let from = first.saturating_sub(START_MS);
    let to = turn_end.saturating_add(START_MS);
    if starts.iter().any(|at| (from..=to).contains(at)) {
        Some(BACKGROUND)
    } else if starts.iter().any(|at| *at > to) {
        // Something that the command may have started later.
        verdict("unknown", "hook_background_not_certain")
    } else {
        None
    }
}

/// Every fact with its witness, whatever the one state says.
/// `now_ms` is the moment of `captured_ms` on the clock of the record.
pub(super) fn signals(
    screen: Screen<'_>,
    record: &Record,
    now_ms: u64,
    captured_ms: u64,
) -> Vec<Signal> {
    let hook = |signal, at: u64| Signal {
        signal,
        source: "hook",
        confidence: "direct",
        at_ms: captured_ms.saturating_sub(now_ms.saturating_sub(at)),
    };
    let mut all = vec![hook(record.signal, record.at_ms)];
    if let Some((question, at)) = record.asked {
        all.push(hook(
            match question {
                Question::Approval => "approval",
                Question::Input => "waiting",
            },
            at,
        ));
    }
    if let Some(at) = record.sub_asked {
        all.push(hook("approval", at));
    }
    if record.background > 0 || (!record.open.is_empty() && record.signal == "done") {
        all.push(hook("background", record.turn_ms));
    }
    if record.watches > 0 {
        all.push(hook("monitoring", record.turn_ms));
    }
    let shown = match (screen.state, screen.mode) {
        ("working", Some(WorkMode::Background)) => "background",
        ("working", Some(WorkMode::Waiting)) => "delegated",
        ("working", None) => "working",
        ("blocked", _) => "blocked",
        ("idle", _) => "idle",
        ("done", _) => "done",
        ("down", _) => "down",
        _ => "unknown",
    };
    all.push(Signal {
        signal: shown,
        source: "screen",
        confidence: if shown == "unknown" {
            "none"
        } else {
            "inferred"
        },
        at_ms: captured_ms,
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 100_000;

    fn screen(state: &str) -> Screen<'_> {
        Screen {
            state,
            mode: None,
            still_ms: 0,
        }
    }
    fn with(state: &str, mode: WorkMode) -> Screen<'_> {
        Screen {
            mode: Some(mode),
            ..screen(state)
        }
    }
    /// A record in the text form that the hook writes.
    fn record(signal: &str, at: u64, more: &str) -> Record {
        let mut fields = ["0", "0", "-", "-", "-"];
        for part in more.split_whitespace() {
            let (name, value) = part.split_once('=').unwrap();
            let slot = ["bg", "watch", "asked", "sub", "open"]
                .iter()
                .position(|n| *n == name)
                .unwrap();
            fields[slot] = value;
        }
        let [bg, watch, asked, sub, open] = fields;
        Record::parse(&format!(
            "1/{at}/codex/{signal}/{bg}/{watch}/600.70/{at}/0/{asked}/{sub}/{open}"
        ))
        .unwrap()
    }
    fn shown(screen: Screen<'_>, record: &Record, below: Option<Vec<u64>>) -> (String, String) {
        match join(screen, record, NOW, || below) {
            None => (screen.state.into(), "screen".into()),
            Some(v) => (
                super::super::home::activity::label(v.state, v.mode).into(),
                v.reason.into(),
            ),
        }
    }
    fn state(screen: Screen<'_>, record: &Record, below: Option<Vec<u64>>) -> String {
        shown(screen, record, below).0
    }

    #[test]
    fn an_open_turn_is_working_where_the_screen_does_not_know() {
        for signal in ["working", "executing"] {
            // A tool may run for hours. Its age alone ends nothing.
            for at in [NOW, NOW - 5_000, 1] {
                let r = record(signal, at, "");
                assert_eq!(state(screen("unknown"), &r, None), "working");
                assert_eq!(state(screen("working"), &r, None), "working");
                // The turn itself runs, whatever goes on beside it.
                assert_eq!(
                    state(with("working", WorkMode::Background), &r, None),
                    "working"
                );
            }
        }
    }

    #[test]
    fn a_ready_prompt_that_stands_still_ends_a_turn_without_an_end() {
        for (still_ms, at, expected) in [
            (0, NOW - 60_000, "working"),
            (2_999, NOW - 60_000, "working"),
            (3_000, NOW - 60_000, "idle"),
            // The prompt was sent just now, and nothing is drawn yet.
            (60_000, NOW - 2_999, "working"),
        ] {
            let s = Screen {
                still_ms,
                ..screen("idle")
            };
            assert_eq!(state(s, &record("working", at, ""), None), expected);
        }
    }

    #[test]
    fn an_open_question_is_never_hidden() {
        let at = NOW - 60_000;
        for more in [
            format!("asked=a{at}"),
            format!("asked=i{at}"),
            format!("sub={at}"),
        ] {
            for signal in ["executing", "done"] {
                let r = record(signal, at, &format!("{more} bg=1"));
                for s in ["unknown", "idle"] {
                    assert_eq!(state(screen(s), &r, None), "blocked", "{signal} {more} {s}");
                }
                assert_eq!(shown(screen("blocked"), &r, None).1, "screen");
                // It was answered: the work goes on.
                assert_eq!(state(screen("working"), &r, None), "working");
            }
        }
        // In the first second the screen can still show the work from before the question.
        let r = record("executing", NOW - 1_000, &format!("asked=a{}", NOW - 1_000));
        assert_eq!(state(screen("working"), &r, None), "blocked");
    }

    #[test]
    fn a_hook_never_makes_a_pane_idle() {
        for signal in ["idle", "done", "interrupted", "failed", "ended", "unknown"] {
            for at in [NOW, NOW - 60_000] {
                let r = record(signal, at, "");
                for s in ["unknown", "working"] {
                    assert_ne!(state(screen(s), &r, Some(vec![])), "idle", "{signal} {s}");
                }
                assert_eq!(
                    shown(screen("idle"), &r, None),
                    ("idle".into(), "screen".into())
                );
            }
        }
    }

    #[test]
    fn a_turn_that_starts_by_itself_shows_after_a_second() {
        for (at, expected) in [(NOW - 1_000, "unknown"), (NOW - 1_001, "working")] {
            assert_eq!(
                state(screen("working"), &record("done", at, ""), None),
                expected
            );
        }
    }

    #[test]
    fn background_tasks_that_claude_counted() {
        for at in [NOW, NOW - 60_000] {
            let r = record("done", at, "bg=2");
            for s in ["idle", "unknown"] {
                assert_eq!(state(screen(s), &r, Some(vec![5])), "background");
                // The processes cannot be seen: the count stands.
                assert_eq!(state(screen(s), &r, None), "background");
                // Nothing runs below the agent any more, and the screen shows no task.
                assert_eq!(state(screen(s), &r, Some(vec![])), s);
            }
            for mode in [WorkMode::Background, WorkMode::Waiting] {
                assert_eq!(shown(with("working", mode), &r, None).1, "screen");
            }
        }
        // A watch is a fact of its own. It does not make the agent busy.
        let r = record("done", NOW - 60_000, "watch=1");
        assert_eq!(state(screen("idle"), &r, Some(vec![5])), "idle");
        assert!(signals(screen("idle"), &r, NOW, NOW)
            .iter()
            .any(|s| s.signal == "monitoring"));
    }

    #[test]
    fn a_command_that_codex_left_running() {
        // It was asked for at 20 s, and the turn ended at 30 s.
        let r = record("done", 30_000, "open=ab.20000");
        for (below, expected) in [
            (Some(vec![20_100]), "background"),
            (Some(vec![1_000, 30_000]), "background"),
            (Some(vec![1_000]), "idle"), // older than the command: a server of the agent
            (Some(vec![]), "idle"),
            (Some(vec![1_000, 40_000]), "unknown"),
            (None, "unknown"),
        ] {
            assert_eq!(
                state(screen("idle"), &r, below.clone()),
                expected,
                "{below:?}"
            );
        }
        // In the next turn the turn counts.
        let r = record("working", NOW, "open=ab.20000");
        assert_eq!(state(screen("unknown"), &r, Some(vec![20_100])), "working");
    }

    #[test]
    fn a_pane_that_ended_stays_down() {
        let r = record("executing", NOW, "asked=a99999");
        assert_eq!(state(screen("down"), &r, None), "down");
    }

    #[test]
    fn each_fact_keeps_its_witness() {
        let r = record("done", 30_000, "bg=1 watch=1 asked=i29000 sub=28000");
        let all = signals(with("working", WorkMode::Waiting), &r, NOW, NOW + 7);
        let text: Vec<_> = all
            .iter()
            .map(|s| format!("{}/{}/{}/{}", s.signal, s.source, s.confidence, s.at_ms))
            .collect();
        assert_eq!(
            text,
            [
                "done/hook/direct/30007",
                "waiting/hook/direct/29007",
                "approval/hook/direct/28007",
                "background/hook/direct/30007",
                "monitoring/hook/direct/30007",
                "delegated/screen/inferred/100007",
            ]
        );
    }
}
