//! `kovan question PIN`: what one agent asks, as it stands on its screen. It reads and never answers.
use super::{hook, join, lifecycle, machines::Pin, Known, Mux};
use crate::{
    detect::{
        self, launcher,
        question::{Kind, Question, Reading},
    },
    observe::hook::{Question as Asked, Record},
};
use serde::Serialize;
use std::{
    io::{self, Read, Write},
    time::Duration,
};

const VERSION: u8 = 1;
const IDENTITY: &str =
    "#{pid}.#{start_time}.#{s/^.//:session_id}.#{s/^.//:window_id}.#{s/^.//:pane_id}.#{pane_pid}";

#[derive(Serialize)]
struct Process {
    pid: u32,
    started: u64,
}

#[derive(Serialize)]
struct Answer {
    version: u8,
    captured_ms: u64,
    pin: Pin,
    process: Process,
    question: Option<Box<Question>>,
}

/// No evidence is not "no question".
fn seen(reading: Reading) -> io::Result<Option<Box<Question>>> {
    match reading {
        Reading::Asked(question) => Ok(Some(question)),
        Reading::Nothing => Ok(None),
        Reading::Hidden => Err(io::Error::other(
            "the agent shows an older part of its screen; a question can wait behind it",
        )),
    }
}

/// Only when the record holds one open question, and one that fits: which of several is on the screen, nobody can tell.
fn since(record: &Record, kind: Kind) -> Option<u64> {
    let [asked] = record.questions.as_slice() else {
        return None;
    };
    // A plan is a choice on the screen and an approval for the hook.
    match (kind, asked.kind) {
        (Kind::Permission | Kind::Choice, Asked::Approval) | (Kind::Choice, Asked::Input) => {
            Some(asked.at)
        }
        _ => None,
    }
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    let pin = match args {
        [pin] | [pin, "--json"] => Pin::parse(pin)?,
        _ => return Err(io::Error::other("use kovan question PIN [--json]")),
    };
    let gone = || io::Error::other("target moved, closed or unavailable");
    let look = |format: &str| {
        mux.query(&["-N", "display-message", "-p", "-t", &pin.dest(), format])
            .map_err(|_| gone())
    };
    let captured_ms = lifecycle::now();
    let first = look(&format!(
        "{IDENTITY} #{{s/[\x01-\x1f\x7f]/ /:{}}}\t{}",
        hook::OPTION,
        super::PANE_FORMAT
    ))?;
    let reading = join::Reading {
        captured_ms,
        wall_ms: lifecycle::now(),
        boot_ms: hook::since_boot(),
    };
    let parsed = super::parse_rows(&first, true)?;
    let [(prefix, entry)] = parsed.as_slice() else {
        return Err(gone());
    };
    let (identity, record) = prefix.split_once(' ').ok_or_else(gone)?;
    if identity != pin.encode() || entry.dead {
        return Err(gone());
    }
    let process = launcher::subject(pin.pid)
        .ok_or_else(|| io::Error::other("cannot tell the process of this pane"))?;
    let agent = Known::of(entry, captured_ms)
        .agent
        .ok_or_else(|| io::Error::other("no agent that KOVAN knows runs in this pane"))?;
    let hidden = || io::Error::other("the pane is in copy mode; its present screen is not visible");
    if entry.in_mode {
        return Err(hidden());
    }
    let styled: &[&str] = if agent == "claude" { &["-e"] } else { &[] };
    let dest = pin.dest();
    let ask = [&["-N", "capture-pane", "-p"], styled, &["-t", &dest]].concat();
    let screen = mux
        .query_with_timeout(&ask, Duration::from_secs(2))
        .map_err(|_| io::Error::other("the screen of this pane could not be read"))?;
    // The words of a pane that was replaced meanwhile belong to nobody who was asked for.
    let after = look(&format!("{IDENTITY} #{{pane_dead}} #{{pane_in_mode}}"))?;
    let (identity, flags) = after.trim_end().split_once(' ').ok_or_else(gone)?;
    if identity != pin.encode()
        || !flags.starts_with("0 ")
        || launcher::subject(pin.pid) != Some(process)
    {
        return Err(gone());
    }
    if flags != "0 0" {
        return Err(hidden());
    }
    let progress = detect::osc_progress(entry.progress);
    let mut question = seen(detect::question::read(
        agent,
        &screen,
        entry.title,
        &progress,
    ))?;
    if let Some(question) = &mut question {
        question.since_ms = Record::parse(record)
            .filter(|r| r.process == process && reading.accepts(r))
            .and_then(|r| since(&r, question.kind))
            .map(|at| reading.wall(at));
    }
    print(&Answer {
        version: VERSION,
        captured_ms,
        pin,
        process: Process {
            pid: process.0,
            started: process.1,
        },
        question,
    })
}

/// `kovan classify --agent NAME --question`: the same for a screen from the standard input.
pub(super) fn classify(agent: &str) -> io::Result<()> {
    let mut screen = String::new();
    io::stdin().take(1_048_577).read_to_string(&mut screen)?;
    if screen.len() > 1_048_576 {
        return Err(io::Error::other("screen exceeds 1 MiB"));
    }
    if detect::canonical_agent(agent).is_none() {
        return Err(io::Error::other("unknown agent"));
    }
    print(&seen(detect::question::read(agent, &screen, "", ""))?)
}

fn print(document: &impl Serialize) -> io::Result<()> {
    let mut text = serde_json::to_vec(document)?;
    text.push(b'\n');
    io::stdout().lock().write_all(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_needs_one_open_question_that_fits() {
        let record = |asked: &str| {
            Record::parse(&format!(
                "2/9/claude/executing/0/0/0/600.70/1/0/0/{asked}/-"
            ))
            .unwrap()
        };
        for (asked, kind, at) in [
            ("a.m.1.7", Kind::Permission, Some(7)),
            ("a.m.1.7", Kind::Choice, Some(7)),
            ("i.m.n.7", Kind::Choice, Some(7)),
            ("i.m.n.7", Kind::Permission, None),
            ("a.m.1.7", Kind::Start, None),
            ("a.m.1.7", Kind::Unknown, None),
            ("a.m.1.7+a.ab.1.8", Kind::Permission, None),
            ("-", Kind::Permission, None),
        ] {
            assert_eq!(since(&record(asked), kind), at, "{asked} {kind:?}");
        }
    }

    #[test]
    fn a_hidden_screen_is_an_error() {
        assert!(seen(Reading::Hidden).is_err());
        assert!(seen(Reading::Nothing).unwrap().is_none());
    }
}
