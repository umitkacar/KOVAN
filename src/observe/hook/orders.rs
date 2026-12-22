//! Every legal short order of events, played against the real recorder.
//!
//! The rule under test: a question stands in the record from its request until its own tool, its turn
//! or its agent has ended, and nothing else opens or closes one.
//!
//! `Truth` says what is open after each step, and `legal` which steps can follow. The recorder sees the
//! same steps, but one of them can arrive late, behind any number of steps that do not wait for it.
//! Both must agree each time everything has arrived.
//!
//! Left out: a denial, a compaction, a failed turn, a new session, a prompt inside an open turn, an event
//! that never arrives, two late events at once, a late event that a program would have waited for, more
//! than two tools of one agent, more than one sub-agent, the same call twice. The tests beside this one
//! have some of them. What is not among the steps below is not tested here.
use super::*;
use serde_json::json;

/// Steps in one order. By hand: `KOVAN_ORDER_LENGTH=8 cargo test orders`.
const LENGTH: usize = 6;

/// Tools 0 and 1 are of the main turn, 2 and 3 of a sub-agent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Prompt,
    /// The turn ends, and no sub-agent goes on.
    Stop,
    /// The turn ends beside a sub-agent.
    StopBeside,
    Esc,
    Start(usize),
    Ask(usize),
    End(usize),
    SubagentStop,
}
use Step::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Tool {
    Closed,
    Open,
    Asks,
}

#[derive(Clone, Copy)]
struct Truth {
    turn: bool,
    beside: bool,
    tools: [Tool; 4],
}

impl Truth {
    fn legal(self) -> Vec<(Step, Self)> {
        let mut all = Vec::new();
        let none = [Tool::Closed; 4];
        for i in 0..4 {
            let to = |tool| {
                let mut next = self;
                next.tools[i] = tool;
                next
            };
            match self.tools[i] {
                Tool::Closed if self.turn || (i > 1 && self.beside) => {
                    all.push((Start(i), to(Tool::Open)));
                }
                Tool::Closed => {}
                Tool::Open => all.extend([(Ask(i), to(Tool::Asks)), (End(i), to(Tool::Closed))]),
                Tool::Asks => all.push((End(i), to(Tool::Closed))),
            }
        }
        let sub_works = self.tools[2..] != none[2..];
        if sub_works {
            let mut next = self;
            next.tools[2..].copy_from_slice(&none[2..]);
            all.push((SubagentStop, next));
        }
        if !self.turn {
            all.push((Prompt, Self { turn: true, ..self }));
            return all;
        }
        let over = Self {
            turn: false,
            beside: false,
            tools: none,
        };
        all.push((Esc, over));
        if self.tools[..2] == none[..2] {
            let beside = Self {
                turn: false,
                beside: true,
                ..self
            };
            all.push((StopBeside, beside));
            if !sub_works {
                all.push((Stop, over));
            }
        }
        all
    }
}

/// A program goes on only when its hook has ended. So a step can overtake only what runs beside it.
fn beside(one: Step, other: Step) -> bool {
    // The main turn, the sub-agent, and the tool if it is about one.
    let lane = |step| match step {
        Start(i) | Ask(i) | End(i) => (i > 1, Some(i)),
        SubagentStop => (true, None),
        Prompt | Stop | StopBeside | Esc => (false, None),
    };
    let ((a, tool), (b, other)) = (lane(one), lane(other));
    a != b || matches!((tool, other), (Some(x), Some(y)) if x != y)
}

fn read(provider: &str, step: Step) -> Event {
    let tool = |name: &str, i: usize| {
        let mut doc = json!({"hook_event_name": name, "tool_name": "Bash",
                             "tool_input": {"command": format!("run {i}")}});
        if name != "PermissionRequest" {
            doc["tool_use_id"] = json!(format!("t{i}"));
        }
        if i > 1 {
            doc["agent_id"] = json!("s1");
        }
        doc
    };
    let stop = |tasks: Value| match provider {
        "claude" => json!({"hook_event_name": "Stop", "background_tasks": tasks}),
        _ => json!({"hook_event_name": "Stop"}),
    };
    let doc = match step {
        Prompt => json!({"hook_event_name": "UserPromptSubmit"}),
        Stop => stop(json!([])),
        StopBeside => stop(json!([{"type": "subagent"}])),
        Esc => json!({"hook_event_name": "Interrupt"}),
        Start(i) => tool("PreToolUse", i),
        Ask(i) => tool("PermissionRequest", i),
        End(i) => tool("PostToolUse", i),
        SubagentStop => json!({"hook_event_name": "SubagentStop", "agent_id": "s1"}),
    };
    event(provider, &doc).unwrap_or_default()
}

type Recorder = fn(Option<Record>, Event, u64, &'static str, Process) -> Record;

struct Play {
    provider: &'static str,
    recorder: Recorder,
    /// Each step with the event that the recorder makes of it.
    events: Vec<(Step, Event)>,
    compared: usize,
}

/// A step that has happened and has not arrived.
#[derive(Clone, Copy)]
struct Late {
    step: Step,
    at: usize,
    overtaken: bool,
}

impl Play {
    fn new(provider: &'static str, recorder: Recorder) -> Self {
        let tools = (0..4).flat_map(|i| [Start(i), Ask(i), End(i)]);
        let events = [Prompt, Stop, StopBeside, Esc, SubagentStop]
            .into_iter()
            .chain(tools)
            .map(|step| (step, read(provider, step)))
            .collect();
        Self {
            provider,
            recorder,
            events,
            compared: 0,
        }
    }
    fn event(&self, step: Step) -> Event {
        self.events.iter().find(|(s, _)| *s == step).unwrap().1
    }
    fn arrive(&self, record: Option<&Record>, step: Step, at: usize) -> Record {
        let at = 10 * at as u64;
        (self.recorder)(
            record.cloned(),
            self.event(step),
            at,
            self.provider,
            (600, 70),
        )
    }
    fn compare(
        &mut self,
        truth: Truth,
        record: &Record,
        order: &[(usize, Step)],
    ) -> Result<(), String> {
        self.compared += 1;
        let asks = |i: &usize| truth.tools[*i] == Tool::Asks;
        let mut expected: Vec<_> = (0..4)
            .filter(asks)
            .map(|i| self.event(Ask(i)))
            .map(|e| (e.owner, e.tool))
            .collect();
        let mut found: Vec<_> = record.questions.iter().map(|q| (q.owner, q.tool)).collect();
        expected.sort_unstable();
        found.sort_unstable();
        let works = matches!(record.signal, "working" | "executing");
        if expected == found && works == truth.turn {
            return Ok(());
        }
        Err(format!(
            "{} open questions, the record has {}; turn {}, the record says {}; as it arrived: {order:?}",
            expected.len(),
            found.len(),
            truth.turn,
            record.signal,
        ))
    }
    /// `order` has the steps as they arrived, each with its place in time.
    fn play(
        &mut self,
        truth: Truth,
        record: Option<&Record>,
        late: Option<Late>,
        order: &mut Vec<(usize, Step)>,
        now: usize,
        length: usize,
    ) -> Result<(), String> {
        if let Some(Late {
            step,
            at,
            overtaken: true,
        }) = late
        {
            let next = self.arrive(record, step, at);
            order.push((at, step));
            self.compare(truth, &next, order)?;
            self.play(truth, Some(&next), None, order, now, length)?;
            order.pop();
        }
        if now == length {
            return Ok(());
        }
        let at = now + 1;
        for (step, after) in truth.legal() {
            if late.is_some_and(|l| !beside(step, l.step)) {
                continue;
            }
            let next = self.arrive(record, step, at);
            order.push((at, step));
            if late.is_none() {
                self.compare(after, &next, order)?;
            }
            let passed = late.map(|l| Late {
                overtaken: true,
                ..l
            });
            self.play(after, Some(&next), passed, order, at, length)?;
            order.pop();
            if late.is_none() {
                let late = Late {
                    step,
                    at,
                    overtaken: false,
                };
                self.play(after, record, Some(late), order, at, length)?;
            }
        }
        Ok(())
    }
    fn all(&mut self, length: usize) -> Result<(), String> {
        let start = Truth {
            turn: false,
            beside: false,
            tools: [Tool::Closed; 4],
        };
        self.play(start, None, None, &mut Vec::new(), 0, length)
    }
}

#[test]
fn no_order_of_events_loses_a_question_or_keeps_an_answered_one() {
    let length = std::env::var("KOVAN_ORDER_LENGTH").map_or(LENGTH, |n| n.parse().unwrap());
    for provider in ["claude", "codex"] {
        let mut play = Play::new(provider, apply);
        if let Err(why) = play.all(length) {
            panic!("{provider}: {why}");
        }
        println!(
            "{provider}: {} comparisons, up to {length} steps",
            play.compared
        );
        assert!(play.compared > 10_000);
    }
}

/// A recorder in which the end of any tool answers for its agent, as it was once.
fn any_tool_answers(
    before: Option<Record>,
    event: Event,
    at_ms: u64,
    provider: &'static str,
    process: Process,
) -> Record {
    let mut record = apply(before, event, at_ms, provider, process);
    if event.answers {
        record
            .questions
            .retain(|q| q.owner != event.owner || q.at >= at_ms);
    }
    record
}

#[test]
fn the_orders_find_a_recorder_that_lets_any_tool_answer() {
    let mut play = Play::new("claude", any_tool_answers);
    let first = (1..=LENGTH).find_map(|length| play.all(length).err().map(|why| (length, why)));
    let (length, why) = first.expect("the broken rule was not found");
    println!("{length} steps: {why}");
    assert_eq!(length, 5, "{why}");
}
