//! The changes of state of one agent, as its own hooks told them, and the segments between them.
//!
//! The log holds letters and times. It belongs to one agent process, like the record beside it, and
//! says nothing about an earlier one. What nobody reported is a segment of its own, `unknown`, and
//! not a guess. The words are those of `observe --timeline`.
use super::hook::{Process, Question, Record};
use serde::Serialize;

const VERSION: &str = "1";
/// Changes that are kept. The oldest is dropped beyond this.
const LIMIT: usize = 256;
/// Two clocks are read one after the other. Less than this between them is no sleep.
const SLEEP_MS: u64 = 1_000;

/// What the hooks say at one moment. A tool that starts or ends inside a turn is no change here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Working,
    Idle,
    Done,
    Failed,
    Interrupted,
    Ended,
    Approval,
    Input,
    Background,
    /// Codex left a command open. It does not report the end.
    Left,
    Delegated,
    Monitoring,
    /// The computer slept somewhere between this time and the next one.
    Slept,
}

const STEPS: [(Step, char, &str); 13] = [
    (Step::Working, 'w', "working"),
    (Step::Idle, 'i', "idle"),
    (Step::Done, 'd', "done"),
    (Step::Failed, 'f', "failed"),
    (Step::Interrupted, 'x', "interrupted"),
    (Step::Ended, 'e', "ended"),
    (Step::Approval, 'a', "approval"),
    (Step::Input, 'q', "waiting"),
    (Step::Background, 'b', "background"),
    (Step::Left, 'l', "background"),
    (Step::Delegated, 'g', "delegated"),
    (Step::Monitoring, 'm', "monitoring"),
    (Step::Slept, 's', "missing"),
];

/// How a question to a person ended.
const ENDS: [(char, &str); 6] = [
    ('t', "tool_ended"),
    ('x', "interrupted"),
    ('p', "new_prompt"),
    ('o', "turn_over"),
    ('g', "agent_gone"),
    ('v', "session_over"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Change {
    step: Step,
    at_ms: u64,
    /// Only after a question: how that one ended, a letter of `ENDS`.
    ended: Option<char>,
}

impl Step {
    fn asks(self) -> bool {
        matches!(self, Self::Approval | Self::Input)
    }

    fn row(self) -> &'static (Step, char, &'static str) {
        STEPS
            .iter()
            .find(|(step, ..)| *step == self)
            .expect("each step has a row")
    }

    /// None while no event has said anything yet.
    fn of(record: &Record) -> Option<Self> {
        let asks = |kind| record.questions.iter().any(|q| q.kind == kind);
        if asks(Question::Approval) {
            return Some(Self::Approval);
        }
        if asks(Question::Input) {
            return Some(Self::Input);
        }
        Some(match record.signal {
            "working" | "executing" => Self::Working,
            "idle" => Self::Idle,
            "failed" => Self::Failed,
            "interrupted" => Self::Interrupted,
            "ended" => Self::Ended,
            "done" if record.tasks.inner > 0 => Self::Delegated,
            "done" if record.tasks.shells > 0 => Self::Background,
            "done" if record.left_commands() => Self::Left,
            "done" if record.tasks.watches > 0 => Self::Monitoring,
            "done" => Self::Done,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Log {
    process: Process,
    /// Older changes were dropped.
    forgotten: bool,
    /// The newest event. All times are milliseconds since the computer was started.
    last_ms: u64,
    /// How long the computer had slept since its start, at that event.
    slept_ms: u64,
    steps: Vec<Change>,
}

impl Log {
    /// The log after an event that began at `at_ms` and left `record`.
    /// `ended` is `Event::ends`.
    pub(crate) fn after(
        before: Option<Self>,
        record: &Record,
        ended: Option<char>,
        at_ms: u64,
        slept_ms: u64,
    ) -> Self {
        let mut log = before
            .filter(|log| log.process == record.process)
            .unwrap_or(Self {
                process: record.process,
                forgotten: false,
                last_ms: at_ms,
                slept_ms,
                steps: Vec::new(),
            });
        // Hooks overtake each other by milliseconds. The order of the changes is the one in which
        // they were recorded.
        let at_ms = at_ms.max(log.last_ms);
        let slept = slept_ms > log.slept_ms.saturating_add(SLEEP_MS);
        if let Some(step) = Step::of(record) {
            if slept && !log.steps.is_empty() {
                log.push(Step::Slept, None, log.last_ms);
            }
            log.push(step, ended, at_ms);
        }
        log.last_ms = at_ms;
        log.slept_ms = log.slept_ms.max(slept_ms);
        log
    }

    /// Whether events of this process can have left it. The one rule for the reader and the writer:
    /// what the reader refuses, the next event must replace, or it would hide all later ones.
    /// No event is from before the process began, or from a time or a sleep that still lies ahead.
    pub(crate) fn is_of(&self, life: Life, boot_ms: u64, slept_ms: u64) -> bool {
        self.process == life.process
            && self
                .steps
                .first()
                .is_none_or(|c| c.at_ms >= life.began_ms.saturating_sub(life.late_ms))
            && self.last_ms <= boot_ms
            && self.slept_ms <= slept_ms.saturating_add(SLEEP_MS)
    }

    fn push(&mut self, step: Step, mut ended: Option<char>, at_ms: u64) {
        // Two changes in one millisecond: the later one stands. A sleep keeps the moment before it.
        if step != Step::Slept {
            while let Some(old) = self
                .steps
                .pop_if(|old| old.at_ms == at_ms && old.step != Step::Slept)
            {
                ended = old.ended.or(ended);
            }
        }
        let before = self.steps.last().map(|old| old.step);
        if before == Some(step) {
            return;
        }
        let ended = ended.filter(|_| before.is_some_and(Step::asks));
        if self.steps.len() == LIMIT {
            self.steps.remove(0);
            self.forgotten = true;
        }
        self.steps.push(Change { step, at_ms, ended });
    }

    /// Only `0-9 a-z / . + -`, as in the record.
    pub(crate) fn text(&self) -> String {
        let steps: Vec<String> = self
            .steps
            .iter()
            .map(|c| {
                let ended = c.ended.map_or(String::new(), String::from);
                format!("{}{}{ended}", c.step.row().1, c.at_ms)
            })
            .collect();
        format!(
            "{VERSION}/{}.{}/{}/{}/{}/{}",
            self.process.0,
            self.process.1,
            u8::from(self.forgotten),
            self.last_ms,
            self.slept_ms,
            if steps.is_empty() {
                "-".into()
            } else {
                steps.join("+")
            }
        )
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.split('/').collect();
        let &[VERSION, process, forgotten, last, slept, steps] = fields.as_slice() else {
            return None;
        };
        let (pid, started) = process.split_once('.')?;
        let steps = if steps == "-" {
            Vec::new()
        } else {
            steps
                .split('+')
                .map(|entry| {
                    let mut rest = entry.chars();
                    let letter = rest.next()?;
                    let (step, ..) = STEPS.iter().find(|(_, l, _)| *l == letter)?;
                    let ended = rest.clone().next_back().filter(char::is_ascii_alphabetic);
                    if let Some(letter) = ended {
                        rest.next_back();
                        ENDS.iter().find(|(l, _)| *l == letter)?;
                    }
                    Some(Change {
                        step: *step,
                        at_ms: rest.as_str().parse().ok()?,
                        ended,
                    })
                })
                .collect::<Option<Vec<_>>>()?
        };
        let log = Self {
            process: (pid.parse().ok()?, started.parse().ok()?),
            forgotten: match forgotten {
                "0" => false,
                "1" => true,
                _ => return None,
            },
            last_ms: last.parse().ok()?,
            slept_ms: slept.parse().ok()?,
            steps,
        };
        let ordered = log.steps.windows(2).all(|w| w[0].at_ms <= w[1].at_ms)
            && log.steps.last().is_none_or(|c| c.at_ms <= log.last_ms);
        // Only a question ends in one of these ways. The question before the first change can be one
        // that the limit has dropped.
        let fits = log.steps.iter().enumerate().all(|(n, change)| {
            change.ended.is_none()
                || match n.checked_sub(1) {
                    Some(before) => log.steps[before].step.asks(),
                    None => log.forgotten,
                }
        });
        (ordered && fits && log.steps.len() <= LIMIT).then_some(log)
    }
}

/// `first_ms` and `last_ms` are Unix milliseconds, and the next segment begins where one ends.
#[derive(Debug, Eq, PartialEq, Serialize)]
pub(crate) struct Segment {
    pub first_ms: u64,
    pub last_ms: u64,
    pub signal: &'static str,
    pub primary: &'static str,
    pub source: &'static str,
    pub confidence: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<&'static str>,
    /// Of a question that is over: how it ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_by: Option<&'static str>,
    /// It goes on. `last_ms` is the time of the reading.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

/// The moment of a reading, on both clocks, and the sleep of the computer until then.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    pub wall_ms: u64,
    pub boot_ms: u64,
    pub slept_ms: u64,
}

/// One agent process.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Life {
    pub process: Process,
    /// When it was started, in milliseconds since the computer was.
    pub began_ms: u64,
    /// How much too late that may be: nothing where the clock of the events said it.
    pub late_ms: u64,
}

/// The whole life of the agent process, without a hole.
pub(crate) fn segments(log: Option<&Log>, life: Life, now: Now) -> Vec<Segment> {
    let started_ms = life.began_ms;
    let log = log.filter(|log| !log.steps.is_empty() && log.is_of(life, now.boot_ms, now.slept_ms));
    let wall = |at: u64| now.wall_ms.saturating_sub(now.boot_ms.saturating_sub(at));
    let missing = |first, last, cause| Segment {
        first_ms: wall(first),
        last_ms: wall(last),
        signal: "missing",
        primary: "unknown",
        source: "none",
        confidence: "none",
        cause: Some(cause),
        ended_by: None,
        open: false,
    };
    let mut all = Vec::new();
    match log {
        None => all.push(missing(started_ms, now.boot_ms, "not_recorded")),
        Some(log) => {
            let first = log.steps[0].at_ms;
            if first > started_ms {
                let cause = if log.forgotten {
                    "forgotten"
                } else {
                    "not_recorded"
                };
                all.push(missing(started_ms, first, cause));
            }
            let slept = now.slept_ms > log.slept_ms.saturating_add(SLEEP_MS);
            let end = if slept { log.last_ms } else { now.boot_ms };
            for (
                n,
                Change {
                    step, at_ms: from, ..
                },
            ) in log.steps.iter().enumerate()
            {
                let next = log.steps.get(n + 1);
                let to = next.map_or(end, |c| c.at_ms);
                if *step == Step::Slept {
                    all.push(missing(*from, to, "machine_slept"));
                    continue;
                }
                let signal = step.row().2;
                all.push(Segment {
                    first_ms: wall(*from),
                    last_ms: wall(to),
                    signal,
                    primary: if *step == Step::Ended { "down" } else { signal },
                    source: "hook",
                    confidence: if *step == Step::Left {
                        "inferred"
                    } else {
                        "direct"
                    },
                    cause: None,
                    ended_by: next.and_then(|c| c.ended).and_then(|letter| {
                        let (_, word) = ENDS.iter().find(|(l, _)| *l == letter)?;
                        Some(*word)
                    }),
                    open: false,
                });
            }
            if slept {
                all.push(missing(log.last_ms, now.boot_ms, "machine_slept"));
            }
        }
    }
    if let Some(last) = all.last_mut() {
        last.open = true;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::hook::{apply, event, provider};
    use super::*;
    use serde_json::{json, Value};

    const AGENT: Process = (600, 70);
    /// The agent process began at 700 ms.
    const STARTED: u64 = 700;
    const LIFE: Life = Life {
        process: AGENT,
        began_ms: STARTED,
        late_ms: 0,
    };

    /// Events with their times and the sleep until then, through both text forms after each step.
    fn play(kind: &str, events: &[(u64, u64, &str, Value)]) -> Log {
        let kind = provider(kind).unwrap();
        let (mut record, mut log) = (None, None);
        for (at, slept, name, more) in events {
            let mut doc = more.clone();
            doc["hook_event_name"] = json!(name);
            let event = event(kind, &doc).unwrap();
            let next = apply(record, event, *at, kind, AGENT);
            let after = Log::after(log, &next, event.ends(), *at, *slept);
            assert_eq!(Log::parse(&after.text()), Some(after.clone()));
            (record, log) = (Some(next), Some(after));
        }
        log.unwrap()
    }
    fn at(boot_ms: u64, slept_ms: u64) -> Now {
        Now {
            wall_ms: 1_000_000 + boot_ms,
            boot_ms,
            slept_ms,
        }
    }
    /// `PRIMARY[:CAUSE] FROM-TO[+]` on the clock of the events.
    fn shown(log: Option<&Log>, now: Now) -> Vec<String> {
        let all = segments(log, LIFE, now);
        assert!(
            all.windows(2).all(|w| w[0].last_ms == w[1].first_ms),
            "a hole"
        );
        assert_eq!(all[0].first_ms, 1_000_000 + STARTED);
        assert_eq!(all.last().unwrap().last_ms, now.wall_ms);
        assert_eq!(all.iter().filter(|s| s.open).count(), 1);
        // Only a question has an end of its own.
        assert!(all
            .iter()
            .all(|s| s.ended_by.is_none() || matches!(s.primary, "approval" | "waiting")));
        all.iter()
            .map(|s| {
                format!(
                    "{}{} {}-{}{}",
                    s.primary,
                    s.cause.map_or(String::new(), |c| format!(":{c}")),
                    s.first_ms - 1_000_000,
                    s.last_ms - 1_000_000,
                    if s.open { "+" } else { "" }
                )
            })
            .collect()
    }
    fn tool(id: &str) -> Value {
        json!({"tool_name": "Bash", "tool_use_id": id, "tool_input": {"command": id}})
    }

    #[test]
    fn an_hour_of_one_agent() {
        let shell = json!({"background_tasks": [{"type": "shell"}]});
        let log = play(
            "claude",
            &[
                (1_000, 0, "SessionStart", json!({"source": "startup"})),
                (2_000, 0, "UserPromptSubmit", json!({})),
                (3_000, 0, "PreToolUse", tool("a")),
                (3_500, 0, "PermissionRequest", tool("a")),
                (9_000, 0, "PostToolUse", tool("a")),
                (9_100, 0, "PreToolUse", tool("b")),
                (9_900, 0, "PostToolUse", tool("b")),
                (10_000, 0, "Stop", shell),
                (20_000, 0, "UserPromptSubmit", json!({})),
                (21_000, 0, "Stop", json!({"background_tasks": []})),
            ],
        );
        assert_eq!(
            shown(Some(&log), at(30_000, 0)),
            [
                "unknown:not_recorded 700-1000",
                "idle 1000-2000",
                // A tool inside the turn is no change of its own.
                "working 2000-3500",
                "approval 3500-9000",
                "working 9000-10000",
                "background 10000-20000",
                "working 20000-21000",
                "done 21000-30000+",
            ]
        );
    }

    #[test]
    fn each_word_has_its_event() {
        let ask = json!({"tool_name": "AskUserQuestion", "tool_use_id": "q", "tool_input": {}});
        let tasks = |kind: &str| json!({"background_tasks": [{"type": kind}]});
        for (kind, name, more, primary, confidence) in [
            ("claude", "PreToolUse", ask, "waiting", "direct"),
            ("claude", "Stop", tasks("subagent"), "delegated", "direct"),
            ("claude", "Stop", tasks("monitor"), "monitoring", "direct"),
            ("claude", "StopFailure", json!({}), "failed", "direct"),
            ("claude", "Interrupt", json!({}), "interrupted", "direct"),
            ("claude", "SessionEnd", json!({}), "down", "direct"),
            // Codex says that a command is still open, and never when it ends.
            ("codex", "Stop", json!({}), "background", "inferred"),
        ] {
            let log = play(
                kind,
                &[
                    (1_000, 0, "UserPromptSubmit", json!({})),
                    (2_000, 0, "PreToolUse", tool("a")),
                    (3_000, 0, name, more),
                ],
            );
            let all = segments(Some(&log), LIFE, at(4_000, 0));
            let last = all.last().unwrap();
            assert_eq!((last.primary, last.confidence), (primary, confidence));
            assert_eq!((last.source, last.open), ("hook", true), "{name}");
        }
    }

    #[test]
    fn a_question_says_how_it_ended() {
        let sub = |mut more: Value| {
            more["agent_id"] = json!("s1");
            more
        };
        let helper = json!({"background_tasks": [{"type": "subagent"}]});
        let ends = |events: &[(u64, u64, &str, Value)]| -> Vec<Option<&str>> {
            segments(
                Some(&play("claude", events)),
                LIFE,
                at(9_000, events[events.len() - 1].1),
            )
            .iter()
            .filter(|s| matches!(s.primary, "approval" | "waiting"))
            .map(|s| s.ended_by)
            .collect()
        };
        for (name, more, expected) in [
            ("PostToolUse", tool("a"), "tool_ended"),
            ("PostToolUseFailure", tool("a"), "tool_ended"),
            ("Interrupt", json!({}), "interrupted"),
            ("UserPromptSubmit", json!({}), "new_prompt"),
            ("Stop", json!({"background_tasks": []}), "turn_over"),
            ("StopFailure", json!({}), "turn_over"),
            ("SessionEnd", json!({}), "session_over"),
        ] {
            let mut events = vec![
                (1_000, 0, "UserPromptSubmit", json!({})),
                (2_000, 0, "PreToolUse", tool("a")),
                (3_000, 0, "PermissionRequest", tool("a")),
            ];
            assert_eq!(ends(&events), [None], "it is still open");
            // Something else that happens meanwhile ends nothing.
            events.push((3_500, 0, "PostToolUse", tool("b")));
            assert_eq!(ends(&events), [None]);
            events.push((4_000, 0, name, more));
            assert_eq!(ends(&events), [Some(expected)], "{name}");
        }
        let mut events = vec![
            (1_000, 0, "UserPromptSubmit", json!({})),
            (2_000, 0, "PermissionRequest", sub(tool("a"))),
            (3_000, 0, "Stop", helper),
            (4_000, 0, "SubagentStop", sub(json!({}))),
        ];
        assert_eq!(ends(&events), [Some("agent_gone")]);
        // One of two is answered: a person is still waited for.
        events.insert(2, (2_500, 0, "PermissionRequest", tool("b")));
        events[3] = (3_000, 0, "PostToolUse", tool("b"));
        assert_eq!(ends(&events[..4]), [None]);
        // Two changes in one millisecond: the first one ended the question.
        let same = [
            (1_000, 0, "PermissionRequest", tool("a")),
            (2_000, 0, "PostToolUse", tool("a")),
            (2_000, 0, "Stop", json!({"background_tasks": []})),
        ];
        assert_eq!(ends(&same), [Some("tool_ended")]);
        // Over a sleep nobody can tell.
        let slept = [
            (1_000, 0, "PermissionRequest", tool("a")),
            (8_000, 6_000, "PostToolUse", tool("a")),
        ];
        assert_eq!(ends(&slept), [None]);
    }

    #[test]
    fn nothing_is_joined_over_a_sleep() {
        let mut events = vec![
            (1_000, 50, "UserPromptSubmit", json!({})),
            (2_000, 50, "PreToolUse", tool("a")),
            // Nine minutes later, eight of them asleep. The state is the same as before.
            (542_000, 480_050, "PostToolUse", tool("a")),
        ];
        assert_eq!(
            shown(Some(&play("claude", &events)), at(543_000, 480_050)),
            [
                "unknown:not_recorded 700-1000",
                "working 1000-2000",
                "unknown:machine_slept 2000-542000",
                "working 542000-543000+",
            ]
        );
        // The computer slept after the last event: nobody has said anything since.
        events.pop();
        assert_eq!(
            shown(Some(&play("claude", &events)), at(542_000, 480_050)),
            [
                "unknown:not_recorded 700-1000",
                "working 1000-2000",
                "unknown:machine_slept 2000-542000+",
            ]
        );
        // Two clocks that differ by less than a second are no sleep, however often it happens.
        let events: Vec<_> = (1..60)
            .map(|n| (n * 1_000, (n + 1) % 2 * 900, "UserPromptSubmit", json!({})))
            .collect();
        let log = play("claude", &events);
        assert_eq!(shown(Some(&log), at(60_000, 0)).len(), 2);
    }

    #[test]
    fn another_agent_in_the_pane_is_another_story() {
        let log = play("claude", &[(1_000, 0, "UserPromptSubmit", json!({}))]);
        for process in [(600, 71), (601, 70)] {
            let life = Life { process, ..LIFE };
            let all = segments(Some(&log), life, at(5_000, 0));
            assert_eq!(all.len(), 1);
            assert_eq!(
                (all[0].primary, all[0].cause),
                ("unknown", Some("not_recorded"))
            );
        }
        // Its first event starts a log of its own.
        let doc = json!({"hook_event_name": "UserPromptSubmit"});
        let record = apply(
            None,
            event("codex", &doc).unwrap(),
            9_000,
            "codex",
            (601, 90),
        );
        let next = Log::after(Some(log), &record, None, 9_000, 0);
        assert_eq!((next.process, next.steps.len()), ((601, 90), 1));
        assert_eq!(
            shown(None, at(5_000, 0)),
            ["unknown:not_recorded 700-5000+"]
        );
    }

    #[test]
    fn a_start_by_another_clock_hides_no_event() {
        let log = play("claude", &[(1_000, 0, "UserPromptSubmit", json!({}))]);
        let read = |began_ms, late_ms| {
            let life = Life {
                began_ms,
                late_ms,
                ..LIFE
            };
            let all = segments(Some(&log), life, at(5_000, 0));
            all.iter()
                .map(|s| (s.primary, s.first_ms))
                .collect::<Vec<_>>()
        };
        let whole = ("working", 1_001_000);
        // The calendar was corrected since the agent began: its start seems to lie behind its first event.
        assert_eq!(read(1_400, 400), [whole]);
        assert_eq!(read(900, 400), [("unknown", 1_000_900), whole]);
        // Farther back than that, the log is of another life.
        assert_eq!(read(1_401, 400), [("unknown", 1_001_401)]);
    }

    #[test]
    fn a_full_log_forgets_its_oldest_change_and_says_so() {
        let mut events = Vec::new();
        for n in 0..200 {
            events.push((1_000 + n * 20, 0, "UserPromptSubmit", json!({})));
            events.push((1_010 + n * 20, 0, "Stop", json!({"background_tasks": []})));
        }
        let kept = play("claude", &events[..LIMIT]);
        assert_eq!((kept.steps.len(), kept.forgotten), (LIMIT, false));
        let log = play("claude", &events);
        assert_eq!((log.steps.len(), log.forgotten), (LIMIT, true));
        let all = shown(Some(&log), at(9_000, 0));
        assert_eq!(all[0], "unknown:forgotten 700-2440");
        assert_eq!(all[1], "working 2440-2450");
        assert_eq!(all.last().unwrap(), "done 4990-9000+");
        // Both options and a comparison fit into one command of tmux, which takes 16 KiB.
        let longest = Log {
            steps: vec![
                Change {
                    step: Step::Working,
                    at_ms: 99_999_999_999,
                    ended: Some('t'),
                };
                LIMIT
            ],
            last_ms: 99_999_999_999,
            ..log
        };
        assert!(longest.text().len() < 4_000, "{}", longest.text().len());
    }

    #[test]
    fn late_events_and_times_ahead() {
        // The start of a tool overtakes the prompt, and a question comes in after its own end.
        let log = play(
            "claude",
            &[
                (1_005, 0, "PreToolUse", tool("a")),
                (1_000, 0, "UserPromptSubmit", json!({})),
                (2_000, 0, "Stop", json!({"background_tasks": []})),
                (1_900, 0, "PermissionRequest", tool("a")),
            ],
        );
        assert_eq!(
            shown(Some(&log), at(3_000, 0)),
            [
                "unknown:not_recorded 700-1005",
                "working 1005-2000",
                "done 2000-3000+"
            ]
        );
        // The computer was started again: the times of the log still lie ahead.
        assert_eq!(
            shown(Some(&log), at(1_500, 0)),
            ["unknown:not_recorded 700-1500+"]
        );
        // So does the sleep of a log that claims more of it than the computer has had.
        let text = |slept: u64| format!("1/600.70/0/2000/{slept}/w1005+d2000");
        for (slept, now, read) in [(0, 0, true), (5_900, 5_000, true), (6_100, 5_000, false)] {
            let log = Log::parse(&text(slept)).unwrap();
            assert_eq!(log.is_of(LIFE, 3_000, now), read);
            assert_eq!(
                shown(Some(&log), at(3_000, now)).len(),
                if read { 3 } else { 1 }
            );
        }
        // The reader and the writer agree on a first change from before the process began, too.
        for (first, read) in [(699, false), (700, true)] {
            let log = Log::parse(&format!("1/600.70/0/2000/0/w{first}+d2000")).unwrap();
            assert_eq!(log.is_of(LIFE, 3_000, 0), read);
            assert_eq!(
                shown(Some(&log), at(3_000, 0)) == ["unknown:not_recorded 700-3000+"],
                !read
            );
        }
        // Otherwise an hour of sleep would read as `done`.
        let honest = Log::parse(&text(0)).unwrap();
        assert_eq!(
            shown(Some(&honest), at(3_603_000, 3_600_000))[2..],
            ["done 2000-2000", "unknown:machine_slept 2000-3603000+"]
        );
    }

    #[test]
    fn foreign_text_is_no_log() {
        assert!(Log::parse("1/6.7/0/9/0/w5+d9").is_some());
        // An end belongs to a question. In front of the first change it may have been dropped.
        for (text, good) in [
            ("1/6.7/0/9/0/a5+w9t", true),
            ("1/6.7/0/9/0/q5+x9x", true),
            ("1/6.7/0/9/0/w5+d9t", false),
            ("1/6.7/0/9/0/a5+w6t+d9o", false),
            ("1/6.7/0/9/0/a5+s6+w9t", false),
            ("1/6.7/0/9/0/w5t+d9", false),
            ("1/6.7/1/9/0/w5t+d9", true),
        ] {
            assert_eq!(Log::parse(text).is_some(), good, "{text}");
        }
        let log = Log::parse("1/600.70/0/9210/0/a9000+w9210t").unwrap();
        let all = segments(Some(&log), LIFE, at(10_000, 0));
        assert_eq!(
            (all[1].primary, all[1].ended_by),
            ("approval", Some("tool_ended"))
        );
        assert_eq!(all[1].last_ms - all[1].first_ms, 210);
        assert!(Log::parse("1/6.7/1/9/0/-").is_some());
        let long = format!("1/6.7/0/9/0/{}", vec!["w5"; LIMIT + 1].join("+"));
        for bad in [
            "",
            "2/6.7/0/9/0/w5",
            "1/6/0/9/0/w5",
            "1/6.7/2/9/0/w5",
            "1/6.7/0/9/0/z5",
            "1/6.7/0/9/0/w",
            "1/6.7/0/9/0/w5+",
            "1/6.7/0/9/0/a5+w9z",
            "1/6.7/0/9/0/a5+w9tt",
            "1/6.7/0/9/0/wt",
            "1/6.7/0/9/0/w6+d5",
            "1/6.7/0/9/0/w10",
            "1/6.7/0/9/0/w5/more",
            &long,
        ] {
            assert_eq!(Log::parse(bad), None, "{bad}");
        }
    }
}
