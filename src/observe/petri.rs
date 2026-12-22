//! One bounded replay, one task attempt. Each bit is a place of a 1-safe net.
//! Consuming and producing RUN on a transition reads it without ending the run.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

const NEW: u16 = 1;
const QUEUE: u16 = 2;
const RUN: u16 = 4;
const TEST: u16 = 8;
const TEST_OK: u16 = 16;
const REVIEW: u16 = 32;
const REVIEW_OK: u16 = 64;
const SENT: u16 = 128;
const CHILD: u16 = 256;
const WATCH: u16 = 512;
const FINAL: u16 = 1024;
const FAILED: u16 = 2048;
const TESTS: u16 = TEST | TEST_OK;
const REVIEWS: u16 = REVIEW | REVIEW_OK;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step<'a> {
    attempt: &'a str,
    seq: usize,
    event: &'a str,
    /// Which version of the work a test or a review is about. An opaque word.
    #[serde(default)]
    subject: Option<&'a str>,
}

#[derive(Serialize, Debug)]
pub(super) struct Task {
    pub phase: &'static str,
    pub child: &'static str,
    pub monitoring: bool,
    pub testing: bool,
    pub reviewing: bool,
    tests_passed: bool,
    review_passed: bool,
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    test_subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review_subject: Option<String>,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "invalid or incomplete task replay",
    )
}

fn fire(mark: u16, event: &str) -> io::Result<u16> {
    // (input places, output places, inhibitor places)
    let (take, put, exclude) = match event {
        "queued" => (NEW, QUEUE, 0),
        "started" => (QUEUE, RUN, 0),
        "watch_started" => (RUN, RUN | WATCH, WATCH),
        "watch_stopped" => (RUN | WATCH, RUN, 0),
        "delegated" => (RUN, RUN | SENT, SENT | CHILD),
        "child_started" => (RUN | SENT, RUN | CHILD, 0),
        "child_finished" => (RUN | CHILD, RUN, 0),
        "test_started" => (RUN, RUN | TEST, TEST | TEST_OK),
        "test_passed" => (RUN | TEST, RUN | TEST_OK, 0),
        "review_started" => (RUN, RUN | REVIEW, REVIEW | REVIEW_OK),
        "review_passed" => (RUN | REVIEW, RUN | REVIEW_OK, 0),
        "test_failed" => (RUN | TEST, FAILED, 0),
        "review_failed" => (RUN | REVIEW, FAILED, 0),
        "verified" => (RUN | TEST_OK | REVIEW_OK, FINAL, WATCH | SENT | CHILD),
        // These two empty places, whatever is in them. The work is another one, or only what it lands
        // on: then the review of the work still holds, and a test does not.
        "changed" if mark & RUN != 0 => return Ok(mark & !(TESTS | REVIEWS)),
        "moved" if mark & RUN != 0 => return Ok(mark & !TESTS),
        _ => return Err(invalid()),
    };
    if mark & take != take || mark & exclude != 0 {
        return Err(invalid());
    }
    Ok((mark & !take) | put)
}

/// The subjects of one kind of check, tests or reviews.
#[derive(Default)]
struct Subjects<'a> {
    /// Of the check that runs or has passed. None inside: it was started without one.
    now: Option<Option<&'a str>>,
    /// Of checks that a change has overtaken. Their answers may still come.
    before: Vec<&'a str>,
}

impl<'a> Subjects<'a> {
    fn start(&mut self, subject: Option<&'a str>) {
        self.now = Some(subject);
    }
    fn overtaken(&mut self) {
        self.before.extend(self.now.take().flatten());
    }
    /// Whether an answer is about the present check. One to a check that was overtaken counts for
    /// nothing. One that nobody waits for is an error.
    fn answers(&self, subject: Option<&'a str>) -> io::Result<bool> {
        if self.now == Some(subject) {
            return Ok(true);
        }
        match subject {
            Some(word) if self.before.contains(&word) => Ok(false),
            _ => Err(invalid()),
        }
    }
    fn word(&self) -> Option<String> {
        self.now.flatten().map(Into::into)
    }
}

pub(super) fn replay(data: &Value) -> io::Result<Task> {
    let attempt = data["attempt"]
        .as_str()
        .filter(|id| !id.trim().is_empty() && id.len() <= 128)
        .ok_or_else(invalid)?;
    let steps = data["events"]
        .as_array()
        .filter(|events| (1..=256).contains(&events.len()))
        .ok_or_else(invalid)?;
    let mut mark = NEW;
    let (mut tests, mut reviews) = (Subjects::default(), Subjects::default());
    let mut changed = false;
    for (i, value) in steps.iter().enumerate() {
        if !value.is_object() {
            return Err(invalid());
        }
        let step = Step::deserialize(value).map_err(|_| invalid())?;
        if step.attempt != attempt || step.seq != i + 1 {
            return Err(invalid());
        }
        let word = |w: &str| (1..=128).contains(&w.len()) && !w.chars().any(char::is_control);
        if step.subject.is_some_and(|w| !word(w)) {
            return Err(invalid());
        }
        let about = match step.event {
            "test_started" | "test_passed" | "test_failed" => Some(&mut tests),
            "review_started" | "review_passed" | "review_failed" => Some(&mut reviews),
            _ => None,
        };
        match about {
            Some(checks) if step.event.ends_with("_started") => checks.start(step.subject),
            Some(checks) => {
                if !checks.answers(step.subject)? {
                    continue;
                }
            }
            // Only a check has a subject.
            None if step.subject.is_some() => return Err(invalid()),
            None => {}
        }
        mark = fire(mark, step.event).map_err(|e| {
            let missing = mark & RUN != 0 && mark & (TEST_OK | REVIEW_OK) != TEST_OK | REVIEW_OK;
            if step.event == "verified" && changed && missing {
                io::Error::new(
                    e.kind(),
                    "the work or its base changed after a check that is needed",
                )
            } else {
                e
            }
        })?;
        match step.event {
            "changed" => {
                tests.overtaken();
                reviews.overtaken();
                changed = true;
            }
            "moved" => {
                tests.overtaken();
                changed = true;
            }
            _ => {}
        }
    }
    let has = |p| mark & p != 0;
    Ok(Task {
        phase: if has(QUEUE) {
            "queued"
        } else if has(FAILED) {
            "failed"
        } else if has(FINAL) {
            "verified"
        } else {
            "running"
        },
        child: if has(SENT) {
            "sent"
        } else if has(CHILD) {
            "running"
        } else {
            "none"
        },
        monitoring: has(WATCH),
        testing: has(TEST),
        reviewing: has(REVIEW),
        tests_passed: has(TEST_OK | FINAL),
        review_passed: has(REVIEW_OK | FINAL),
        verified: has(FINAL),
        test_subject: tests.word(),
        review_subject: reviews.word(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_reachable_markings_obey_the_join() {
        let mut states = std::collections::BTreeSet::from([NEW]);
        let mut pending = vec![NEW];
        while let Some(m) = pending.pop() {
            for event in [
                "queued",
                "started",
                "test_started",
                "review_started",
                "test_passed",
                "review_passed",
                "test_failed",
                "review_failed",
                "watch_started",
                "watch_stopped",
                "delegated",
                "child_started",
                "child_finished",
                "verified",
                "changed",
                "moved",
            ] {
                if let Ok(n) = fire(m, event) {
                    assert_eq!(m & (FINAL | FAILED), 0);
                    if n & FINAL != 0 {
                        assert_eq!(m, RUN | TEST_OK | REVIEW_OK);
                    }
                    assert_ne!(n & (SENT | CHILD), SENT | CHILD);
                    if states.insert(n) {
                        pending.push(n);
                    }
                }
            }
        }
        assert!(states.contains(&FINAL));
        assert!(states.contains(&(RUN | WATCH | TEST | REVIEW | CHILD)));
        assert!(states.contains(&FAILED));
    }

    /// `event` or `event:subject` for each step.
    fn run(steps: &str) -> io::Result<Task> {
        let events: Vec<Value> = steps
            .split_whitespace()
            .enumerate()
            .map(|(i, step)| {
                let mut value = serde_json::json!({"attempt": "a", "seq": i + 1});
                let (event, subject) = step
                    .split_once(':')
                    .map_or((step, None), |(e, s)| (e, Some(s)));
                value["event"] = event.into();
                if let Some(subject) = subject {
                    value["subject"] = subject.into();
                }
                value
            })
            .collect();
        replay(&serde_json::json!({"attempt": "a", "events": events}))
    }
    const PASSED: &str = "queued started test_started test_passed review_started review_passed";

    #[test]
    fn a_change_asks_for_both_checks_again_and_a_new_base_for_the_test() {
        assert!(run(&format!("{PASSED} verified")).unwrap().verified);
        for event in ["changed", "moved"] {
            let why = run(&format!("{PASSED} {event} verified"))
                .unwrap_err()
                .to_string();
            assert!(why.contains("changed after a check"), "{why}");
        }
        let test = "test_started test_passed";
        let review = "review_started review_passed";
        assert!(
            run(&format!("{PASSED} moved {test} verified"))
                .unwrap()
                .verified
        );
        assert!(run(&format!("{PASSED} changed {test} verified")).is_err());
        assert!(
            run(&format!("{PASSED} changed {test} {review} verified"))
                .unwrap()
                .verified
        );
        // Without a change a check that has passed is not made again.
        assert!(run(&format!("{PASSED} {test}")).is_err());
        assert!(run("queued changed").is_err());
        assert!(run(&format!("{PASSED} verified changed")).is_err());
    }

    #[test]
    fn a_late_answer_counts_for_its_own_subject_only() {
        let late = "queued started test_started:one changed test_started:two";
        let task = run(&format!("{late} test_passed:one")).unwrap();
        assert!(task.testing && !task.tests_passed);
        assert_eq!(task.test_subject.as_deref(), Some("two"));
        // The failure of an old version says nothing about the new one.
        assert_eq!(
            run(&format!("{late} test_failed:one")).unwrap().phase,
            "running"
        );
        assert_eq!(
            run(&format!("{late} test_failed:two")).unwrap().phase,
            "failed"
        );
        assert!(
            run(&format!("{late} test_passed:two"))
                .unwrap()
                .tests_passed
        );
        // A review has its own words, and an answer to nobody's question is an error.
        for wrong in [
            "test_passed:three",
            "test_passed",
            "review_passed:one",
            "changed:three",
        ] {
            assert!(run(&format!("{late} {wrong}")).is_err(), "{wrong}");
        }
        assert!(run("queued started test_started test_passed:one").is_err());
        let long = "x".repeat(129);
        assert!(run(&format!("queued started test_started:{long}")).is_err());
        assert!(run("queued started test_started:").is_err());
    }

    #[test]
    fn a_trace_without_subjects_looks_as_before() {
        let task = serde_json::to_string(&run(PASSED).unwrap()).unwrap();
        assert!(!task.contains("subject"), "{task}");
    }
}

#[cfg(test)]
mod orders;
