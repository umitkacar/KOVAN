//! One state from two witnesses: the screen of a pane, and what the hooks of its agent recorded.
//!
//! The rules are written down in docs/live-events.md. Two of them come before all others: an open
//! question to the operator is not hidden behind activity, and a hook never makes a pane `idle`
//! that the screen does not call idle. Without a record the screen decides alone, as before.
use super::{home::activity::WorkMode, hook::Child};
use crate::observe::hook::{Question, Record};
use serde::Serialize;

/// The screen is drawn after the event. For so long the hook knows better.
const DRAWN_MS: u64 = 1_000;
/// A ready prompt has to stand still for so long before it ends a turn whose end was not reported.
const STILL_MS: u64 = 3_000;

/// A single fact, kept beside the one state that is shown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(super) struct Signal {
    signal: &'static str,
    source: &'static str,
    confidence: &'static str,
    at_ms: u64,
    /// Of an open tool: what runs for it. Absent where the processes cannot be seen.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    work: Option<Work>,
}

/// The processes below the agent that began since the tool did. A tool without a process of its own
/// has none. Nothing here says that it is stuck: a caller compares two readings.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
struct Work {
    processes: usize,
    cpu_ms: u64,
}

/// What the screen says.
#[derive(Clone, Copy, Debug)]
pub(super) struct Screen<'a> {
    pub state: &'a str,
    pub mode: Option<WorkMode>,
    /// For how long at least the window has printed nothing.
    pub still_ms: u64,
}

/// The moment at which the records were read, on both clocks.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reading {
    /// The time that the whole snapshot carries, just before.
    pub captured_ms: u64,
    pub wall_ms: u64,
    /// The clock of the record.
    pub boot_ms: u64,
}

impl Reading {
    /// A time that still lies ahead is from no event of this agent.
    pub(super) fn accepts(&self, record: &Record) -> bool {
        record.newest() <= self.boot_ms
    }
    /// A time of the record as Unix milliseconds. Never later than the snapshot says it is.
    pub(super) fn wall(&self, at: u64) -> u64 {
        self.wall_ms
            .saturating_sub(self.age(at))
            .min(self.captured_ms)
    }
    fn age(&self, at: u64) -> u64 {
        self.boot_ms.saturating_sub(at)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Verdict {
    pub state: &'static str,
    pub mode: Option<WorkMode>,
    pub reason: &'static str,
    /// The event that decided, on the clock of the record. It is as old as it is.
    pub at_ms: u64,
}

const fn verdict(state: &'static str, reason: &'static str, at_ms: u64) -> Option<Verdict> {
    Some(Verdict {
        state,
        mode: None,
        reason,
        at_ms,
    })
}

const fn background(at_ms: u64) -> Option<Verdict> {
    Some(Verdict {
        state: "working",
        mode: Some(WorkMode::Background),
        reason: "hook_background_work",
        at_ms,
    })
}

/// Helpers do the agent's own work: it waits for them. A task that nobody can name counts as one, since nothing is promised then.
const fn helpers(at_ms: u64) -> Option<Verdict> {
    Some(Verdict {
        state: "working",
        mode: Some(WorkMode::Waiting),
        reason: "hook_helpers_work",
        at_ms,
    })
}

/// None: the screen stands as it is. The times of the record count from the start of the computer, and
/// so do the start times of the processes below the agent. Those are asked for only when they matter.
pub(super) fn join(
    screen: Screen<'_>,
    record: &Record,
    reading: Reading,
    below: impl FnOnce() -> Option<Vec<u64>>,
) -> Option<Verdict> {
    if matches!(screen.state, "down" | "blocked") {
        return None;
    }
    let works = screen.state == "working";
    if let Some(at) = record.questions.iter().map(|q| q.at).max() {
        // Work of the turn on the screen is the only sign that a person has answered. Work beside
        // the turn goes on while the question is open.
        if !works || screen.mode.is_some() || reading.age(at) <= DRAWN_MS {
            return verdict("blocked", "hook_question_open", at);
        }
    }
    match record.signal {
        "unknown" => None,
        "working" | "executing" => open_turn(screen, record, reading, below),
        // A new turn can start by itself, so work on the screen counts, but not the last picture of
        // the turn that has just ended. The start of a session ends no turn, and Codex reports it
        // together with the first prompt.
        "idle" if works => None,
        // The last line of Claude Code can name the shell alone, while a helper works beside it.
        "done" if screen.mode == Some(WorkMode::Background) && record.tasks.inner > 0 => {
            helpers(record.at_ms)
        }
        _ if works && (screen.mode.is_some() || reading.age(record.at_ms) > DRAWN_MS) => None,
        _ => after_turn(record, below).or(if works {
            verdict("unknown", "hook_turn_over", record.at_ms)
        } else {
            None
        }),
    }
}

fn open_turn(
    screen: Screen<'_>,
    record: &Record,
    reading: Reading,
    below: impl FnOnce() -> Option<Vec<u64>>,
) -> Option<Verdict> {
    let old = reading.age(record.at_ms) >= STILL_MS;
    let ready = screen.state == "idle" && screen.still_ms >= STILL_MS && old;
    // Either the end was not reported, or a command works without a word.
    let ended = ready
        && (record.open.is_empty()
            || below().is_some_and(|starts| {
                !record
                    .open
                    .iter()
                    .any(|open| starts.iter().any(|start| open.began(*start, u64::MAX)))
            }));
    if ended || (screen.state == "working" && screen.mode.is_none()) {
        None
    } else {
        verdict("working", "hook_turn_open", record.at_ms)
    }
}

fn after_turn(record: &Record, below: impl FnOnce() -> Option<Vec<u64>>) -> Option<Verdict> {
    // The count is from the last `Stop`. After an Esc nobody has counted, and the screen names the
    // tasks by itself.
    if record.signal == "done" {
        if record.tasks.inner > 0 {
            return helpers(record.at_ms);
        }
        if record.tasks.shells > 0 {
            return below()
                .is_none_or(|starts| !starts.is_empty())
                .then(|| background(record.at_ms))
                .flatten();
        }
    }
    if record.open.is_empty() {
        return None;
    }
    // Codex does not say when a command that it left running ends. It began between its
    // `PreToolUse` and the end of its turn, and lives below the agent.
    let end = record.turn_ms;
    let Some(starts) = below() else {
        return verdict("unknown", "hook_background_not_certain", end);
    };
    let is_one = |start: &u64| record.open.iter().any(|open| open.began(*start, end));
    // The command may have started something later and ended itself.
    let later = |start: &u64| record.open.iter().any(|open| *start > open.last(end));
    if starts.iter().any(is_one) {
        background(end)
    } else if starts.iter().any(later) {
        verdict("unknown", "hook_background_not_certain", end)
    } else {
        None
    }
}

/// Every fact with its witness, whatever the one state says.
/// The processes are asked for only when a tool is open.
pub(super) fn signals(
    screen: Screen<'_>,
    record: &Record,
    reading: Reading,
    children: impl FnOnce() -> Option<Vec<Child>>,
) -> Vec<Signal> {
    let hook = |signal, at: u64| Signal {
        signal,
        source: "hook",
        confidence: "direct",
        at_ms: reading.wall(at),
        work: None,
    };
    let mut all = vec![hook(record.signal, record.at_ms)];
    all.extend(record.questions.iter().map(|q| {
        let signal = match q.kind {
            Question::Approval => "approval",
            Question::Input => "waiting",
        };
        hook(signal, q.at)
    }));
    if record.tools().next().is_some() {
        let children = children();
        all.extend(record.tools().map(|tool| {
            let work = children.as_ref().map(|all| {
                let mine = all.iter().filter(|c| tool.began(c.started, u64::MAX));
                Work {
                    processes: mine.clone().count(),
                    cpu_ms: mine.map(|c| c.cpu_ms).sum(),
                }
            });
            Signal {
                work,
                ..hook("tool", tool.since())
            }
        }));
    }
    let tasks = record.tasks;
    if tasks.shells + tasks.inner > 0 || record.left_commands() {
        all.push(hook("background", record.turn_ms));
    }
    if tasks.watches > 0 {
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
        at_ms: reading.captured_ms,
        work: None,
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 100_000;
    const HERE: Reading = Reading {
        captured_ms: 5_000_000,
        wall_ms: 5_000_007,
        boot_ms: NOW,
    };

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
    fn still(state: &str, still_ms: u64) -> Screen<'_> {
        Screen {
            still_ms,
            ..screen(state)
        }
    }
    /// A record in the text form that the hook writes.
    fn record(signal: &str, at: u64, more: &str) -> Record {
        const NAMES: [&str; 5] = ["shells", "inner", "watch", "asked", "open"];
        let mut fields = ["0", "0", "0", "-", "-"];
        for part in more.split_whitespace() {
            let (name, value) = part.split_once('=').unwrap();
            fields[NAMES.iter().position(|n| *n == name).unwrap()] = value;
        }
        let [shells, inner, watch, asked, open] = fields;
        Record::parse(&format!(
            "2/{at}/codex/{signal}/{shells}/{inner}/{watch}/600.70/{at}/0/0/{asked}/{open}"
        ))
        .unwrap()
    }
    fn shown(screen: Screen<'_>, record: &Record, below: Option<Vec<u64>>) -> (String, String) {
        match join(screen, record, HERE, || below) {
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
            let r = record("working", at, "");
            assert_eq!(state(still("idle", still_ms), &r, None), expected);
        }
        // A command that works without a word is no end. Its process tells.
        let r = record("executing", 40_000, "open=ab.40000.0");
        for (below, expected) in [
            (Some(vec![1_000, 40_010]), "working"),
            (None, "working"),
            (Some(vec![1_000]), "idle"),
            (Some(vec![]), "idle"),
        ] {
            assert_eq!(state(still("idle", 60_000), &r, below), expected);
        }
    }

    #[test]
    fn an_open_question_is_not_hidden() {
        let at = NOW - 60_000;
        for more in [
            format!("asked=a.m.1.{at}"),
            format!("asked=i.m.n.{at}"),
            format!("asked=a.ab.1.{at}"),
            format!("asked=a.ab.1.7+a.cd.2.{at}"),
        ] {
            for signal in ["executing", "done", "interrupted"] {
                let r = record(signal, at, &format!("{more} shells=1"));
                for s in [
                    screen("unknown"),
                    screen("idle"),
                    still("idle", 60_000),
                    with("working", WorkMode::Background),
                    with("working", WorkMode::Waiting),
                ] {
                    assert_eq!(state(s, &r, Some(vec![])), "blocked", "{signal} {more}");
                }
                assert_eq!(shown(screen("blocked"), &r, None).1, "screen");
                // It was answered: the work goes on.
                assert_eq!(state(screen("working"), &r, None), "working");
            }
        }
        // In the first second the screen can still show the work from before the question.
        let r = record(
            "executing",
            NOW - 1_000,
            &format!("asked=a.m.1.{}", NOW - 1_000),
        );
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
    fn concurrent_work_does_not_answer_an_approval() {
        let more = "shells=1 asked=a.m.1.96000 open=a.95000.0";
        let r = record("executing", 95_000, more);
        for mode in [WorkMode::Background, WorkMode::Waiting] {
            let below = Some(vec![95_000]);
            assert_eq!(state(with("working", mode), &r, below), "blocked");
        }
        // Work of the turn itself does, once it can have been drawn.
        assert_eq!(state(screen("working"), &r, None), "working");
    }

    #[test]
    fn a_turn_that_starts_by_itself_shows_after_a_second() {
        assert_eq!(
            state(screen("working"), &record("idle", NOW, ""), None),
            "working"
        );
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
            let r = record("done", at, "shells=2");
            for s in ["idle", "unknown"] {
                assert_eq!(state(screen(s), &r, Some(vec![5])), "background");
                // The processes cannot be seen: the count stands.
                assert_eq!(state(screen(s), &r, None), "background");
                // Nothing runs below the agent any more.
                assert_eq!(state(screen(s), &r, Some(vec![])), s);
                // A sub-agent has no process of its own. It works for the agent, also beside a shell.
                for more in ["inner=1", "shells=1 inner=1"] {
                    let inner = record("done", at, more);
                    assert_eq!(state(screen(s), &inner, Some(vec![])), "waiting", "{more}");
                }
                // After an Esc nobody has counted.
                let r = record("interrupted", at, "shells=1 inner=1");
                assert_eq!(state(screen(s), &r, Some(vec![5])), s);
            }
            for mode in [WorkMode::Background, WorkMode::Waiting] {
                assert_eq!(shown(with("working", mode), &r, None).1, "screen");
            }
            // The screen names the shell alone, and the record knows of a helper.
            let both = record("done", at, "shells=1 inner=1");
            let shell = with("working", WorkMode::Background);
            assert_eq!(state(shell, &both, None), "waiting");
            // Work of a turn on the screen stands.
            assert_eq!(
                shown(screen("working"), &both, None).0,
                if at == NOW { "waiting" } else { "working" }
            );
        }
        // A watch is a fact of its own. It does not make the agent busy.
        let r = record("done", NOW - 60_000, "watch=1");
        assert_eq!(state(screen("idle"), &r, Some(vec![5])), "idle");
        assert!(signals(screen("idle"), &r, HERE, || None)
            .iter()
            .any(|s| s.signal == "monitoring"));
    }

    #[test]
    fn a_command_that_codex_left_running() {
        // It was asked for at 20 s, and its turn ended at 30 s. Another turn ended at 60 s.
        for signal in ["done", "interrupted"] {
            let r = record(signal, 60_000, "open=ab.20000.30000");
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
        }
        // In the next turn the turn counts.
        let r = record("working", NOW, "open=ab.20000.30000");
        assert_eq!(state(screen("unknown"), &r, Some(vec![20_100])), "working");
    }

    #[test]
    fn a_delayed_reading_does_not_renew_old_evidence() {
        // Somebody wants to know what is true after a request at 60 s. The question is from 50 s.
        let r = record("executing", 40_000, "asked=a.m.1.50000");
        for delay in [0, 7_200_000] {
            let late = Reading {
                captured_ms: HERE.captured_ms + delay,
                wall_ms: HERE.wall_ms + delay,
                boot_ms: HERE.boot_ms + delay,
            };
            let v = join(screen("unknown"), &r, late, || None).unwrap();
            assert_eq!((v.state, v.at_ms), ("blocked", 50_000));
            assert_eq!(late.wall(v.at_ms), 4_950_007);
            assert!(late.wall(v.at_ms) < HERE.wall_ms - 40_000);
            assert_eq!(
                signals(screen("unknown"), &r, late, || None)[1].at_ms,
                4_950_007,
                "{delay}"
            );
        }
        // No age ends a turn that is open: two hours without a word are still `working`.
        let late = Reading {
            captured_ms: HERE.captured_ms + 7_200_000,
            wall_ms: HERE.wall_ms + 7_200_000,
            boot_ms: HERE.boot_ms + 7_200_000,
        };
        let r = record("executing", 40_000, "open=ab.40000.0");
        let v = join(screen("unknown"), &r, late, || None).unwrap();
        assert_eq!((v.state, v.at_ms), ("working", 40_000));
        // Each state has the time of the event that it rests on.
        for (r, s, below, at) in [
            (record("working", 40_000, ""), "unknown", None, 40_000),
            (record("done", 40_000, "shells=1"), "idle", None, 40_000),
            (record("done", 40_000, "inner=1"), "idle", None, 40_000),
            (
                record("done", 40_000, "open=ab.20000.30000"),
                "idle",
                Some(vec![20_100]),
                40_000,
            ),
            (record("done", 99_500, ""), "working", None, 99_500),
        ] {
            let v = join(screen(s), &r, HERE, || below).unwrap();
            assert_eq!(v.at_ms, at, "{}", v.reason);
        }
    }

    #[test]
    fn a_time_ahead_of_the_reading_is_refused() {
        let at = NOW - 1;
        assert!(HERE.accepts(&record("working", NOW, "")));
        for more in [
            "asked=a.m.1.100001",
            "asked=i.m.n.100001",
            "asked=a.ab.1.7+a.cd.1.100001",
            "open=ab.100001.0",
            "open=ab.5.100001",
        ] {
            assert!(!HERE.accepts(&record("working", at, more)), "{more}");
        }
        assert!(!HERE.accepts(&record("working", NOW + 1, "")));
        // Between the start of the snapshot and the reading: true, and not later than the snapshot.
        assert_eq!(HERE.wall(NOW), HERE.captured_ms);
        assert_eq!(HERE.wall(NOW - 8), HERE.captured_ms - 1);
    }

    #[test]
    fn a_pane_that_ended_stays_down() {
        let r = record("executing", NOW, "asked=a.m.1.99999");
        assert_eq!(state(screen("down"), &r, None), "down");
    }

    #[test]
    fn an_open_tool_says_since_when_and_what_runs_for_it() {
        let child = |started, cpu_ms| Child { started, cpu_ms };
        // Two tools of the turn, and a command that an earlier turn left running.
        let r = record(
            "executing",
            40_000,
            "open=a.40000.0+b.60000.0+c.10000.20000",
        );
        let tools = |children: Option<Vec<Child>>| -> Vec<(u64, Option<Work>)> {
            signals(screen("unknown"), &r, HERE, || children)
                .iter()
                .filter(|s| s.signal == "tool")
                .map(|s| (s.at_ms, s.work))
                .collect()
        };
        let work = |processes, cpu_ms| Some(Work { processes, cpu_ms });
        let (first, second) = (4_940_007, 4_960_007);
        assert_eq!(tools(None), [(first, None), (second, None)]);
        // A server of the agent is older and is not counted.
        let all = vec![child(1_000, 9_000), child(40_010, 70), child(60_020, 5)];
        assert_eq!(
            tools(Some(all)),
            [(first, work(2, 75)), (second, work(1, 5))]
        );
        assert_eq!(
            tools(Some(vec![])),
            [(first, work(0, 0)), (second, work(0, 0))]
        );
        let one = signals(screen("unknown"), &r, HERE, || Some(vec![child(60_020, 5)]));
        let text = serde_json::to_value(&one[2]).unwrap();
        assert_eq!(
            text,
            serde_json::json!({"signal": "tool", "source": "hook", "confidence": "direct",
                               "at_ms": second, "processes": 1, "cpu_ms": 5})
        );
        assert!(serde_json::to_value(&one[0])
            .unwrap()
            .get("processes")
            .is_none());
    }

    #[test]
    fn each_fact_keeps_its_witness() {
        let r = record(
            "done",
            30_000,
            "shells=1 watch=1 asked=i.m.1.29000+a.ab.1.28000+a.cd.1.27000",
        );
        let all = signals(with("working", WorkMode::Waiting), &r, HERE, || {
            panic!("no tool is open")
        });
        let text: Vec<_> = all
            .iter()
            .map(|s| format!("{}/{}/{}/{}", s.signal, s.source, s.confidence, s.at_ms))
            .collect();
        assert_eq!(
            text,
            [
                "done/hook/direct/4930007",
                "waiting/hook/direct/4929007",
                "approval/hook/direct/4928007",
                "approval/hook/direct/4927007",
                "background/hook/direct/4930007",
                "monitoring/hook/direct/4930007",
                "delegated/screen/inferred/5000000",
            ]
        );
    }
}
