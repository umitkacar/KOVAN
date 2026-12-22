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

/// Somebody waits for a person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Asked {
    /// A short hash of the sub-agent. None for the main turn.
    owner: Option<u32>,
    pub kind: Question,
    /// For which tool, as `tool()` tells it. None closes with no tool.
    tool: Option<u16>,
    pub at: u64,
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
    pub(crate) fn since(&self) -> u64 {
        self.from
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
    /// Questions that nothing has closed yet. The turn and each sub-agent go on beside those of the
    /// others and close nothing of them.
    pub questions: Vec<Asked>,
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
            questions: Vec::new(),
            open: Vec::new(),
        }
    }

    /// Only `0-9 a-z / . + -`: the text goes into a tmux format and a tmux command.
    pub(crate) fn text(&self) -> String {
        let questions = list(self.questions.iter().map(|q| {
            let kind = match q.kind {
                Question::Approval => "a",
                Question::Input => "i",
            };
            let owner = q.owner.map_or("m".into(), |id| format!("{id:x}"));
            let tool = q.tool.map_or("n".into(), |id| format!("{id:x}"));
            format!("{kind}.{owner}.{tool}.{}", q.at)
        }));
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
            "{VERSION}/{}/{}/{}/{shells}/{inner}/{watches}/{}.{}/{}/{}/{}/{questions}/{open}",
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
        let &[VERSION, at, kind, signal, shells, inner, watches, process, turn, cleared, alone, questions, open] =
            fields.as_slice()
        else {
            return None;
        };
        let (pid, started) = process.split_once('.')?;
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
            questions: parse_list(questions, |entry| {
                let parts: Vec<&str> = entry.split('.').collect();
                let &[kind, owner, tool, at] = parts.as_slice() else {
                    return None;
                };
                Some(Asked {
                    owner: match owner {
                        "m" => None,
                        id => Some(hash(id)?),
                    },
                    kind: match kind {
                        "a" => Question::Approval,
                        "i" => Question::Input,
                        _ => return None,
                    },
                    tool: match tool {
                        "n" => None,
                        id => Some(u16::from_str_radix(id, 16).ok()?),
                    },
                    at: at.parse().ok()?,
                })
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
            .chain(self.questions.iter().map(|q| q.at))
            .chain(self.open.iter().map(|o| o.from.max(o.to.unwrap_or(0))))
            .fold(0, u64::max)
    }

    fn turn_is_over(&self) -> bool {
        matches!(
            self.signal,
            "idle" | "done" | "failed" | "interrupted" | "ended"
        )
    }

    /// The tools of the turn that is open. A sub-agent does not report its own here.
    pub(crate) fn tools(&self) -> impl Iterator<Item = &Open> {
        self.open.iter().filter(|o| o.to.is_none())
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
    /// Which sub-agent this is about. None: the main turn.
    owner: Option<u32>,
    asks: Option<Question>,
    /// A tool ended, or was refused without a person: its question is answered.
    answers: bool,
    /// The tool that asks or ended.
    tool: Option<u16>,
    /// The sub-agent ended.
    gone: bool,
    /// The turn began or ended: no earlier question of the main turn is open.
    pub(crate) turns: bool,
    opens: Option<u32>,
    closes: Option<u32>,
    /// No earlier tool is running.
    clears: bool,
    /// The turn ended, and a command of it can go on.
    leaves: bool,
    /// No earlier question of a sub-agent is open.
    alone: bool,
}

impl Event {
    /// How a question ends that this event closes: a letter for `observe::history`.
    pub(crate) fn ends(&self) -> Option<char> {
        if self.answers {
            Some('t')
        } else if self.gone {
            Some('g')
        } else if !self.turns {
            None
        } else {
            match self.signal {
                Some("working") => Some('p'),
                Some("interrupted") => Some('x'),
                Some("done" | "failed") => Some('o'),
                _ => Some('v'),
            }
        }
    }
}

/// FNV-1a. It only tells calls of one pane apart, so 32 bits are enough.
fn short(id: &Value) -> Option<u32> {
    let id = id.as_str().filter(|id| !id.is_empty())?;
    Some(id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    }))
}

/// Tools that are a question themselves. Only one of a kind is open at a time, and its input is not the
/// same at its end: the answer is in it.
const ASKING: [&str; 3] = ["AskUserQuestion", "ExitPlanMode", "request_user_input"];

/// Which tool an event is about. A request for a permission has no number of the call. It has the name
/// and the input of the tool, as the start and the end have them, and for a command Codex adds members
/// of its own, and it may add a description to any. So few bits tell apart what is open at one time, and say nothing about the input.
fn tool(doc: &Value) -> Option<u16> {
    let name = doc["tool_name"].as_str()?;
    let input = &doc["tool_input"];
    let input = match input["command"].as_str() {
        _ if ASKING.contains(&name) => String::new(),
        Some(command) => command.to_owned(),
        None if input.is_null() => return None,
        None => {
            let mut input = input.clone();
            if let Some(members) = input.as_object_mut() {
                members.remove("description");
            }
            input.to_string()
        }
    };
    let hash = short(&Value::String(format!("{name}\n{input}")))?;
    Some((hash >> 16) as u16 ^ hash as u16)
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
    let permission_kind = || match doc["tool_name"].as_str() {
        Some("AskUserQuestion" | "request_user_input") => Question::Input,
        _ => Question::Approval,
    };
    let base = Event {
        tool: tool(doc),
        ..Event::default()
    };
    // A sub-agent works beside the main turn. Only its question reaches the operator.
    if let Some(agent) = short(&doc["agent_id"]) {
        let base = Event {
            owner: Some(agent),
            ..base
        };
        return match name {
            "PermissionRequest" => Some(Event {
                asks: Some(permission_kind()),
                ..base
            }),
            "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => Some(Event {
                answers: true,
                ..base
            }),
            // It also comes for agents that never asked. Then it finds no question.
            "SubagentStop" => Some(Event { gone: true, ..base }),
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
            asks: doc["tool_name"]
                .as_str()
                .is_some_and(|name| ASKING.contains(&name))
                .then_some(Question::Input),
            ..base
        },
        "PermissionRequest" => Event {
            asks: Some(permission_kind()),
            ..base
        },
        "PostToolUse" | "PostToolUseFailure" => Event {
            signal: Some("working"),
            closes: short(&doc["tool_use_id"]),
            answers: true,
            ..base
        },
        "PermissionDenied" => Event {
            signal: Some("working"),
            answers: true,
            ..base
        },
        "PreCompact" => Event {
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
    if event.alone {
        record.alone_ms = record.alone_ms.max(at_ms);
    }
    record.questions.retain(|q| {
        let answered = match q.owner {
            None => event.turns,
            Some(_) => event.alone,
        } || q.owner == event.owner
            && (event.gone || event.answers && q.tool.is_some() && q.tool == event.tool);
        !answered || q.at >= at_ms
    });
    let Some(kind) = event.asks else { return };
    let since = match event.owner {
        None => record.turn_ms,
        Some(_) => record.alone_ms,
    };
    if at_ms < since {
        return;
    }
    let new = Asked {
        owner: event.owner,
        kind,
        tool: event.tool,
        at: at_ms,
    };
    let known = record
        .questions
        .iter_mut()
        .find(|q| q.tool.is_some() && (q.owner, q.tool) == (new.owner, new.tool));
    match known {
        Some(q) if q.at > at_ms => {}
        Some(q) => *q = new,
        None => push(&mut record.questions, new),
    }
}

#[cfg(test)]
mod orders;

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
        json!({"tool_name": "Bash", "tool_use_id": id, "tool_input": {"command": id}})
    }
    /// The same call as the provider describes it when it asks: without its number.
    fn asks(id: &str) -> Value {
        json!({"tool_name": "Bash", "tool_input": {"command": id, "description": "PRIVATE"}})
    }
    fn sub_agent(agent: &str, more: Value) -> Value {
        let mut more = more;
        more["agent_id"] = json!(agent);
        more
    }
    /// Who has an open question, of which kind and since when.
    fn open(r: &Record) -> Vec<(Option<u32>, Question, u64)> {
        r.questions
            .iter()
            .map(|q| (q.owner, q.kind, q.at))
            .collect()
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
            (3, "PermissionRequest", asks("a")),
        ];
        let expected = [(None, Question::Approval, 3)];
        assert_eq!(open(&play("claude", &asked)), expected);
        for (name, more) in [
            ("PostToolUse", tool("a")),
            ("PostToolUseFailure", tool("a")),
            ("PermissionDenied", tool("a")),
            ("Interrupt", json!({"reason": "permission_denied"})),
            ("Stop", json!({})),
            ("UserPromptSubmit", json!({})),
            ("SessionEnd", json!({})),
        ] {
            let mut events = asked.to_vec();
            events.push((4, name, more));
            assert_eq!(play("claude", &events).questions, [], "{name}");
        }
        for (name, more) in [
            ("PreToolUse", tool("a")),
            ("PostToolUse", tool("b")),
            (
                "PostToolUse",
                json!({"tool_name": "Read", "tool_input": {"command": "a"}}),
            ),
            ("PostToolUse", sub_agent("s1", tool("a"))),
            ("SubagentStop", sub_agent("s1", json!({}))),
            ("PreCompact", json!({})),
        ] {
            let mut events = asked.to_vec();
            events.push((4, name, more));
            assert_eq!(open(&play("claude", &events)), expected, "{name}");
        }
    }

    #[test]
    fn permission_request_preserves_the_kind_of_question() {
        for (provider, name, expected) in [
            ("claude", "AskUserQuestion", Question::Input),
            ("codex", "request_user_input", Question::Input),
            ("claude", "ExitPlanMode", Question::Approval),
        ] {
            let request = json!({"tool_name": name, "tool_input": {"questions": [1]}});
            let mut start = request.clone();
            start["tool_use_id"] = json!("q");
            let events = [
                (7700, "PreToolUse", start),
                (8100, "PermissionRequest", request.clone()),
            ];
            assert_eq!(
                open(&play(provider, &events)),
                [(None, expected, 8100)],
                "{name}"
            );
            let child = sub_agent("child", request);
            assert_eq!(
                open(&play(provider, &[(8100, "PermissionRequest", child)])),
                [(Some(id("child")), expected, 8100)],
                "{name}"
            );
        }
    }

    #[test]
    fn a_question_that_is_a_tool_itself_closes_with_its_answer() {
        for name in ASKING {
            let ask =
                json!({"tool_name": name, "tool_use_id": "q", "tool_input": {"questions": [1]}});
            let answered = json!({"tool_name": name, "tool_use_id": "q",
                                  "tool_input": {"questions": [1], "answers": {"1": "PRIVATE"}}});
            let mut events = vec![
                (1, "UserPromptSubmit", json!({})),
                (2, "PreToolUse", ask.clone()),
            ];
            assert_eq!(open(&play("claude", &events)), [(None, Question::Input, 2)]);
            // Some of them ask for a permission as well. That is the same question.
            events.push((3, "PermissionRequest", ask));
            assert_eq!(play("claude", &events).questions.len(), 1);
            events.push((4, "PostToolUse", answered));
            assert_eq!(play("claude", &events).questions, [], "{name}");
        }
    }

    #[test]
    fn the_end_of_another_tool_answers_no_question() {
        // Of the main turn, and of a sub-agent. Also when the start of the asking tool was lost, and
        // when more tools are open than the record keeps.
        for agent in [None, Some("s1")] {
            let of = |more| match agent {
                None => more,
                Some(id) => sub_agent(id, more),
            };
            let many: Vec<String> = (0..40).map(|n| format!("t{n}")).collect();
            // The description that Codex adds is not part of the call.
            let call = |more: Value| json!({"tool_name": "mcp__x__y", "tool_input": more});
            let events = [
                (1, "UserPromptSubmit", json!({})),
                (
                    2,
                    "PermissionRequest",
                    of(call(json!({"p": "PRIVATE", "description": "PRIVATE"}))),
                ),
                (3, "PostToolUse", of(call(json!({"p": "PRIVATE"})))),
            ];
            assert_eq!(play("codex", &events[..2]).questions.len(), 1);
            assert_eq!(play("codex", &events).questions, []);
            for (started, ended) in [
                (vec!["a", "b"], vec!["a"]),
                (vec!["a"], vec!["a"]),
                (
                    many.iter().map(|s| &**s).collect(),
                    many.iter().map(|s| &**s).collect(),
                ),
            ] {
                let mut events = vec![(1, "UserPromptSubmit", json!({}))];
                events.extend(started.iter().map(|id| (2, "PreToolUse", of(tool(id)))));
                events.push((3, "PermissionRequest", of(asks("b"))));
                events.extend(ended.iter().map(|id| (4, "PostToolUse", of(tool(id)))));
                let expected = [(agent.map(id), Question::Approval, 3)];
                assert_eq!(open(&play("claude", &events)), expected);
                events.push((5, "PostToolUse", of(tool("b"))));
                assert_eq!(play("claude", &events).questions, []);
            }
        }
    }

    #[test]
    fn two_questions_at_once_need_two_answers() {
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (2, "PermissionRequest", asks("a")),
            (3, "PermissionRequest", asks("b")),
            (4, "PostToolUse", tool("b")),
        ];
        assert_eq!(
            open(&play("claude", &events)),
            [(None, Question::Approval, 2)]
        );
        events.push((5, "PostToolUse", tool("a")));
        assert_eq!(play("claude", &events).questions, []);
        // Without the tool nobody can tell which end belongs to it. The turn closes it.
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (2, "PermissionRequest", json!({})),
        ];
        events.push((3, "PostToolUse", json!({})));
        assert_eq!(play("claude", &events).questions.len(), 1);
        events.push((4, "Stop", json!({})));
        assert_eq!(play("claude", &events).questions, []);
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
        let sub = |at, name| (at, name, sub_agent("s1", tool("z")));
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
            assert_eq!(open(&r), [(Some(id("s1")), Question::Approval, 2)], "{n}");
        }
        for (name, more) in [
            ("PostToolUse", sub_agent("s1", tool("z"))),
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
            assert_eq!(play("claude", &events).questions, [], "{name}");
            events.pop();
        }
        events.push(sub(9, "PermissionRequest"));
        events.push(sub(8, "PostToolUse"));
        assert_eq!(
            open(&play("claude", &events)),
            [(Some(id("s1")), Question::Approval, 9)]
        );
    }

    #[test]
    fn one_sub_agent_does_not_answer_for_another() {
        let sub = |at, name, id| (at, name, sub_agent(id, tool("z")));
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
                (open(&r), r.signal),
                (vec![(Some(id("s1")), Question::Approval, 2)], "done"),
                "{order:?}"
            );
        }
        // Its question arrives when no sub-agent is left any more: at the end, or after an Esc.
        for (name, more) in [
            ("Stop", json!({"background_tasks": []})),
            ("Interrupt", json!({})),
            ("SessionEnd", json!({})),
        ] {
            let mut events = vec![(1, "UserPromptSubmit", json!({})), (5, name, more)];
            events.push(part[0].clone());
            assert_eq!(play("claude", &events).questions, [], "{name}");
        }
        // Codex counts nothing at its `Stop`. The end of the sub-agent closes the question.
        let mut events = vec![part[0].clone(), (5, "Stop", json!({}))];
        assert_eq!(play("codex", &events).questions.len(), 1);
        events.push(sub(6, "SubagentStop", "s1"));
        assert_eq!(play("codex", &events).questions, []);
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
                assert_eq!((open(&r), r.open.len(), r.signal), (vec![], 0, "working"));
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
    fn a_question_that_arrives_late_stands_beside_the_newer_one() {
        let mut events = vec![
            (1, "UserPromptSubmit", json!({})),
            (5, "PermissionRequest", asks("b")),
            (3, "PermissionRequest", asks("a")),
            // The same one twice keeps its newest time.
            (4, "PermissionRequest", asks("b")),
        ];
        let both = [(None, Question::Approval, 5), (None, Question::Approval, 3)];
        assert_eq!(open(&play("claude", &events)), both);
        // The end of an earlier call with the same input does not answer the present one.
        events.push((4, "PostToolUse", tool("b")));
        assert_eq!(open(&play("claude", &events)), both);
        events.push((6, "Stop", json!({})));
        assert_eq!(play("claude", &events).questions, []);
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
        assert_eq!(open(&r), [(None, Question::Approval, 7)]);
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
                (open(&r), r.open.len()),
                (vec![(None, Question::Approval, 4)], 2),
                "{order:?}"
            );
            events.insert(1 + order[0], end.clone());
            let r = play("claude", &events);
            assert_eq!(
                (open(&r), r.open.len(), r.signal),
                (vec![], 0, "done"),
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
            (r.signal, r.at_ms, open(&r), r.open.len()),
            ("done", 9, vec![], 0)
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
        assert_eq!(open(&r), [(None, Question::Approval, 6)]);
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
            assert_eq!((open(&r), r.signal, r.at_ms), (vec![], "working", 3));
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
        let good = "2/5/claude/done/0/0/0/6.7/1/1/0/a.m.ff.4+i.ab.n.3/c.2.0+d.1.2";
        assert_eq!(Record::parse(good).unwrap().text(), good);
        let empty = "2/5/claude/done/0/0/0/6.7/1/1/0/-/-";
        assert_eq!(Record::parse(empty).unwrap().text(), empty);
        for bad in [
            "",
            "2",
            "1/5/claude/done/0/0/0/6.7/1/1/0/-/-",
            "2/5/other/done/0/0/0/6.7/1/1/0/-/-",
            "2/5/claude/approved/0/0/0/6.7/1/1/0/-/-",
            "2/x/claude/done/0/0/0/6.7/1/1/0/-/-",
            "2/5/claude/done/0/0/6.7/1/1/0/-/-",
            "2/5/claude/done/0/0/0/6/1/1/0/-/-",
            "2/5/claude/done/0/0/0/6.7/x/1/0/-/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0//-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/a4/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/z.m.n.4/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/a.z.n.4/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/a.m.12345.4/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/a.m.n.4.5/-",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/q.1.0",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/a.1",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/a.1.0.0",
            "2/5/claude/done/0/0/0/6.7/1/1/0/-/-/more",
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
