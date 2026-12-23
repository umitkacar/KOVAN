//! `kovan timeline PIN`: what one agent did since it began, as its own hooks told it.
use super::{hook, lifecycle, machines::Pin, Mux};
use crate::{
    detect::launcher,
    observe::history::{segments, Log, Now, Segment},
};
use serde::Serialize;
use std::io::{self, Write};

const VERSION: u8 = 1;

#[derive(Serialize)]
struct Process {
    pid: u32,
    started: u64,
}

#[derive(Serialize)]
struct Timeline {
    version: u8,
    captured_ms: u64,
    pin: Pin,
    process: Process,
    segments: Vec<Segment>,
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    let pin = match args {
        [pin] | [pin, "--json"] => Pin::parse(pin)?,
        _ => return Err(io::Error::other("use kovan timeline PIN [--json]")),
    };
    let gone = || io::Error::other("target moved, closed or unavailable");
    let format = format!(
        "#{{pid}}.#{{start_time}}.#{{s/^.//:session_id}}.#{{s/^.//:window_id}}.#{{s/^.//:pane_id}}.#{{pane_pid}} #{{{}}}",
        hook::LOG
    );
    let answer = mux
        .query(&["-N", "display-message", "-p", "-t", &pin.dest(), &format])
        .map_err(|_| gone())?;
    let now = Now {
        wall_ms: lifecycle::now(),
        boot_ms: hook::since_boot(),
        slept_ms: hook::slept(),
    };
    let (identity, log) = answer
        .trim_end_matches('\n')
        .split_once(' ')
        .ok_or_else(gone)?;
    if identity != pin.encode() {
        return Err(gone());
    }
    // The start of a process is a time only on Linux, and no hook records anything elsewhere yet.
    if cfg!(not(target_os = "linux")) {
        return Err(io::Error::other("timeline needs Linux for now"));
    }
    let process = launcher::subject(pin.pid)
        .ok_or_else(|| io::Error::other("cannot tell the process of this pane"))?;
    let log = Log::parse(log);
    // Linux counts the start of a process in hundredths of a second.
    let segments = segments(log.as_ref(), process, now);
    let mut text = serde_json::to_vec(&Timeline {
        version: VERSION,
        captured_ms: now.wall_ms,
        pin,
        process: Process {
            pid: process.0,
            started: process.1,
        },
        segments,
    })?;
    text.push(b'\n');
    io::stdout().lock().write_all(&text)
}
