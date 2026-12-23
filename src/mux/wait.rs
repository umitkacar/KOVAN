//! Wait for a single observed pane state without focusing or writing to it.
use super::{lifecycle, parse_inventory, Entry, Mux, Pane, ReadStatus, PANE_FORMAT};
use std::{
    io, thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(100);
const USAGE: &str = "wait %ID --until STATE[,STATE] [--timeout-ms N] [--json]";

struct Options<'a> {
    id: &'a str,
    states: Vec<&'a str>,
    timeout: Duration,
    json: bool,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

fn parse<'a>(args: &[&'a str]) -> io::Result<Options<'a>> {
    let Some((&id, mut flags)) = args.split_first() else {
        return Err(invalid(USAGE));
    };
    let number = id.strip_prefix('%').and_then(|n| n.parse::<u32>().ok());
    if !number.is_some_and(|n| format!("%{n}") == id) {
        return Err(invalid("expected a numeric pane ID such as %2"));
    }
    let mut states = Vec::new();
    let mut timeout = None;
    let mut json = false;
    while !flags.is_empty() {
        match flags {
            ["--until", list, rest @ ..] if states.is_empty() => {
                // Unknown cannot prove success; a failed capture never matches (see `satisfied`).
                for state in list.split(',') {
                    if !matches!(
                        state,
                        "idle"
                            | "working"
                            | "background"
                            | "waiting"
                            | "paused"
                            | "blocked"
                            | "done"
                            | "down"
                            | "unknown"
                    ) || states.contains(&state)
                    {
                        return Err(invalid(
                            "choose distinct states from idle, working, background, waiting, paused, blocked, done, down, unknown",
                        ));
                    }
                    states.push(state);
                }
                flags = rest;
            }
            ["--timeout-ms", value, rest @ ..]
                if timeout.is_none() && value.bytes().all(|b| b.is_ascii_digit()) =>
            {
                timeout = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| invalid("invalid timeout in milliseconds"))?,
                );
                flags = rest;
            }
            ["--json", rest @ ..] if !json => {
                json = true;
                flags = rest;
            }
            _ => return Err(invalid(USAGE)),
        }
    }
    if states.is_empty() {
        return Err(invalid(USAGE));
    }
    Ok(Options {
        id,
        states,
        timeout: Duration::from_millis(timeout.unwrap_or(30_000)),
        json,
    })
}

// The server emits its PID, startup time and session creation time together
// with the target's inventory row. The pane output counter changes on every
// write and cannot identify a process. On Linux also check kernel start ticks.
#[derive(PartialEq, Eq)]
struct Identity {
    server: String,
    session: String,
    window: String,
    pid: u32,
    started: Option<u64>,
    dead: bool,
}

#[cfg(target_os = "linux")]
pub(super) fn start_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    // Field 2 is parenthesized and may contain spaces, ')' and non-UTF8 bytes.
    let end = stat.iter().rposition(|&b| b == b')')?;
    std::str::from_utf8(&stat[end + 1..])
        .ok()?
        .split_ascii_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

#[cfg(not(target_os = "linux"))]
fn start_ticks(_: u32) -> Option<u64> {
    None
}

impl Identity {
    fn accepts(&self, other: &Self) -> bool {
        self.server==other.server && self.session==other.session && self.window==other.window &&
            // tmux clears pane_pid on exit. A retained dead pane is distinct
            // from a missing target, and a later respawn invalidates the wait.
            (other.dead || (!self.dead && self.pid==other.pid && self.started==other.started))
    }
}

fn target<'a>(raw: &'a str, id: &str) -> io::Result<(Identity, Entry<'a>)> {
    if raw.is_empty() {
        return Err(io::Error::other("wait target is no longer available"));
    }
    if raw.contains('\n') {
        return Err(io::Error::other(
            "ambiguous pane membership; select one session with -t",
        ));
    }
    let (server, body) = raw
        .split_once(' ')
        .ok_or_else(|| io::Error::other("missing tmux identity"))?;
    if server.split(':').count() != 3
        || !server.split(':').all(|field| field.parse::<u64>().is_ok())
    {
        return Err(io::Error::other("invalid tmux identity"));
    }
    let row = parse_inventory(body)?
        .pop()
        .filter(|row| row.id == id && (row.dead || row.pid > 0))
        .ok_or_else(|| io::Error::other("wait requires a non-sidebar target"))?;
    let pin = Identity {
        server: server.to_string(),
        session: row.session.into(),
        window: row.window.into(),
        pid: row.pid,
        started: if row.dead { None } else { start_ticks(row.pid) },
        dead: row.dead,
    };
    Ok((pin, row))
}

fn remaining(end: Instant) -> io::Result<Duration> {
    end.checked_duration_since(Instant::now())
        .filter(|t| !t.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

// Preserve existing working matches. Refine only for explicitly requested modes.
fn observed_state<'a>(states: &[&str], pane: &'a Pane) -> &'a str {
    if pane.state == "blocked" && pane.detail == "pane_report_paused" && states.contains(&"paused")
    {
        return "paused";
    }
    let mode = super::home::activity::label(&pane.state, pane.activity.work_mode);
    if states.contains(&mode) {
        mode
    } else {
        &pane.state
    }
}

/// A failed capture reads `unknown` but proves nothing about the pane (#60):
/// it never satisfies a wait, even `--until unknown`; the wait keeps polling
/// and reports the detail if it times out. The typed read status decides;
/// `detail` is display text only (#65).
fn satisfied(states: &[&str], pane: &Pane) -> bool {
    states.contains(&observed_state(states, pane)) && pane.read_status != ReadStatus::Unavailable
}

fn observe(
    mux: &Mux,
    opts: &Options<'_>,
    end: Instant,
    last: &mut String,
    last_detail: &mut String,
) -> io::Result<()> {
    // Filtering in tmux avoids fetching other panes' labels, titles or screens.
    let filter = format!("#{{==:#{{pane_id}},{}}}", opts.id);
    let template = format!("#{{pid}}:#{{start_time}}:#{{session_created}} {PANE_FORMAT}");
    let mut args = vec!["-N", "list-panes"];
    match mux.anchor.as_deref() {
        Some(anchor) => args.extend(["-s", "-t", anchor]),
        None => args.push("-a"),
    }
    args.extend(["-f", &filter, "-F", &template]);
    // Both the initial read and the confirmation may outlast a single
    // client. Keep the original deadline and any identity already pinned.
    let read = || loop {
        match mux.query_with_timeout(&args, remaining(end)?) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                thread::sleep(POLL.min(remaining(end)?));
            }
            result => return result,
        }
    };
    let mut pin: Option<Identity> = None;
    loop {
        let raw = read()?;
        let (identity, entry) = target(&raw, opts.id)?;
        if pin.as_ref().is_some_and(|old| !old.accepts(&identity)) {
            return Err(io::Error::other("wait target was replaced or moved"));
        }
        pin = Some(identity);
        let pane = mux.classify_entry(
            &entry,
            lifecycle::now(),
            remaining(end)?,
            &super::home::activity::Feed::load(),
        );
        // Decide on the typed status before the display fields are moved out (#65).
        let matched = satisfied(&opts.states, &pane);
        *last = observed_state(&opts.states, &pane).to_owned();
        *last_detail = pane.detail;
        if matched {
            // Capture may have raced a move, exit or respawn. Verify membership
            // after classification without requiring output to stop changing.
            let confirmed = read()?;
            let (latest, row) = target(&confirmed, opts.id)?;
            if !pin.as_ref().is_some_and(|old| old.accepts(&latest)) {
                return Err(io::Error::other("wait target changed during observation"));
            }
            if entry.dead == row.dead
                && entry.report == row.report
                && entry.command == row.command
                && entry.in_mode == row.in_mode
                && entry.title == row.title
                && entry.window_name == row.window_name
                && entry.session_name == row.session_name
                && entry.generation == row.generation
                && {
                    let again = mux.classify_entry(
                        &row,
                        lifecycle::now(),
                        remaining(end)?,
                        &super::home::activity::Feed::load(),
                    );
                    let confirmed_state = observed_state(&opts.states, &again);
                    let same = confirmed_state == *last && satisfied(&opts.states, &again);
                    if !same {
                        // Report the reading that blocked the match, not the first one.
                        *last = confirmed_state.to_owned();
                        *last_detail = again.detail;
                    }
                    same
                }
            {
                remaining(end)?;
                return Ok(());
            }
        }
        thread::sleep(POLL.min(remaining(end)?));
    }
}

fn wait_matched(observation: io::Result<()>, end: Instant) -> io::Result<bool> {
    match observation {
        Ok(()) => Ok(true),
        // Only exhaustion of the caller's budget produces exit 124.
        Err(e) if e.kind() == io::ErrorKind::TimedOut && Instant::now() >= end => Ok(false),
        Err(e) => Err(e),
    }
}

/// The last state that was seen, and whether it was one of `states`.
pub(super) struct Seen {
    pub state: String,
    pub matched: bool,
}

/// The same wait for another command of ours: until one of `states`, `timeout` at most.
pub(super) fn first(mux: &Mux, id: &str, states: &[&str], timeout: Duration) -> io::Result<Seen> {
    let end = Instant::now() + timeout;
    let opts = Options {
        id,
        states: states.to_vec(),
        timeout,
        json: false,
    };
    let (mut state, mut detail) = (String::from("unknown"), String::new());
    let matched = wait_matched(observe(mux, &opts, end, &mut state, &mut detail), end)?;
    Ok(Seen { state, matched })
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<u8> {
    let start = Instant::now();
    let opts = parse(args)?;
    let end = start
        .checked_add(opts.timeout)
        .ok_or_else(|| invalid("timeout out of range"))?;
    let mut state = String::from("unknown");
    let mut detail = String::new();
    let matched = wait_matched(observe(mux, &opts, end, &mut state, &mut detail), end)?;
    if opts.json {
        println!(
            "{}",
            serde_json::json!({"id":opts.id,"state":state,"detail":detail,"matched":matched,
            "timed_out":!matched,"elapsed_ms":start.elapsed().as_millis()})
        );
    } else {
        let shown = crate::i18n::shown(&state, crate::i18n::is_permission(&state, &detail));
        let label =
            crate::i18n::pane_label(shown, crate::i18n::Lang::from_env(), 13).unwrap_or(&state);
        if matched {
            println!("{} {label}", opts.id);
        } else if detail.is_empty() {
            eprintln!("{} timed out (last observation: {label})", opts.id);
        } else {
            eprintln!(
                "{} timed out (last observation: {label}, {detail})",
                opts.id
            );
        }
    }
    Ok(if matched { 0 } else { 124 })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A classified pane as `observe` sees it. `detail` is display text.
    fn seen(state: &str, detail: &str, read_status: ReadStatus) -> Pane {
        Pane {
            activity: Default::default(),
            attention: false,
            id: "%1".into(),
            name: String::new(),
            window: String::new(),
            agent: Some("codex".into()),
            kind: crate::mux::Kind::Agent,
            state: state.into(),
            detail: detail.into(),
            active: false,
            task: String::new(),
            lane: String::new(),
            report: None,
            read_status,
        }
    }
    #[test]
    fn a_failed_capture_never_satisfies_a_wait() {
        // #60: `--until unknown` must not exit 0 because the capture failed.
        // #65: the typed status marks the failed read, whatever the detail says.
        for detail in ["snapshot unavailable", "hidden-detail", ""] {
            let failed = seen("unknown", detail, ReadStatus::Unavailable);
            assert!(!satisfied(&["unknown"], &failed), "{detail:?}");
            assert!(!satisfied(&["idle", "unknown"], &failed), "{detail:?}");
        }
        // Other unknown readings still match an explicit request.
        let ok = |state: &str, detail: &str| seen(state, detail, ReadStatus::Ok);
        assert!(satisfied(
            &["unknown"],
            &ok("unknown", "unrecognized process")
        ));
        assert!(satisfied(&["unknown"], &ok("unknown", "pane in mode")));
        assert!(satisfied(&["idle"], &ok("idle", "prompt")));
        assert!(!satisfied(&["idle"], &ok("working", "spinner")));
    }
    #[test]
    fn detail_text_alone_does_not_mark_a_read_as_failed() {
        // #65: before the fix this display text alone kept `--until unknown` from matching.
        let row = seen("unknown", "snapshot unavailable", ReadStatus::Ok);
        assert!(satisfied(&["unknown"], &row));
        assert!(!satisfied(&["idle"], &row));
    }
    #[test]
    fn explicit_modes_are_distinct_and_legacy_working_is_unchanged() {
        use super::super::home::activity::WorkMode;
        let mut pane = seen("working", "busy", ReadStatus::Ok);
        assert!(!satisfied(&["background", "waiting"], &pane));
        for (mode, expected) in [
            (WorkMode::Background, "background"),
            (WorkMode::Waiting, "waiting"),
        ] {
            pane.activity.work_mode = Some(mode);
            assert!(satisfied(&[expected], &pane));
            assert_eq!(observed_state(&["working"], &pane), "working");
            assert_eq!(observed_state(&["background", "waiting"], &pane), expected);
            assert!(satisfied(&["working"], &pane));
        }
        pane.read_status = ReadStatus::Unavailable;
        assert!(!satisfied(&["waiting"], &pane));
    }
    #[test]
    fn flags_have_one_unambiguous_meaning() {
        let opts = parse(&[
            "%0",
            "--json",
            "--timeout-ms",
            "7",
            "--until",
            "blocked,done",
        ])
        .unwrap();
        assert_eq!(opts.timeout, Duration::from_millis(7));
        assert_eq!(opts.states, ["blocked", "done"]);
        assert!(opts.json);
        assert!(parse(&["%2", "--until", "unknown"]).is_ok());
        for args in [
            "%1",
            "1 --until idle",
            "%01 --until idle",
            "%+2 --until idle",
            "%2 --until invalid",
            "%2 --until idle,",
            "%2 --until idle,idle",
            "%2 --until idle --until done",
            "%2 --until down --json --json",
            "%2 --until down --timeout-ms -1",
            "%2 --until down --timeout-ms 1 --timeout-ms 2",
            "%2 --until done --focus",
        ] {
            assert!(
                parse(&args.split_ascii_whitespace().collect::<Vec<_>>()).is_err(),
                "{args}"
            );
        }
    }
    #[test]
    fn identity_excludes_output_but_rejects_pid_reuse_and_session_changes() {
        let pin = || Identity {
            server: "42:12:34".into(),
            session: "$1".into(),
            window: "@1".into(),
            pid: 42,
            started: Some(1),
            dead: false,
        };
        assert!(pin().accepts(&pin()));
        assert!(!pin().accepts(&Identity {
            started: Some(2),
            ..pin()
        }));
        assert!(!pin().accepts(&Identity {
            session: "$2".into(),
            ..pin()
        }));
        assert!(!pin().accepts(&Identity {
            server: "42:13:34".into(),
            ..pin()
        }));
        let exited = Identity {
            pid: 0,
            dead: true,
            started: None,
            ..pin()
        };
        assert!(pin().accepts(&exited));
        assert!(!exited.accepts(&pin()));
        assert!(target("one\ntwo", "%1").is_err());
        assert!(target("", "%1").is_err());
    }
    #[test]
    fn only_the_user_deadline_is_a_wait_timeout() {
        let timeout = || io::Error::new(io::ErrorKind::TimedOut, "tmux client timed out");
        let later = Instant::now() + Duration::from_secs(30);
        let error = wait_matched(Err(timeout()), later).unwrap_err();
        assert_eq!(error.to_string(), "tmux client timed out");
        assert!(!wait_matched(Err(timeout()), Instant::now()).unwrap());
        assert!(wait_matched(Err(io::ErrorKind::NotFound.into()), Instant::now()).is_err());
    }

    #[test]
    fn expired_budget_never_starts_a_client() {
        assert_eq!(
            remaining(Instant::now()).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }
}
