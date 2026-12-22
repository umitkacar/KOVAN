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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step<'a> {
    attempt: &'a str,
    seq: usize,
    event: &'a str,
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
        _ => return Err(invalid()),
    };
    if mark & take != take || mark & exclude != 0 {
        return Err(invalid());
    }
    Ok((mark & !take) | put)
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
    for (i, value) in steps.iter().enumerate() {
        if !value.is_object() {
            return Err(invalid());
        }
        let step = Step::deserialize(value).map_err(|_| invalid())?;
        if step.attempt != attempt || step.seq != i + 1 {
            return Err(invalid());
        }
        mark = fire(mark, step.event)?;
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
}
