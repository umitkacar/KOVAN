//! Every short order in which a change overtakes a test or a review, against the real replay.
//!
//! The rule under test: `verified` is accepted exactly when a test has passed for the present work on its
//! present base, and a review for the present work. An answer to a check that was overtaken is accepted
//! and changes nothing.
//!
//! `Truth` counts versions and knows no net. Left out: failed checks, a watch, a child, checks without
//! a subject. The tests beside this one have those.
use super::*;
use serde_json::json;

/// Steps in one order. By hand: `KOVAN_ORDER_LENGTH=8 cargo test petri`.
const LENGTH: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Act {
    Changed,
    Moved,
    Test,
    Review,
    /// The answer to the check with this number, in the order of their starts.
    Passed(usize),
}
use Act::*;

#[derive(Clone, Copy)]
struct Check {
    review: bool,
    work: usize,
    base: usize,
    passed: bool,
}

#[derive(Clone, Default)]
struct Truth {
    work: usize,
    base: usize,
    checks: Vec<Check>,
}

impl Truth {
    fn present(&self, review: bool) -> Option<Check> {
        let now = |c: &&Check| {
            c.review == review && c.work == self.work && (review || c.base == self.base)
        };
        self.checks.iter().find(now).copied()
    }
    fn passed(&self, review: bool) -> bool {
        self.present(review).is_some_and(|c| c.passed)
    }
    fn legal(&self) -> Vec<Act> {
        let mut all = vec![Changed, Moved];
        all.extend(self.present(false).is_none().then_some(Test));
        all.extend(self.present(true).is_none().then_some(Review));
        all.extend(
            (0..self.checks.len())
                .filter(|i| !self.checks[*i].passed)
                .map(Passed),
        );
        all
    }
    /// Takes the step and tells the event that a caller would send for it.
    fn take(&mut self, step: Act) -> Value {
        let word = |c: Check| {
            if c.review {
                format!("r{}", c.work)
            } else {
                format!("t{}.{}", c.work, c.base)
            }
        };
        match step {
            Changed => {
                self.work += 1;
                json!({"event": "changed"})
            }
            Moved => {
                self.base += 1;
                json!({"event": "moved"})
            }
            Test | Review => {
                let check = Check {
                    review: step == Review,
                    work: self.work,
                    base: self.base,
                    passed: false,
                };
                self.checks.push(check);
                json!({"event": if check.review { "review_started" } else { "test_started" }, "subject": word(check)})
            }
            Passed(i) => {
                self.checks[i].passed = true;
                let check = self.checks[i];
                json!({"event": if check.review { "review_passed" } else { "test_passed" }, "subject": word(check)})
            }
        }
    }
}

fn run(events: &[Value], forgotten: Option<&str>) -> io::Result<Task> {
    let mut all = vec![json!({"event": "queued"}), json!({"event": "started"})];
    all.extend(
        events
            .iter()
            .filter(|e| e["event"].as_str() != forgotten)
            .cloned(),
    );
    for (i, event) in all.iter_mut().enumerate() {
        event["attempt"] = json!("a");
        event["seq"] = json!(i + 1);
    }
    replay(&json!({"attempt": "a", "events": all}))
}

/// All orders of up to `left` more steps. The number of orders, or the first one that disagrees.
/// `forgotten` is an event that the caller never sends.
fn play(
    truth: &Truth,
    events: &mut Vec<Value>,
    left: usize,
    forgotten: Option<&str>,
) -> Result<usize, String> {
    let (test, review) = (truth.passed(false), truth.passed(true));
    let agrees = run(events, forgotten)
        .is_ok_and(|t| t.tests_passed == test && t.review_passed == review && !t.verified);
    events.push(json!({"event": "verified"}));
    let verified = run(events, forgotten).is_ok_and(|t| t.verified);
    events.pop();
    if !agrees || verified != (test && review) {
        return Err(format!(
            "test {test}, review {review}, verified accepted {verified}: {}",
            json!(events)
        ));
    }
    let mut orders = 1;
    if left > 0 {
        for step in truth.legal() {
            let mut next = truth.clone();
            events.push(next.take(step));
            orders += play(&next, events, left - 1, forgotten)?;
            events.pop();
        }
    }
    Ok(orders)
}

#[test]
fn no_order_verifies_a_version_that_was_not_tested_and_read() {
    let length = std::env::var("KOVAN_ORDER_LENGTH").map_or(LENGTH, |n| n.parse().unwrap());
    let orders = play(&Truth::default(), &mut Vec::new(), length, None)
        .unwrap_or_else(|why| panic!("{why}"));
    println!("{orders} orders of up to {length} steps");
    assert!(orders > 5_000);
}

#[test]
fn the_orders_find_a_change_that_was_not_told() {
    for event in ["changed", "moved"] {
        let why = play(&Truth::default(), &mut Vec::new(), LENGTH, Some(event)).expect_err(event);
        println!("{event}: {why}");
    }
}
