//! What the hooks of Claude Code and Codex say about their agent, kept as one small record.
//!
//! The record holds numbers and fixed words. No prompt, answer, tool name, path or identifier of
//! the provider gets into it. docs/live-events.md has the measured table behind the mapping.
use serde_json::Value;

/// The oldest is dropped beyond this. Commands of earlier turns that have ended are taken out
/// before, so a command that still runs is not pushed out by them.
const LIST_LIMIT: usize = 16;
const VERSION: &str = "2";
/// Process starts are known to a hundredth of a second, on the clock of the record.
const START_MS: u64 = 50;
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

/// A tool without a reported end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Open {
    /// A short hash of the call.
    id: u32,
    from: u64,
    /// When its turn ended. Only Codex leaves a command open beyond that.
    to: Option<u64>,
}

impl Open {
    /// Whether a process that began at `start` can be this command. `end` stands in for the end of
    /// a turn that still runs.
    pub(crate) fn began(&self, start: u64, end: u64) -> bool {
        (self.from.saturating_sub(START_MS)..=self.last(end)).contains(&start)
    }
    pub(crate) fn last(&self, end: u64) -> u64 {
        self.to.unwrap_or(end).saturating_add(START_MS)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Tasks {
    /// Commands in the background: each has a process.
    pub shells: u32,
    /// Sub-agents and other tasks inside the agent, without a process of their own.
    pub inner: u32,
    pub watches: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Record {
    /// The time of the newest event that decided `signal`. All times are milliseconds since the
    /// computer was started.
    pub at_ms: u64,
    pub provider: &'static str,
    pub signal: &'static str,
    /// What goes on after the turn, as the provider counted it at the last `Stop`.
    pub tasks: Tasks,
    pub process: Process,
    /// When the present turn began, or the last one ended. Nothing older can open a question.
    pub turn_ms: u64,
    /// The same for tools.
    cleared_ms: u64,
    /// Nothing older can open a question of a sub-agent.
    alone_ms: u64,
    /// The newest question of the main turn that nothing has closed yet.
    pub asked: Option<(Question, u64)>,
    /// Sub-agents that wait for a person: a short hash of the sub-agent and the time. The main turn
    /// and other sub-agents go on beside them and close nothing.
    pub subs: Vec<(u32, u64)>,
    pub open: Vec<Open>,
}

fn list(items: impl Iterator<Item = String>) -> String {
    let items: Vec<_> = items.collect();
    if items.is_empty() {
        "-".into()
    } else {
        items.join("+")
    }
}

fn parse_list<T>(text: &str, item: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    if text == "-" {
        return Some(Vec::new());
    }
    let items = text.split('+').map(item).collect::<Option<Vec<_>>>()?;
    (items.len() <= LIST_LIMIT).then_some(items)
}

fn push<T>(items: &mut Vec<T>, item: T) {
    if items.len() == LIST_LIMIT {
        items.remove(0);
    }
    items.push(item);
}

impl Record {
    fn new(provider: &'static str, process: Process) -> Self {
        Self {
            at_ms: 0,
            provider,
            signal: "unknown",
            tasks: Tasks::default(),
            process,
            turn_ms: 0,
            cleared_ms: 0,
            alone_ms: 0,
            asked: None,
            subs: Vec::new(),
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
        let subs = list(self.subs.iter().map(|(id, at)| format!("{id:x}.{at}")));
        let open = list(
            self.open
                .iter()
                .map(|o| format!("{:x}.{}.{}", o.id, o.from, o.to.unwrap_or(0))),
        );
        let Tasks {
            shells,
            inner,
            watches,
        } = self.tasks;
        format!(
            "{VERSION}/{}/{}/{}/{shells}/{inner}/{watches}/{}.{}/{}/{}/{}/{asked}/{subs}/{open}",
            self.at_ms,
            self.provider,
            self.signal,
            self.process.0,
            self.process.1,
            self.turn_ms,
            self.cleared_ms,
            self.alone_ms,
        )
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.split('/').collect();
        let &[VERSION, at, kind, signal, shells, inner, watches, process, turn, cleared, alone, asked, subs, open] =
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
        let hash = |id: &str| u32::from_str_radix(id, 16).ok();
        Some(Self {
            at_ms: at.parse().ok()?,
            provider: provider(kind)?,
            signal: SIGNALS.into_iter().find(|s| *s == signal)?,
            tasks: Tasks {
                shells: shells.parse().ok()?,
                inner: inner.parse().ok()?,
                watches: watches.parse().ok()?,
            },
            process: (pid.parse().ok()?, started.parse().ok()?),
            turn_ms: turn.parse().ok()?,
            cleared_ms: cleared.parse().ok()?,
            alone_ms: alone.parse().ok()?,
            asked,
            subs: parse_list(subs, |entry| {
                let (id, at) = entry.split_once('.')?;
                Some((hash(id)?, at.parse().ok()?))
            })?,
            open: parse_list(open, |entry| {
                let mut parts = entry.split('.');
                let open = Open {
                    id: hash(parts.next()?)?,
                    from: parts.next()?.parse().ok()?,
                    to: Some(parts.next()?.parse().ok()?).filter(|to| *to > 0),
                };
                parts.next().is_none().then_some(open)
            })?,
        })
    }

    /// The newest time in the record, whatever it belongs to.
    pub(crate) fn newest(&self) -> u64 {
        [self.at_ms, self.turn_ms, self.cleared_ms, self.alone_ms]
            .into_iter()
            .chain(self.asked.iter().map(|(_, at)| *at))
            .chain(self.subs.iter().map(|(_, at)| *at))
            .chain(self.open.iter().map(|o| o.from.max(o.to.unwrap_or(0))))
            .fold(0, u64::max)
    }

    fn turn_is_over(&self) -> bool {
        matches!(
            self.signal,
            "idle" | "done" | "failed" | "interrupted" | "ended"
        )
    }

    pub(crate) fn left_commands(&self) -> bool {
        self.open.iter().any(|o| o.to.is_some())
    }

    /// Take out the commands of earlier turns whose process is gone. `starts` are the start times of
    /// all processes below the agent. Codex reports no such end.
    pub(crate) fn forget_ended(&mut self, starts: &[u64]) {
        self.open
            .retain(|o| o.to.is_none() || starts.iter().any(|start| o.began(*start, 0)));
    }
}

/// What one hook document changes. Everything else in it is dropped here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Event {
    signal: Option<&'static str>,
    counted: Option<Tasks>,
    asks: Option<Question>,
    /// The turn began or ended: no earlier question of the main turn is open.
    pub(crate) turns: bool,
    opens: Option<u32>,
    closes: Option<u32>,
    /// No earlier tool is running.
    clears: bool,
    /// The turn ended, and a command of it can go on.
    leaves: bool,
    /// A sub-agent waits for a person, or went on.
    sub_asks: Option<u32>,
    sub_answers: Option<u32>,
    /// No earlier question of a sub-agent is open.
    alone: bool,
}

/// FNV-1a. It only tells calls of one pane apart, so 32 bits are enough.
fn short(id: &Value) -> Option<u32> {
    let id = id.as_str().filter(|id| !id.is_empty())?;
    Some(id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    }))
}

fn counted(doc: &Value) -> Option<Tasks> {
    let mut tasks = Tasks::default();
    for task in doc["background_tasks"].as_array()? {
        *match task["type"].as_str() {
            Some("shell") => &mut tasks.shells,
            Some("monitor") => &mut tasks.watches,
            _ => &mut tasks.inner,
        } += 1;
    }
    Some(tasks)
}

/// None for an event that says nothing about the state, or that this version does not know.
pub(crate) fn event(provider: &str, doc: &Value) -> Option<Event> {
    let name = doc["hook_event_name"].as_str()?;
    let base = Event::default();
    // A sub-agent works beside the main turn. Only its question reaches the operator.
    if let Some(agent) = short(&doc["agent_id"]) {
        return match name {
            "PermissionRequest" => Some(Event {
                sub_asks: Some(agent),
                ..base
            }),
            // `SubagentStop` also comes for agents that never asked. Then it finds no question.
            "PostToolUse" | "PostToolUseFailure" | "SubagentStop" => Some(Event {
                sub_answers: Some(agent),
                ..base
            }),
            _ => None,
        };
    }
    // Claude counts what goes on after a turn. Codex does not, and leaves its commands open.
    let over = Event {
        turns: true,
        clears: provider == "claude",
        leaves: provider != "claude",
        ..base
    };
    let session = Event {
        turns: true,
        clears: true,
        alone: true,
        counted: Some(Tasks::default()),
        ..base
    };
    Some(match name {
        "SessionStart" if doc["source"] == "compact" => return None,
        "SessionStart" => Event {
            signal: Some("idle"),
            ..session
        },
        "UserPromptSubmit" => Event {
            signal: Some("working"),
            ..over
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
        "Stop" => {
            let counted = counted(doc);
            Event {
                signal: Some("done"),
                counted,
                alone: counted.is_some_and(|tasks| tasks.inner == 0),
                ..over
            }
        }
        // Sub-agents and commands in the background go on after both.
        "StopFailure" => Event {
            signal: Some("failed"),
            ..over
        },
        // Esc also takes away the question that a sub-agent had on the screen.
        "Interrupt" => Event {
            signal: Some("interrupted"),
            alone: true,
            ..over
        },
        "SessionEnd" => Event {
            signal: Some("ended"),
            ..session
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
    tools(&mut record, event, at_ms);
    questions(&mut record, event, at_ms);
    if at_ms < record.at_ms {
        return record;
    }
    if let Some(tasks) = event.counted {
        record.tasks = tasks;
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

fn tools(record: &mut Record, event: Event, at_ms: u64) {
    if event.turns {
        record.turn_ms = record.turn_ms.max(at_ms);
    }
    if event.clears {
        record.cleared_ms = record.cleared_ms.max(at_ms);
        record.open.retain(|o| o.from >= at_ms);
    }
    if event.leaves {
        for open in &mut record.open {
            if open.to.is_none() && open.from < at_ms {
                open.to = Some(at_ms);
            }
        }
    }
    if let Some(id) = event.closes {
        record.open.retain(|o| o.id != id || o.from > at_ms);
    }
    if let Some(id) = event.opens {
        if at_ms >= record.cleared_ms && !record.open.iter().any(|o| o.id == id) {
            let to = (at_ms < record.turn_ms).then_some(record.turn_ms);
            push(
                &mut record.open,
                Open {
                    id,
                    from: at_ms,
                    to,
                },
            );
        }
    }
}

fn questions(record: &mut Record, event: Event, at_ms: u64) {
    // The answer to a question has no event of its own. The end of a tool answers it only when no
    // other tool of the turn is open: of two at once, the one that ends need not have asked.
    let last_tool = event.closes.is_some() && record.open.iter().all(|o| o.to.is_some());
    if (event.turns || last_tool) && record.asked.is_some_and(|(_, asked)| asked < at_ms) {
        record.asked = None;
    }
    if let Some(question) = event.asks {
        let newest = record.asked.is_none_or(|(_, asked)| asked <= at_ms);
        if newest && at_ms >= record.turn_ms {
            record.asked = Some((question, at_ms));
        }
    }
    if event.alone {
        record.alone_ms = record.alone_ms.max(at_ms);
        record.subs.retain(|(_, asked)| *asked >= at_ms);
    }
    if let Some(agent) = event.sub_answers {
        record
            .subs
            .retain(|(id, asked)| *id != agent || *asked >= at_ms);
    }
    if let Some(agent) = event.sub_asks.filter(|_| at_ms >= record.alone_ms) {
        match record.subs.iter_mut().find(|(id, _)| *id == agent) {
            Some((_, asked)) => *asked = at_ms.max(*asked),
            None => push(&mut record.subs, (agent, at_ms)),
        }
    }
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

    fn id(text: &str) -> u32 {
        short(&json!(text)).unwrap()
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
            // Codex may have left the command running. Its process tells.
            let left: Vec<_> = r.open.iter().map(|o| (o.from, o.to)).collect();
            let expected: &[_] = if provider == "codex" {
                &[(2, Some(3))]
            } else {
                &[]
            };
            assert_eq!((r.signal, left.as_slice()), ("interrupted", expected));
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
        assert_eq!((before.signal, before.tasks.inner), ("done", 1));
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
            assert_eq!((r.subs, r.asked), (vec![(id("s1"), 2)], None), "{n}");
        }
        for (name, more) in [
            ("PostToolUse", json!({"agent_id": "s1", "tool_use_id": "z"})),
            (
                "SubagentStop",
                json!({"agent_id": "s1", "background_tasks": []}),
            ),
            ("Stop", json!({"background_tasks": []})),
            (
                "Stop",
                json!({"background_tasks": [{"type": "shell"}, {"type": "monitor"}]}),
            ),
            ("Interrupt", json!({})),
            ("SessionEnd", json!({})),
        ] {
            events.push((8, name, more));
            assert_eq!(play("claude", &events).subs, [], "{name}");
            events.pop();
        }
        events.push(sub(9, "PermissionRequest"));
        events.push(sub(8, "PostToolUse"));
        assert_eq!(play("claude", &events).subs, [(id("s1"), 9)]);
    }

    #[test]
    fn one_sub_agent_does_not_answer_for_another() {
        let sub = |at, name, id| (at, name, json!({"agent_id": id, "tool_use_id": "z"}));
        let part = [
            sub(2, "PermissionRequest", "s1"),
            sub(3, "PostToolUse", "s2"),
            sub(4, "SubagentStop", "s2"),
            // The main turn ends meanwhile, and s1 is still there.
            (
                5,
                "Stop",
                json!({"background_tasks": [{"type": "subagent"}]}),
            ),
        ];
        for order in permutations(part.len()) {
            let mut events = vec![(1, "UserPromptSubmit", json!({}))];
            events.extend(order.iter().map(|n| part[*n].clone()));
            let r = play("claude", &events);
            assert_eq!(
                (r.subs, r.signal),
                (vec![(id("s1"), 2)], "done"),
                "{order:?}"
            );
        }
        // Codex counts nothing at its `Stop`. The end of the sub-agent closes the question.
        let mut events = vec![part[0].clone(), (5, "Stop", json!({}))];
        assert_eq!(play("codex", &events).subs.len(), 1);
        events.push(sub(6, "SubagentStop", "s1"));
        assert_eq!(play("codex", &events).subs, []);
    }

    fn permutations(n: usize) -> Vec<Vec<usize>> {
        if n == 0 {
            return vec![Vec::new()];
        }
        permutations(n - 1)
            .into_iter()
            .flat_map(|p| {
                (0..n).map(move |at| {
                    let mut p = p.clone();
                    p.insert(at, n - 1);
                    p
                })
            })
            .collect()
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
        // Codex can leave a command running, so its late start still counts.
        for (end, open) in [("Stop", 1), ("Interrupt", 1), ("SessionEnd", 0)] {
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
            (claude.tasks.shells, claude.tasks.watches, claude.open.len()),
            (1, 1, 0)
        );
        let codex = play("codex", &events);
        let left = Open {
            id: id("a"),
            from: 2,
            to: Some(3),
        };
        assert_eq!(codex.open, [left]);
        // The next turn does not end the command. Its own late end does, and starts no turn.
        events.push((4, "UserPromptSubmit", json!({})));
        events.push((5, "Stop", json!({})));
        // Later turns do not widen the time in which its process can have begun.
        assert_eq!(play("codex", &events).open, [left]);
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
        let good = "2/5/claude/done/0/0/0/6.7/1/1/0/a4/ab.3/c.2.0+d.1.2";
        assert_eq!(Record::parse(good).unwrap().text(), good);
        for bad in [
            "",
            "2",
            "1/5/claude/done/0/0/6.7/1/1/-/-/-",
            "1/5/claude/done/0/0/0/6.7/1/1/0/-/-/-",
            "2/5/other/done/0/0/0/6.7/1/1/0/-/-/-",
            "2/5/claude/approved/0/0/0/6.7/1/1/0/-/-/-",
            "2/x/claude/done/0/0/0/6.7/1/1/0/-/-/-",
            "2/5/claude/done/0/0/6.7/1/1/0/-/-/-",
            "2/5/claude/done/0/0/0/6/1/1/0/-/-/-",
            "2/5/claude/done/0/0/0/6.7/x/1/0/-/-/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0//-/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/z9/-/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/z/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/3/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/-/q.1.0",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/-/a.1",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/-/a.1.0.0",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/-/-/more",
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
        assert_eq!(r.open.len(), LIST_LIMIT);
        assert_eq!(r.open.last().unwrap().from, 41);
    }

    #[test]
    fn a_command_that_still_runs_is_not_pushed_out_by_ended_ones() {
        // One command runs on. In each later turn another one is left behind and ends unreported.
        let mut record = None;
        let mut step = |at, name: &str, more| {
            let next = event("codex", &doc(name, more)).unwrap();
            if let Some(r) = record.as_mut().filter(|_| next.turns) {
                Record::forget_ended(r, &[1_010]);
            }
            let r = apply(record.take(), next, at, "codex", AGENT);
            record = Some(r.clone());
            r
        };
        for turn in 1..=40 {
            let at = turn * 1_000;
            step(at, "PreToolUse", tool(&format!("t{turn}")));
            step(at + 500, "Stop", json!({}));
        }
        let r = step(60_000, "UserPromptSubmit", json!({}));
        assert_eq!(r.open.iter().map(|o| o.from).collect::<Vec<_>>(), [1_000]);
        // A tool of the open turn stays, whether its process is there or not.
        step(61_000, "PreToolUse", tool("now"));
        let mut r = step(62_000, "PostCompact", json!({}));
        r.forget_ended(&[]);
        assert_eq!(r.open.iter().map(|o| o.from).collect::<Vec<_>>(), [61_000]);
    }
}
