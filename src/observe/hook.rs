//! What the hooks of Claude Code and Codex say about their agent, kept as one small record.
//!
//! The record holds numbers and fixed words. No prompt, answer, tool name, path or identifier of
//! the provider gets into it. docs/live-events.md has the measured table behind the mapping.
use serde_json::Value;

/// Commands that were started and whose end was not reported. More than that are not needed to
/// say that something is open.
const OPEN_LIMIT: usize = 16;
const VERSION: &str = "1";
const SIGNALS: [&str; 8] = [
    "unknown",
    "idle",
    "working",
    "executing",
    "done",
    "failed",
    "interrupted",
    "ended",
];

pub(crate) fn provider(name: &str) -> Option<&'static str> {
    ["claude", "codex"].into_iter().find(|p| *p == name)
}

/// The agent process: its number and its start in clock ticks since boot.
pub(crate) type Process = (u32, u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Question {
    Approval,
    Input,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Record {
    /// The time of the newest event that decided `signal`. All times are milliseconds since the
    /// computer was started.
    pub at_ms: u64,
    pub provider: &'static str,
    pub signal: &'static str,
    /// Tasks and watches that go on after the turn, as the provider counts them.
    pub background: u32,
    pub watches: u32,
    pub process: Process,
    /// When the present turn began, or the last one ended. Nothing older can open a question.
    pub turn_ms: u64,
    /// The same for tools. Codex may leave a command running beyond its turn.
    pub cleared_ms: u64,
    /// The newest question of the main turn that nothing has closed yet.
    pub asked: Option<(Question, u64)>,
    /// The same of a sub-agent. The main turn goes on beside it and does not close it.
    pub sub_asked: Option<u64>,
    /// Tools without a reported end: a short hash of the call and the time of its start.
    pub open: Vec<(u32, u64)>,
}

impl Record {
    fn new(provider: &'static str, process: Process) -> Self {
        Self {
            at_ms: 0,
            provider,
            signal: "unknown",
            background: 0,
            watches: 0,
            process,
            turn_ms: 0,
            cleared_ms: 0,
            asked: None,
            sub_asked: None,
            open: Vec::new(),
        }
    }

    /// Only `0-9 a-z / . + -`: the text goes into a tmux format and a tmux command.
    pub(crate) fn text(&self) -> String {
        let asked = match self.asked {
            None => "-".into(),
            Some((Question::Approval, at)) => format!("a{at}"),
            Some((Question::Input, at)) => format!("i{at}"),
        };
        let sub_asked = self.sub_asked.map_or("-".into(), |at| at.to_string());
        let open: Vec<_> = self
            .open
            .iter()
            .map(|(id, at)| format!("{id:x}.{at}"))
            .collect();
        let open = if open.is_empty() {
            "-".into()
        } else {
            open.join("+")
        };
        format!(
            "{VERSION}/{}/{}/{}/{}/{}/{}.{}/{}/{}/{asked}/{sub_asked}/{open}",
            self.at_ms,
            self.provider,
            self.signal,
            self.background,
            self.watches,
            self.process.0,
            self.process.1,
            self.turn_ms,
            self.cleared_ms,
        )
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.split('/').collect();
        let &[VERSION, at, kind, signal, background, watches, process, turn, cleared, asked, sub_asked, open] =
            fields.as_slice()
        else {
            return None;
        };
        let (pid, started) = process.split_once('.')?;
        let asked = match asked.split_at_checked(1)? {
            ("-", "") => None,
            ("a", at) => Some((Question::Approval, at.parse().ok()?)),
            ("i", at) => Some((Question::Input, at.parse().ok()?)),
            _ => return None,
        };
        let open = if open == "-" {
            Vec::new()
        } else {
            open.split('+')
                .map(|entry| {
                    let (id, at) = entry.split_once('.')?;
                    Some((u32::from_str_radix(id, 16).ok()?, at.parse().ok()?))
                })
                .collect::<Option<Vec<_>>>()?
        };
        (open.len() <= OPEN_LIMIT).then_some(())?;
        Some(Self {
            at_ms: at.parse().ok()?,
            provider: provider(kind)?,
            signal: SIGNALS.into_iter().find(|s| *s == signal)?,
            background: background.parse().ok()?,
            watches: watches.parse().ok()?,
            process: (pid.parse().ok()?, started.parse().ok()?),
            turn_ms: turn.parse().ok()?,
            cleared_ms: cleared.parse().ok()?,
            asked,
            sub_asked: match sub_asked {
                "-" => None,
                at => Some(at.parse().ok()?),
            },
            open,
        })
    }

    fn turn_is_over(&self) -> bool {
        matches!(
            self.signal,
            "idle" | "done" | "failed" | "interrupted" | "ended"
        )
    }
}

/// What one hook document changes. Everything else in it is dropped here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Event {
    signal: Option<&'static str>,
    /// Tasks and watches, where the provider counted them.
    counted: Option<(u32, u32)>,
    asks: Option<Question>,
    sub_asks: bool,
    /// The turn began or ended: no earlier question of the main turn is open.
    turns: bool,
    /// A sub-agent went on, or none can be left: no earlier question of one is open.
    sub_answers: bool,
    opens: Option<u32>,
    closes: Option<u32>,
    /// No earlier tool is running.
    clears: bool,
}

/// FNV-1a. It only tells calls of one pane apart, so 32 bits are enough.
fn short(id: &Value) -> Option<u32> {
    let id = id.as_str().filter(|id| !id.is_empty())?;
    Some(id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    }))
}

fn counted(doc: &Value) -> Option<(u32, u32)> {
    let tasks = doc["background_tasks"].as_array()?;
    let watches = tasks.iter().filter(|t| t["type"] == "monitor").count();
    Some((
        u32::try_from(tasks.len() - watches).ok()?,
        u32::try_from(watches).ok()?,
    ))
}

/// At the end of a turn: nobody is left who could still ask beside the main turn. A shell in the
/// background asks nothing.
fn no_sub_agent(doc: &Value) -> bool {
    doc["background_tasks"].as_array().is_some_and(|tasks| {
        tasks
            .iter()
            .all(|t| matches!(t["type"].as_str(), Some("shell" | "monitor")))
    })
}

/// None for an event that says nothing about the state, or that this version does not know.
pub(crate) fn event(provider: &str, doc: &Value) -> Option<Event> {
    let name = doc["hook_event_name"].as_str()?;
    let base = Event::default();
    // A sub-agent works beside the main turn. Only its question reaches the operator.
    if doc["agent_id"].as_str().is_some_and(|id| !id.is_empty()) {
        return match name {
            "PermissionRequest" => Some(Event {
                sub_asks: true,
                ..base
            }),
            "PostToolUse" | "PostToolUseFailure" => Some(Event {
                sub_answers: true,
                ..base
            }),
            _ => None,
        };
    }
    let over = Event {
        turns: true,
        sub_answers: true,
        clears: true,
        ..base
    };
    Some(match name {
        "SessionStart" if doc["source"] == "compact" => return None,
        "SessionStart" => Event {
            signal: Some("idle"),
            ..over
        },
        // Codex may still run a command of the turn before.
        "UserPromptSubmit" => Event {
            signal: Some("working"),
            turns: true,
            clears: provider == "claude",
            ..base
        },
        "PreToolUse" => Event {
            signal: Some("executing"),
            opens: short(&doc["tool_use_id"]),
            asks: matches!(
                doc["tool_name"].as_str(),
                Some("AskUserQuestion" | "ExitPlanMode" | "request_user_input")
            )
            .then_some(Question::Input),
            ..base
        },
        "PermissionRequest" => Event {
            asks: Some(Question::Approval),
            ..base
        },
        "PostToolUse" | "PostToolUseFailure" => Event {
            signal: Some("working"),
            closes: short(&doc["tool_use_id"]),
            ..base
        },
        "PermissionDenied" | "PreCompact" => Event {
            signal: Some("working"),
            ..base
        },
        "PostCompact" => Event {
            signal: Some(if doc["trigger"] == "manual" {
                "done"
            } else {
                "working"
            }),
            ..base
        },
        // Claude counts what goes on. Codex does not, and leaves its open commands open.
        "Stop" => Event {
            signal: Some("done"),
            counted: counted(doc),
            turns: true,
            sub_answers: no_sub_agent(doc),
            clears: provider == "claude",
            ..base
        },
        "StopFailure" => Event {
            signal: Some("failed"),
            ..over
        },
        "Interrupt" => Event {
            signal: Some("interrupted"),
            ..over
        },
        "SessionEnd" => Event {
            signal: Some("ended"),
            counted: Some((0, 0)),
            ..over
        },
        _ => return None,
    })
}

/// The record after `event`, which began at `at_ms`. Hooks run beside each other, so an older event
/// can arrive after a newer one. Each part of the record is compared with its own time: an old
/// event closes and opens only what belongs to it, and never replaces something newer.
/// Of two events in one millisecond a question stays open; the screen can still end it.
pub(crate) fn apply(
    before: Option<Record>,
    event: Event,
    at_ms: u64,
    provider: &'static str,
    process: Process,
) -> Record {
    let mut record = before
        .filter(|r| r.provider == provider && r.process == process)
        .unwrap_or_else(|| Record::new(provider, process));
    if event.clears {
        record.cleared_ms = record.cleared_ms.max(at_ms);
        record.open.retain(|(_, opened)| *opened >= at_ms);
    }
    if let Some(id) = event.closes {
        record
            .open
            .retain(|(open, opened)| *open != id || *opened > at_ms);
    }
    if let Some(id) = event.opens {
        let known = record.open.iter().any(|(open, _)| *open == id);
        if !known && at_ms >= record.cleared_ms {
            if record.open.len() == OPEN_LIMIT {
                record.open.remove(0);
            }
            record.open.push((id, at_ms));
        }
    }
    // The answer to a question has no event of its own. The end of a tool answers it only when no
    // other tool is open: of two at once, the one that ends need not be the one that asked.
    if event.turns {
        record.turn_ms = record.turn_ms.max(at_ms);
    }
    let answered = event.turns || (event.closes.is_some() && record.open.is_empty());
    if answered && record.asked.is_some_and(|(_, asked)| asked < at_ms) {
        record.asked = None;
    }
    if event.sub_answers && record.sub_asked.is_some_and(|asked| asked < at_ms) {
        record.sub_asked = None;
    }
    if let Some(question) = event.asks {
        let newest = record.asked.is_none_or(|(_, asked)| asked <= at_ms);
        if newest && at_ms >= record.turn_ms {
            record.asked = Some((question, at_ms));
        }
    }
    if event.sub_asks && at_ms >= record.cleared_ms {
        record.sub_asked = record.sub_asked.max(Some(at_ms));
    }
    if at_ms < record.at_ms {
        return record;
    }
    if let Some((background, watches)) = event.counted {
        record.background = background;
        record.watches = watches;
    }
    if let Some(signal) = event.signal {
        // A tool can end after its turn. That does not start another turn.
        if event.closes.is_none() || !record.turn_is_over() {
            record.signal = signal;
            record.at_ms = at_ms;
        }
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AGENT: Process = (600, 70);

    fn doc(name: &str, more: Value) -> Value {
        let mut doc = json!({"hook_event_name": name, "session_id": "PRIVATE", "cwd": "/PRIVATE",
                             "prompt": "PRIVATE", "tool_input": {"command": "PRIVATE"},
                             "last_assistant_message": "PRIVATE"});
        for (key, value) in more.as_object().unwrap() {
            doc[key] = value.clone();
        }
        doc
    }

    /// Events with their times, through the text form after each step.
    fn play(provider_name: &str, events: &[(u64, &str, Value)]) -> Record {
        let kind = provider(provider_name).unwrap();
        let mut record: Option<Record> = None;
        for (at, name, more) in events {
            if let Some(event) = event(kind, &doc(name, more.clone())) {
                let next = apply(record, event, *at, kind, AGENT);
                let text = next.text();
                assert!(!text.contains("PRIVATE"), "{text}");
                assert!(
                    text.bytes().all(|b| b.is_ascii_digit()
                        || b.is_ascii_lowercase()
                        || b"/.+-".contains(&b)),
                    "{text}"
                );
                assert_eq!(Record::parse(&text).as_ref(), Some(&next));
                record = Some(next);
            }
        }
        record.expect("no event was known")
    }

    fn tool(id: &str) -> Value {
        json!({"tool_name": "Bash", "tool_use_id": id})
    }

    #[test]
    fn a_normal_turn() {
        let mut events = vec![
            (1, "SessionStart", json!({"source": "startup"})),
            (2, "UserPromptSubmit", json!({})),
            (3, "PreToolUse", tool("a")),
        ];
        for provider in ["claude", "codex"] {
            assert_eq!(play(provider, &events[..1]).signal, "idle");
            assert_eq!(play(provider, &events[..2]).signal, "working");
            let running = play(provider, &events);
            assert_eq!(running.signal, "executing");
            assert_eq!(running.open.len(), 1);
        }
        events.push((4, "PostToolUse", tool("a")));
        events.push((5, "Stop", json!({"background_tasks": []})));
        let end = play("claude", &events);
        assert_eq!((end.signal, end.at_ms, end.open.len()), ("done", 5, 0));
    }

    #[test]
    fn escape_ends_the_turn_without_a_stop() {
        for provider in ["claude", "codex"] {
            let r = play(
                provider,
                &[
                    (1, "UserPromptSubmit", json!({})),
                    (2, "PreToolUse", tool("a")),
                    (3, "Interrupt", json!({"reason": "stop"})),
                ],
            );
            assert_eq!((r.signal, r.open.len()), ("interrupted", 0));
        }
    }

    #[test]
    fn a_question_stays_open_until_something_answers_it() {
        let asked = [
            (1, "UserPromptSubmit", json!({})),
            (2, "PreToolUse", tool("a")),
            (3, "PermissionRequest", json!({"tool_name": "Bash"})),
        ];
        assert_eq!(play("claude", &asked).asked, Some((Question::Approval, 3)));
        for (name, more) in [
            ("PostToolUse", tool("a")),
            ("Interrupt", json!({"reason": "permission_denied"})),
            ("Stop", json!({})),
            ("UserPromptSubmit", json!({})),
            ("SessionEnd", json!({})),
        ] {
            let mut events = asked.to_vec();
            events.push((4, name, more));
            assert_eq!(play("claude", &events).asked, None, "{name}");
        }
    }

    #[test]
    fn the_end_of_another_tool_answers_no_question() {
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (2, "PreToolUse", tool("a")),
            (2, "PreToolUse", tool("b")),
            (3, "PermissionRequest", json!({"tool_name": "Bash"})),
            (4, "PostToolUse", tool("a")),
        ];
        assert!(play("claude", &events).asked.is_some());
        events.push((5, "PostToolUse", tool("b")));
        assert!(play("claude", &events).asked.is_none());
    }

    #[test]
    fn a_sub_agent_does_not_change_the_main_turn() {
        let sub = |name| (4, name, json!({"agent_id": "s1", "tool_use_id": "z"}));
        let base = [
            (1, "UserPromptSubmit", json!({})),
            (
                3,
                "Stop",
                json!({"background_tasks": [{"type": "subagent"}]}),
            ),
        ];
        let before = play("claude", &base);
        assert_eq!((before.signal, before.background), ("done", 1));
        for name in [
            "PreToolUse",
            "PostToolUse",
            "SubagentStart",
            "SubagentStop",
            "Stop",
        ] {
            let mut events = base.to_vec();
            events.push(sub(name));
            assert_eq!(play("claude", &events), before, "{name}");
        }
    }

    #[test]
    fn the_question_of_a_sub_agent_is_open_beside_the_main_turn() {
        let sub = |at, name| (at, name, json!({"agent_id": "s1", "tool_use_id": "z"}));
        let running = json!({"background_tasks": [{"type": "subagent"}]});
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            sub(2, "PermissionRequest"),
            (3, "Stop", running.clone()),
            // Another sub-agent has reported back, which starts a turn by itself.
            (4, "UserPromptSubmit", json!({})),
            (5, "PreToolUse", tool("a")),
            (6, "PostToolUse", tool("a")),
            (7, "Stop", running),
        ];
        for n in 2..=events.len() {
            let r = play("claude", &events[..n]);
            assert_eq!((r.sub_asked, r.asked), (Some(2), None), "{n}");
        }
        for (name, more) in [
            ("PostToolUse", json!({"agent_id": "s1", "tool_use_id": "z"})),
            ("Stop", json!({"background_tasks": []})),
            (
                "Stop",
                json!({"background_tasks": [{"type": "shell"}, {"type": "monitor"}]}),
            ),
            ("Interrupt", json!({})),
            ("SessionEnd", json!({})),
        ] {
            events.push((8, name, more));
            assert_eq!(play("claude", &events).sub_asked, None, "{name}");
            events.pop();
        }
        events.push(sub(9, "PermissionRequest"));
        events.push(sub(8, "PostToolUse"));
        assert_eq!(play("claude", &events).sub_asked, Some(9));
    }

    #[test]
    fn a_late_event_of_an_earlier_turn_opens_nothing() {
        for name in ["PermissionRequest", "PreToolUse"] {
            for end in ["Stop", "Interrupt"] {
                let mut late = tool("b");
                late["tool_name"] = json!("AskUserQuestion");
                let r = play(
                    "claude",
                    &[
                        (1, "UserPromptSubmit", json!({})),
                        (2, "PreToolUse", tool("a")),
                        (4, end, json!({})),
                        (5, "UserPromptSubmit", json!({})),
                        (3, name, late),
                    ],
                );
                assert_eq!((r.asked, r.open.len(), r.signal), (None, 0, "working"));
            }
        }
        // Codex can leave a command running, so its late start still counts, but not after an Esc.
        for (end, open) in [("Stop", 1), ("Interrupt", 0)] {
            let r = play(
                "codex",
                &[
                    (1, "UserPromptSubmit", json!({})),
                    (4, end, json!({})),
                    (5, "UserPromptSubmit", json!({})),
                    (3, "PreToolUse", tool("a")),
                ],
            );
            assert_eq!((r.open.len(), r.signal), (open, "working"), "{end}");
        }
    }

    #[test]
    fn an_older_question_does_not_replace_a_newer_one() {
        let ask = json!({"tool_name": "AskUserQuestion", "tool_use_id": "a"});
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (5, "PermissionRequest", json!({})),
            (3, "PreToolUse", ask),
        ];
        assert_eq!(play("claude", &events).asked, Some((Question::Approval, 5)));
        events.push((4, "PostToolUse", tool("a")));
        assert_eq!(play("claude", &events).asked, Some((Question::Approval, 5)));
        events.push((6, "Stop", json!({})));
        assert_eq!(play("claude", &events).asked, None);
    }

    #[test]
    fn a_late_boundary_keeps_what_came_after_it() {
        let r = play(
            "claude",
            &[
                (1, "Stop", json!({})),
                (6, "PreToolUse", tool("a")),
                (7, "PermissionRequest", json!({})),
                (5, "UserPromptSubmit", json!({})),
            ],
        );
        assert_eq!(r.asked, Some((Question::Approval, 7)));
        assert_eq!((r.open.len(), r.signal, r.turn_ms), (1, "executing", 5));
    }

    #[test]
    fn the_order_of_arrival_does_not_change_the_end() {
        // Two tools at once, one question, one answer: every order of the parallel part.
        let part = [
            (2, "PreToolUse", tool("a")),
            (3, "PreToolUse", tool("b")),
            (4, "PermissionRequest", json!({})),
        ];
        let start = (1, "UserPromptSubmit", json!({}));
        let end = (9, "Stop", json!({"background_tasks": []}));
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let mut events = vec![start.clone()];
            events.extend(order.map(|n| part[n].clone()));
            let r = play("claude", &events);
            assert_eq!(
                (r.asked, r.open.len()),
                (Some((Question::Approval, 4)), 2),
                "{order:?}"
            );
            events.insert(1 + order[0], end.clone());
            let r = play("claude", &events);
            assert_eq!(
                (r.asked, r.open.len(), r.signal),
                (None, 0, "done"),
                "{order:?}"
            );
        }
    }

    #[test]
    fn background_work_is_counted_by_claude_and_left_open_by_codex() {
        let tasks = json!({"background_tasks": [{"type": "shell", "command": "PRIVATE"},
                                                {"type": "monitor", "description": "PRIVATE"}]});
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (2, "PreToolUse", tool("a")),
            (3, "Stop", tasks),
        ];
        let claude = play("claude", &events);
        assert_eq!(
            (claude.background, claude.watches, claude.open.len()),
            (1, 1, 0)
        );
        let codex = play("codex", &events);
        assert_eq!(codex.open, [(short(&json!("a")).unwrap(), 2)]);
        // The next turn does not end the command. Its own late end does, and starts no turn.
        events.push((4, "UserPromptSubmit", json!({})));
        events.push((5, "Stop", json!({})));
        assert_eq!(play("codex", &events).open.len(), 1);
        events.push((6, "PostToolUse", tool("a")));
        let end = play("codex", &events);
        assert_eq!((end.signal, end.open.len()), ("done", 0));
    }

    #[test]
    fn compaction() {
        let mut events = vec![
            (1, "SessionStart", json!({"source": "startup"})),
            (2, "PreCompact", json!({"trigger": "manual"})),
        ];
        assert_eq!(play("claude", &events).signal, "working");
        events.push((3, "SessionStart", json!({"source": "compact"})));
        assert_eq!(play("claude", &events).signal, "working");
        events.push((4, "PostCompact", json!({"trigger": "manual"})));
        assert_eq!(play("claude", &events).signal, "done");
        // In the middle of a turn the work goes on.
        events.push((5, "UserPromptSubmit", json!({})));
        events.push((6, "PreCompact", json!({"trigger": "auto"})));
        events.push((7, "PostCompact", json!({"trigger": "auto"})));
        assert_eq!(play("claude", &events).signal, "working");
    }

    #[test]
    fn late_and_doubled_events() {
        let r = play(
            "claude",
            &[
                (1, "UserPromptSubmit", json!({})),
                (9, "Stop", json!({"background_tasks": []})),
                (8, "PreToolUse", tool("a")),
                (8, "PermissionRequest", json!({})),
                (7, "UserPromptSubmit", json!({})),
                (9, "Stop", json!({"background_tasks": []})),
            ],
        );
        assert_eq!(
            (r.signal, r.at_ms, r.asked, r.open.len()),
            ("done", 9, None, 0)
        );
        // A question that is newer than the late end of a tool stays.
        let r = play(
            "claude",
            &[
                (1, "UserPromptSubmit", json!({})),
                (5, "PreToolUse", tool("b")),
                (6, "PermissionRequest", json!({})),
                (4, "PostToolUse", tool("a")),
            ],
        );
        assert_eq!(r.asked, Some((Question::Approval, 6)));
    }

    #[test]
    fn another_process_or_provider_starts_empty() {
        let stop = event("claude", &doc("PermissionRequest", json!({}))).unwrap();
        let old = apply(None, stop, 5, "claude", AGENT);
        let next = event("claude", &doc("UserPromptSubmit", json!({}))).unwrap();
        for (kind, process) in [
            ("claude", (600, 71)),
            ("claude", (601, 70)),
            ("codex", AGENT),
        ] {
            // Even with an older time: it is not the same story.
            let r = apply(Some(old.clone()), next, 3, kind, process);
            assert_eq!((r.asked, r.signal, r.at_ms), (None, "working", 3));
        }
    }

    #[test]
    fn unknown_input_changes_nothing() {
        for bad in [
            json!(null),
            json!([]),
            json!({}),
            json!({"hook_event_name": 5}),
            json!({"hook_event_name": "Notification", "notification_type": "permission_prompt"}),
            json!({"hook_event_name": "Elsewhere"}),
            json!({"hook_event_name": "SubagentStop"}),
        ] {
            assert_eq!(event("claude", &bad), None, "{bad}");
        }
        assert!(Record::parse("1/5/claude/done/0/0/6.7/1/1/-/-/-").is_some());
        for bad in [
            "",
            "1",
            "2/5/claude/done/0/0/6.7/1/1/-/-/-",
            "1/5/other/done/0/0/6.7/1/1/-/-/-",
            "1/5/claude/approved/0/0/6.7/1/1/-/-/-",
            "1/x/claude/done/0/0/6.7/1/1/-/-/-",
            "1/5/claude/done/0/0/6/1/1/-/-/-",
            "1/5/claude/done/0/0/6.7/1/1//-/-",
            "1/5/claude/done/0/0/6.7/1/1/z9/-/-",
            "1/5/claude/done/0/0/6.7/1/1/-/z/-",
            "1/5/claude/done/0/0/6.7/x/1/-/-/-",
            "1/5/claude/done/0/0/6.7/-/-",
            "1/5/claude/done/0/0/6.7/1/1/-/-/q.1",
            "1/5/claude/done/0/0/6.7/1/1/-/-/-/more",
        ] {
            assert_eq!(Record::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn open_tools_are_bounded() {
        let mut events = vec![(1, "UserPromptSubmit", json!({}))];
        for n in 0..40 {
            events.push((2 + n, "PreToolUse", tool(&format!("t{n}"))));
        }
        let r = play("codex", &events);
        assert_eq!(r.open.len(), OPEN_LIMIT);
        assert_eq!(r.open.last().unwrap().1, 41);
    }
}
