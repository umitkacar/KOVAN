//! `kovan hook claude|codex`: called by the agent's own hooks, inside its pane.
//!
//! An agent waits for its hooks. So this command prints nothing, exits 0 whatever it reads, and ends
//! after a fixed time. A fault here may cost a state; it never costs the agent a turn.
use super::Mux;
use crate::{
    detect::launcher,
    observe::{
        history::{Life, Log},
        hook::{apply, event, provider, Process, Record},
    },
};
use serde_json::{json, Value};
use std::{
    io::{self, Read},
    thread,
    time::Duration,
};

/// A hook document can hold the whole output of a tool. A larger one is ignored.
const LIMIT: u64 = 4 * 1024 * 1024;
const TIME: Duration = Duration::from_millis(200);
pub(super) const OPTION: &str = "@kovan-hook";
/// The changes of state since the agent began, for `kovan timeline`.
pub(super) const LOG: &str = "@kovan-timeline";

const CLAUDE: [&str; 14] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "Interrupt",
    "PreCompact",
    "PostCompact",
    "SessionEnd",
];
const CODEX: [&str; 11] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "SubagentStop",
    "Stop",
    "Interrupt",
    "PreCompact",
    "PostCompact",
    "SessionEnd",
];

// One clock that goes on while the computer sleeps, and one that rests. Both of macOS are the raw ones: CLOCK_MONOTONIC
// follows the calendar there, 10 s in six days on one Mac, and between it and the other one that would look like sleep.
#[cfg(target_os = "linux")]
const WITH_SLEEP: rustix::time::ClockId = rustix::time::ClockId::Boottime;
#[cfg(not(target_os = "macos"))]
const AWAKE: rustix::time::ClockId = rustix::time::ClockId::Monotonic;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const WITH_SLEEP: rustix::time::ClockId = AWAKE;
#[cfg(target_os = "macos")]
const WITH_SLEEP: libc::clockid_t = libc::CLOCK_MONOTONIC_RAW;
#[cfg(target_os = "macos")]
const AWAKE: libc::clockid_t = libc::CLOCK_UPTIME_RAW;

#[cfg(not(target_os = "macos"))]
fn read(clock: rustix::time::ClockId) -> u64 {
    let at = rustix::time::clock_gettime(clock);
    at.tv_sec as u64 * 1000 + at.tv_nsec as u64 / 1_000_000
}
#[cfg(target_os = "macos")]
fn read(clock: libc::clockid_t) -> u64 {
    let mut at = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the time is writable for the call. Both clocks are there since macOS 10.12, so it does not fail.
    unsafe { libc::clock_gettime(clock, &raw mut at) };
    at.tv_sec as u64 * 1000 + at.tv_nsec as u64 / 1_000_000
}

/// Milliseconds since the computer was started, sleep included. No change of the wall clock moves
/// it, so a clock that was set back cannot make every later event look old.
pub(super) fn since_boot() -> u64 {
    read(WITH_SLEEP)
}

/// How long the computer has slept since it was started, in milliseconds.
pub(super) fn slept() -> u64 {
    let awake = read(AWAKE);
    since_boot().saturating_sub(awake)
}

/// The start of a process, on the clock of the events.
/// Linux gives it on that very clock, in hundredths of a second on each machine KOVAN runs on.
#[cfg(target_os = "linux")]
fn began(started: u64) -> u64 {
    started.saturating_mul(10)
}
/// macOS gives it by the calendar, in microseconds, and has corrected the calendar since then. So it is near and not exact.
#[cfg(not(target_os = "linux"))]
fn began(started: u64) -> u64 {
    let ago = super::lifecycle::now().saturating_sub(started / 1000);
    since_boot().saturating_sub(ago)
}

pub(super) fn life(process: Process) -> Life {
    let began_ms = began(process.1);
    // A calendar goes wrong with the time: 20 parts in a million were measured, and it is put right in steps, too.
    let late_ms = if cfg!(target_os = "linux") {
        0
    } else {
        5_000 + since_boot().saturating_sub(began_ms) / 100
    };
    Life {
        process,
        began_ms,
        late_ms,
    }
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    match args {
        ["--print", name] if provider(name).is_some() => print(name),
        [name] => {
            let Some(kind) = provider(name) else {
                return Err(usage());
            };
            let at_ms = since_boot();
            thread::spawn(|| {
                thread::sleep(TIME);
                std::process::exit(0);
            });
            let _ = record(mux, kind, at_ms);
            Ok(())
        }
        _ => Err(usage()),
    }
}

fn usage() -> io::Error {
    io::Error::other("use kovan hook claude|codex, or kovan hook --print claude|codex")
}

/// The lines a person would add. Nothing is written anywhere.
fn print(name: &str) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let exe = exe
        .to_str()
        .filter(|path| !path.contains(['\'', '\n']))
        .ok_or_else(|| io::Error::other("the path of kovan cannot be quoted"))?;
    let entry = json!([{"hooks": [{"type": "command", "command": format!("'{exe}' hook {name}"), "timeout": 2}]}]);
    let events: &[&str] = if name == "claude" { &CLAUDE } else { &CODEX };
    let hooks: serde_json::Map<String, Value> = events
        .iter()
        .map(|event| ((*event).to_owned(), entry.clone()))
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"hooks": hooks}))?
    );
    Ok(())
}

fn record(mux: &Mux, kind: &'static str, at_ms: u64) -> Option<()> {
    let mut bytes = Vec::new();
    let mut stdin = io::stdin().lock();
    (&mut stdin).take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        // Read on to the end, or the agent would write into a closed pipe.
        let _ = io::copy(&mut stdin, &mut io::sink());
        return None;
    }
    let event = event(kind, &serde_json::from_slice(&bytes).ok()?)?;
    let pane = mux.caller().ok()?;
    let format = format!("#{{pane_pid}} {}", stored_format());
    let answer = mux
        .query(&["display-message", "-p", "-t", pane, &format])
        .ok()?;
    let (pane_pid, both) = answer.trim_end_matches('\n').split_once(' ')?;
    let process = agent(pane_pid.parse().ok()?)?;
    let (log, stored) = both.split_once(' ')?;
    let (mut log, mut stored) = (log.to_owned(), stored.to_owned());
    let slept_ms = slept();
    let life = life(process);
    // Each round that fails is one in which another hook got its own event in. TIME ends the rest.
    loop {
        // Somebody else wrote a time that still lies ahead. Next to it each real event would look old.
        let now_ms = since_boot();
        let mut old = Record::parse(&stored).filter(|old| old.newest() <= now_ms);
        let old_log = Log::parse(&log).filter(|log| log.is_of(life, now_ms, slept_ms));
        // Codex reports no end of a command that it left running, so its process is looked for once
        // in a turn.
        if let Some(old) = old
            .as_mut()
            .filter(|old| event.turns && old.process == process && old.left_commands())
        {
            if let Some(starts) = below(process.0) {
                old.forget_ended(&starts);
            }
        }
        let record = apply(old, event, at_ms, kind, process);
        let next = record.text();
        if next == stored {
            return Some(());
        }
        // The log changes only together with the record, so one comparison is enough for both.
        let next_log = Log::after(old_log, &record, event.ends(), at_ms, slept_ms).text();
        (log, stored) = swap(mux, pane, &stored, &next, &next_log)?;
        if stored == next {
            return Some(());
        }
    }
}

/// The log and the record. Foreign text in the first may hold anything, but no space gets here.
fn stored_format() -> String {
    format!("#{{s/ /_/:{LOG}}} #{{{OPTION}}}")
}

/// Two hooks can run at once. The server compares and sets in one step, and says what is there now.
fn swap(mux: &Mux, pane: &str, old: &str, new: &str, log: &str) -> Option<(String, String)> {
    let safe = |text: &str| {
        text.bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b"/.+-".contains(&b))
    };
    if !safe(new) || !safe(log) {
        return None;
    }
    // Foreign text in the option cannot go into a format. It is replaced as it stands.
    let same = if safe(old) {
        format!("#{{==:#{{{OPTION}}},{old}}}")
    } else {
        "1".into()
    };
    let set =
        format!("set-option -p -t {pane} {OPTION} '{new}' ; set-option -p -t {pane} {LOG} '{log}'");
    let show = stored_format();
    mux.query(&[
        "if-shell",
        "-F",
        "-t",
        pane,
        &same,
        &set,
        ";",
        "display-message",
        "-p",
        "-t",
        pane,
        &show,
    ])
    .ok()?
    .trim_end_matches('\n')
    .split_once(' ')
    .map(|(log, record)| (log.to_owned(), record.to_owned()))
}

/// The agent process that `snapshot` names for this pane, if it is one of our ancestors. A hook
/// that somebody runs from elsewhere speaks for no agent, and an agent that this one started as a
/// tool speaks for itself: its `Stop` must not close a question of the outer one.
fn agent(pane_pid: u32) -> Option<Process> {
    let subject = launcher::subject(pane_pid)?;
    let mut pid = std::process::id();
    for _ in 0..16 {
        pid = parent(pid)?;
        if pid == subject.0 {
            return Some(subject);
        }
        if pid <= 1 || pid == pane_pid || is_agent(pid) {
            return None;
        }
    }
    None
}

/// A process below the agent.
#[derive(Clone, Copy, Debug)]
pub(super) struct Child {
    /// On the clock of the record.
    pub started: u64,
    /// The processor time of it and of its children that have ended.
    pub cpu_ms: u64,
}

/// When the processes below `pid` started. None when they cannot all be seen.
pub(super) fn below(pid: u32) -> Option<Vec<u64>> {
    Some(children(pid)?.iter().map(|child| child.started).collect())
}

#[cfg(target_os = "linux")]
pub(super) fn children(pid: u32) -> Option<Vec<Child>> {
    const LIMIT: usize = 512;
    let mut found = Vec::new();
    let mut next = vec![pid];
    while let Some(pid) = next.pop() {
        let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
            continue; // it has just ended
        };
        for task in tasks {
            let Ok(children) =
                task.and_then(|t| std::fs::read_to_string(t.path().join("children")))
            else {
                continue;
            };
            for child in children.split_ascii_whitespace() {
                let child: u32 = child.parse().ok()?;
                if found.len() == LIMIT {
                    return None;
                }
                let Some(fields) = stat_fields(child) else {
                    continue;
                };
                let fields: Vec<&str> = fields.split_ascii_whitespace().collect();
                let number = |n: usize| fields.get(n).and_then(|f| f.parse::<u64>().ok());
                if let Some(ticks) = number(19).filter(|_| fields[0] != "Z") {
                    found.push(Child {
                        started: began(ticks),
                        cpu_ms: (11..15).filter_map(number).sum::<u64>() * 10,
                    });
                    next.push(child);
                }
            }
        }
    }
    Some(found)
}
#[cfg(target_os = "macos")]
pub(super) fn children(pid: u32) -> Option<Vec<Child>> {
    const LIMIT: usize = 512;
    let mut found = Vec::new();
    let mut next = vec![pid];
    while let Some(pid) = next.pop() {
        for child in launcher::started_by::<{ LIMIT + 1 }>(pid)? {
            // One that has ended gives nothing, also while its parent has not asked for its end yet.
            let Some((_, started)) = launcher::lifetime(child) else {
                continue;
            };
            if found.len() == LIMIT {
                return None;
            }
            found.push(Child {
                started: began(started),
                // Nothing for a process of somebody else, such as one behind sudo.
                cpu_ms: launcher::cpu_ms(child).unwrap_or(0),
            });
            next.push(child);
        }
    }
    Some(found)
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn children(_: u32) -> Option<Vec<Child>> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use launcher::is_agent;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn is_agent(_: u32) -> bool {
    true
}

#[cfg(target_os = "linux")]
pub(super) fn parent(pid: u32) -> Option<u32> {
    stat(pid, 1)?.try_into().ok()
}

/// The fields of /proc/PID/stat after the name. The name may hold spaces and parentheses itself.
#[cfg(target_os = "linux")]
fn stat_fields(pid: u32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(stat.rsplit_once(')')?.1.to_owned())
}
#[cfg(target_os = "linux")]
fn stat(pid: u32, field: usize) -> Option<u64> {
    stat_fields(pid)?
        .split_ascii_whitespace()
        .nth(field)?
        .parse()
        .ok()
}

#[cfg(target_os = "macos")]
pub(super) use launcher::parent;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn parent(_: u32) -> Option<u32> {
    None
}
