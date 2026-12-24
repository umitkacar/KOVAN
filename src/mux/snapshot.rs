//! `kovan snapshot`: identity, state, reason and read time of every pane, from one pass.
//!
//! `list` has the state without the server, `machine-inventory` the identity without the reason.
//! A client that joined the two would join two moments, so this read carries both.
use super::{
    home::activity::{Feed, WorkMode},
    hook,
    inbox::clean,
    join, lifecycle,
    machines::Operator,
    Kind, Mux,
};
use crate::{detect::launcher, observe::hook::Record};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    io::{self, Write},
    time::Duration,
};

mod follow;
pub(super) mod views;

const VERSION: u8 = 1;
const IDENTITY: &str = "#{pid} #{start_time} #{session_id} #{window_id} #{pane_id} #{pane_pid}";

/// Ask systemd to derive a KOVAN-only value. Never read the machine ID
/// ourselves, use an unscoped fallback, or expose the helper's diagnostics.
#[cfg(target_os = "linux")]
fn host_id() -> Option<String> {
    use std::process::{Command, Stdio};
    use wait_timeout::ChildExt;

    let mut child = Command::new("/usr/bin/systemd-id128")
        .args([
            "--app-specific=04d65a48851b49bc8ed90017ef1858a4",
            "machine-id",
        ])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    match child.wait_timeout(Duration::from_millis(250)) {
        Ok(Some(status)) if status.success() => {}
        Ok(Some(_)) => return None,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    }
    read_host_id(child.stdout.take()?)
}

#[cfg(target_os = "linux")]
fn read_host_id(pipe: impl io::Read + std::os::fd::AsFd) -> Option<String> {
    use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
    use std::io::Read;
    // The helper exited, but a descendant may still hold stdout open.
    // Without EOF even a valid line may be followed by more output.
    let flags = fcntl_getfl(&pipe).ok()?;
    fcntl_setfl(&pipe, flags | OFlags::NONBLOCK).ok()?;
    let mut output = String::new();
    pipe.take(34).read_to_string(&mut output).ok()?;
    let id = output.strip_suffix('\n')?;
    (id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then(|| id.to_owned())
}

#[cfg(not(target_os = "linux"))]
fn host_id() -> Option<String> {
    None
}

/// The same six numbers, under the same names, as the pin of `machines --json`.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    server: u32,
    started: u64,
    session: u32,
    window: u32,
    pane: u32,
    /// 0 only in a pane that is down.
    pid: u32,
}

impl Pin {
    fn session(&self) -> Session {
        (self.server, self.started, self.session)
    }

    fn parse(row: &str) -> io::Result<Self> {
        let bad = || io::Error::other("invalid pane identity");
        let fields: Vec<&str> = row.split(' ').collect();
        let &[server, started, session, window, pane, pid] = fields.as_slice() else {
            return Err(bad());
        };
        let id = |value: &str, mark: char| {
            value
                .strip_prefix(mark)
                .and_then(|n| n.parse::<u32>().ok())
                .ok_or_else(bad)
        };
        let pin = Self {
            server: server.parse().map_err(|_| bad())?,
            started: started.parse().map_err(|_| bad())?,
            session: id(session, '$')?,
            window: id(window, '@')?,
            pane: id(pane, '%')?,
            // tmux has no number for a pane whose process ended and that was kept open.
            pid: if pid.is_empty() {
                0
            } else {
                pid.parse().map_err(|_| bad())?
            },
        };
        if pin.server == 0 || pin.started == 0 {
            return Err(bad());
        }
        Ok(pin)
    }
}

/// The agent, or the foreground job when no agent is recognised. A pane process is often a shell
/// that outlives its agents, so the pin alone does not see that another one was started.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
struct Process {
    pid: u32,
    /// A number of the system: clock ticks since boot, or microseconds on macOS. Only for comparison.
    started: u64,
}

fn process(pin: &Pin) -> Option<Process> {
    launcher::subject(pin.pid).map(|(pid, started)| Process { pid, started })
}

/// Display text, only on request: people and programs put anything into it.
#[derive(Debug, Serialize)]
struct Names {
    session: String,
    window: String,
    name: String,
}

/// No task title, report text, command or screen line: those can hold a prompt.
#[derive(Debug, Serialize)]
struct Row {
    pin: Pin,
    process: Option<Process>,
    /// When the pass that read this row began.
    captured_ms: u64,
    /// The oldest evidence the state rests on. Before `captured_ms` for a report or a job count.
    evidence_ms: u64,
    #[serde(flatten)]
    names: Option<Names>,
    agent: Option<String>,
    kind: Kind,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_mode: Option<WorkMode>,
    pane_state: String,
    state_source: &'static str,
    state_reason: String,
    active: bool,
    synchronized: bool,
    /// The last output of this pane, as tmux knows it: in whole seconds. Absent before the first one,
    /// and where the server is a tmux that does not know it.
    #[serde(skip_serializing_if = "Option::is_none")]
    printed_ms: Option<u64>,
    /// Each fact with its witness. Only where the agent's own hooks have recorded something.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    signals: Vec<join::Signal>,
}

/// The text after the pin is `WINDOW PRINTED RECORD`: two times in seconds and the record of the
/// agent's hooks. The time of the window also moves with its other panes and when it is selected.
///
/// This is the second word. An output after the start of the pass is not told: a time cut down to it
/// would lie before the output, and would move at the next pass although nothing was printed.
fn printed(text: &str, captured_ms: u64) -> Option<u64> {
    let seconds: u64 = text.split(' ').nth(1)?.parse().ok()?;
    Some(seconds.saturating_mul(1000)).filter(|ms| (1..=captured_ms).contains(ms))
}

/// The first word and the record.
fn witness(text: &str, process: Option<Process>, reading: join::Reading) -> Option<(u64, Record)> {
    let (window_s, rest) = text.split_once(' ')?;
    let (_, record) = rest.split_once(' ')?;
    let record = Record::parse(record)?;
    let process = process?;
    (record.process == (process.pid, process.started) && reading.accepts(&record))
        .then_some((window_s.parse().unwrap_or(u64::MAX), record))
}

#[derive(Debug, Serialize)]
struct Snapshot {
    version: u8,
    /// Of `--follow`: the number of the request that this answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    request: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    captured_ms: u64,
    finished_ms: u64,
    /// Panes that ended or changed their identity during the pass, or have no process number.
    /// They are not in `panes`.
    skipped: usize,
    /// Only the sessions of an operator grant were read. The others are not counted anywhere.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    limited: bool,
    panes: Vec<Row>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clients: Option<Vec<Client>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    views: Option<Vec<views::View>>,
    /// The flags of `machine-join` for an own view here. Only with `--views`.
    #[serde(skip_serializing_if = "Option::is_none")]
    own_view: Option<&'static [&'static str]>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Client {
    client_pid: u32,
    created_s: u64,
    pin: Pin,
}

// Never use a tty path, title, window label or pane number alone to identify a view.
type Clients = BTreeMap<u32, Client>;

fn parse_clients(raw: &str) -> io::Result<Clients> {
    let mut clients = Clients::new();
    for line in raw.lines() {
        let bad = || io::Error::other("invalid client identity");
        let mut fields = line.splitn(3, ' ');
        let client_pid = fields
            .next()
            .ok_or_else(bad)?
            .parse::<u32>()
            .map_err(|_| bad())?;
        let created_s = fields
            .next()
            .ok_or_else(bad)?
            .parse::<u64>()
            .map_err(|_| bad())?;
        let pin = Pin::parse(fields.next().ok_or_else(bad)?)?;
        let client = Client {
            client_pid,
            created_s,
            pin,
        };
        if client_pid == 0 || created_s == 0 || clients.insert(client_pid, client).is_some() {
            return Err(bad());
        }
    }
    Ok(clients)
}

fn read_clients(mux: &Mux, grant: Option<&Operator>) -> io::Result<Clients> {
    let format = scoped("#{client_pid} #{client_created} ", IDENTITY);
    let raw = mux.query(&["-N", "list-clients", "-F", &format])?;
    parse_clients(&in_scope(&raw, grant)?.join("\n"))
}

/// A session of one server: its process, its start and the number of the session.
type Session = (u32, u64, u32);

/// The sessions that have a granted name right now.
fn sessions(mux: &Mux, grant: &Operator) -> io::Result<HashSet<Session>> {
    let format = scoped("", "#{pid} #{start_time} #{s/^.//:session_id}");
    let raw = mux.query(&["-N", "list-sessions", "-F", &format])?;
    in_scope(&raw, Some(grant))?
        .into_iter()
        .map(|line| {
            let mut fields = line.split(' ');
            let session = (|| {
                Some((
                    fields.next()?.parse().ok()?,
                    fields.next()?.parse().ok()?,
                    fields.next()?.parse().ok()?,
                ))
            })();
            session.ok_or_else(|| io::Error::other("invalid session identity"))
        })
        .collect()
}

/// Every look at the server carries the socket and the name of the session in the same line. A session
/// can get another name between two looks, so an answer of one look says nothing about another one.
fn scoped(before: &str, identity: &str) -> String {
    format!("{before}{identity}\t#{{socket_path}}\t#{{session_name}}")
}

/// The lines of the granted sessions, without the two.
fn in_scope<'a>(raw: &'a str, grant: Option<&Operator>) -> io::Result<Vec<&'a str>> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let mut fields = line.splitn(3, '\t');
        let mut field = || {
            fields
                .next()
                .ok_or_else(|| io::Error::other("invalid pane identity"))
        };
        let (sample, socket, session) = (field()?, field()?, field()?);
        if granted(grant, socket, session)? {
            lines.push(sample);
        }
    }
    Ok(lines)
}

fn stable_clients(before: Clients, after: Clients, panes: &[Row]) -> Vec<Client> {
    let known: HashSet<_> = panes.iter().map(|p| &p.pin).collect();
    before
        .into_values()
        .filter(|client| {
            after.get(&client.client_pid) == Some(client) && known.contains(&client.pin)
        })
        .collect()
}

/// `counted` is the time in seconds of the activity file, when a count from it was used.
fn evidence(report: &str, counted: Option<u64>, captured_ms: u64) -> u64 {
    let reported = lifecycle::fresh(report, captured_ms)
        .and_then(|_| report.split('/').next()?.parse::<u64>().ok());
    let counted = counted.map(|seconds| seconds.saturating_mul(1000));
    [reported, counted]
        .into_iter()
        .flatten()
        .fold(captured_ms, u64::min)
}

/// Keep the rows whose identity is still there after the screens were read. The state of a pane
/// that was replaced in between belongs to neither the old process nor the new one.
fn settle(
    rows: Vec<Row>,
    after: &HashSet<(Pin, bool)>,
    process: impl Fn(&Pin) -> Option<Process>,
) -> (Vec<Row>, usize) {
    let before = rows.len();
    let kept: Vec<Row> = rows
        .into_iter()
        .filter(|row| {
            (row.pin.pid != 0 || row.state == "down")
                && after.contains(&(row.pin.clone(), row.synchronized))
                && process(&row.pin) == row.process
        })
        .collect();
    let skipped = before - kept.len();
    (kept, skipped)
}

fn pane_sample(raw: &str) -> io::Result<(Pin, bool)> {
    let bad = || io::Error::other("invalid pane synchronization flag");
    let (flag, identity) = raw.split_once(' ').ok_or_else(bad)?;
    let sync = match flag {
        "0" => false,
        "1" => true,
        _ => return Err(bad()),
    };
    Ok((Pin::parse(identity)?, sync))
}

/// Whether a row belongs to the answer. A grant is for one server, so another one is an error and not
/// an empty answer.
fn granted(grant: Option<&Operator>, socket: &str, session: &str) -> io::Result<bool> {
    let Some(grant) = grant else {
        return Ok(true);
    };
    if !grant.is_for(socket) {
        return Err(io::Error::other("The operator grant is for another server"));
    }
    Ok(grant.lists(socket, session))
}

fn read(
    mux: &Mux,
    host: Option<String>,
    names: bool,
    clients: bool,
    views: bool,
    grant: Option<&Operator>,
) -> io::Result<Snapshot> {
    let captured_ms = lifecycle::now();
    let own_view = views.then_some(super::machines::OWN_VIEW);
    // The first and the last look are for the grant alone. What was not granted at one of them is in no
    // member, whatever name the session had in between.
    let first = grant.map(|g| sessions(mux, g)).transpose()?;
    // An unavailable view ledger must withhold all correlations, even if
    // only the second sample fails. Pane observation remains independent.
    let initial = views.then(views::sample).and_then(Result::ok);
    let clients_before = (clients || initial.is_some())
        .then(|| read_clients(mux, grant))
        .transpose()?;
    let identity = format!("#{{pane_synchronized}} {IDENTITY}");
    let format = format!(
        "{identity} #{{window_activity}} #{{pane_last_output_time}} #{{s/[\x01-\x1f\x7f]/ /:{}}}\t{}",
        hook::OPTION,
        super::PANE_FORMAT
    );
    let raw = mux.query(&["-N", "list-panes", "-a", "-F", &format])?;
    let reading = join::Reading {
        captured_ms,
        wall_ms: lifecycle::now(),
        boot_ms: hook::since_boot(),
    };
    let mut feed = Feed::load();
    let (mut entries, mut wanted) = (Vec::new(), Vec::new());
    for (prefix, entry) in super::parse_rows(&raw, true)? {
        // Before anything of the pane is read.
        if !granted(grant, entry.socket_path, entry.session_name)? {
            continue;
        }
        let (identity, rest) = prefix
            .match_indices(' ')
            .nth(6)
            .map(|(at, _)| (&prefix[..at], &prefix[at + 1..]))
            .ok_or_else(|| io::Error::other("invalid pane identity"))?;
        let (pin, synchronized) = pane_sample(identity)?;
        if !first.as_ref().is_none_or(|s| s.contains(&pin.session())) {
            continue;
        }
        // Before the screens are read. `settle` compares it with the process behind them.
        let process = process(&pin);
        let known = super::Known::of(&entry, captured_ms);
        let screen = known.screen(&entry).map(|one| {
            wanted.push(one);
            wanted.len() - 1
        });
        entries.push((entry, rest, pin, synchronized, process, known, screen));
    }
    let timeout = Duration::from_secs(2);
    let mut screens = mux.screens(&wanted, timeout);
    let mut rows = Vec::new();
    for (entry, rest, pin, synchronized, process, known, screen) in entries {
        feed.drop_before(pin.started);
        let pane = match (&mut screens, screen) {
            (Some(screens), Some(n)) => mux.classify(&entry, &known, &feed, || screens[n].take()),
            _ => mux.classify_entry(&entry, captured_ms, timeout, &feed),
        };
        let counted = pane
            .activity
            .activity_observed_at
            .filter(|_| pane.activity.activity_status == "fresh");
        let mut state = pane.state;
        let mut work_mode = pane.activity.work_mode;
        let mut state_source = pane.activity.state_source;
        let mut state_reason = clean(&pane.activity.state_reason);
        let mut signals = Vec::new();
        let mut evidence_ms = evidence(entry.report, counted, captured_ms);
        if let Some((window_s, record)) = witness(rest, process, reading) {
            let screen = join::Screen {
                state: &state,
                mode: work_mode,
                // tmux gives whole seconds, and other panes were read since it did.
                still_ms: captured_ms
                    .saturating_sub(window_s.saturating_add(1).saturating_mul(1000)),
            };
            signals = join::signals(screen, &record, reading, || {
                hook::children(record.process.0)
            });
            let verdict = join::join(screen, &record, reading, || hook::below(record.process.0));
            if let Some(verdict) = verdict {
                state = verdict.state.into();
                work_mode = verdict.mode;
                state_source = "hook";
                state_reason = verdict.reason.into();
                evidence_ms = reading.wall(verdict.at_ms);
            }
        }
        let names = names.then(|| Names {
            session: clean(entry.session_name),
            window: clean(&pane.window),
            // Not `pane.name`: without an agent or a label that is the running command.
            name: match (&pane.agent, entry.label) {
                (Some(agent), "") => format!("{agent} {}", entry.id),
                (None, "") => format!("pane {}", entry.id),
                (_, label) => clean(label),
            },
        });
        rows.push(Row {
            pin,
            process,
            captured_ms,
            evidence_ms,
            names,
            agent: pane.agent,
            kind: pane.kind,
            state,
            work_mode,
            pane_state: pane.activity.pane_state,
            state_source,
            state_reason,
            active: pane.active,
            synchronized,
            printed_ms: printed(rest, captured_ms),
            signals,
        });
    }
    let raw = mux.query(&["-N", "list-panes", "-a", "-F", &scoped("", &identity)])?;
    let after = in_scope(&raw, grant)?
        .into_iter()
        .map(pane_sample)
        .collect::<io::Result<HashSet<_>>>()?;
    let (mut panes, mut skipped) = settle(rows, &after, process);
    let mut stable = match clients_before {
        Some(before) => Some(stable_clients(before, read_clients(mux, grant)?, &panes)),
        None => None,
    };
    let leases = initial.and_then(|before| Some((before, views::sample().ok()?)));
    if let Some(last) = grant.map(|g| sessions(mux, g)).transpose()? {
        let seen = panes.len();
        panes.retain(|row| last.contains(&row.pin.session()));
        skipped += seen - panes.len();
        if let Some(clients) = &mut stable {
            clients.retain(|client| last.contains(&client.pin.session()));
        }
    }
    let views = leases.map(|(before, after)| {
        views::settle(
            before,
            &after,
            stable.as_deref().unwrap_or_default(),
            &panes,
        )
    });
    Ok(Snapshot {
        version: VERSION,
        request: None,
        host,
        captured_ms,
        finished_ms: lifecycle::now(),
        skipped,
        limited: grant.is_some(),
        panes,
        clients: stable.filter(|_| clients),
        views,
        own_view,
    })
}

pub(super) fn run(mux: &Mux, flags: &[&str]) -> io::Result<()> {
    let mut seen = HashSet::new();
    for &flag in flags {
        if !matches!(
            flag,
            "--json" | "--names" | "--clients" | "--views" | "--operator" | "--follow"
        ) || !seen.insert(flag)
        {
            return Err(io::Error::other(
                "use kovan snapshot [--json] [--names] [--clients] [--views] [--operator] [--follow]",
            ));
        }
    }
    if seen.contains("--follow") {
        let asked = ["--names", "--clients", "--views", "--operator"];
        return follow::run(mux, asked.map(|flag| seen.contains(flag)));
    }
    // Without a readable grant there is no answer, and no narrower one either.
    let grant = seen
        .contains("--operator")
        .then(Operator::load_labels)
        .transpose()?;
    // The document is complete before its first byte is written: a failure prints no JSON.
    let mut text = serde_json::to_vec(&read(
        mux,
        host_id(),
        seen.contains("--names"),
        seen.contains("--clients"),
        seen.contains("--views"),
        grant.as_ref(),
    )?)?;
    text.push(b'\n');
    io::stdout().lock().write_all(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn host_hint_requires_one_complete_line() {
        let id = "0123456789abcdef0123456789abcdef";
        for (data, expected) in [
            (format!("{id}\n"), Some(id)),
            (id.to_owned(), None),
            (format!("{id}\nx"), None),
            (format!("{id}\n{id}\n"), None),
        ] {
            let (reader, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
            writer.write_all(data.as_bytes()).unwrap();
            // Model a descriptor inherited by another test's child before exec.
            let _inherited = writer.try_clone().unwrap();
            // Signal EOF on the stream even while the duplicate stays open.
            writer.shutdown(std::net::Shutdown::Write).unwrap();
            assert_eq!(read_host_id(reader).as_deref(), expected);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn host_hint_does_not_wait_for_an_inherited_writer() {
        use std::sync::mpsc;
        let (reader, writer) = io::pipe().unwrap();
        let status = std::process::Command::new("/bin/echo")
            .arg("0123456789abcdef0123456789abcdef")
            .stdout(writer.try_clone().unwrap())
            .status()
            .unwrap();
        assert!(status.success());

        // Retain a duplicate writer until after the read must have returned.
        // A blocking implementation gets EOF only after the test times out.
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || tx.send(read_host_id(reader)).unwrap());
        let result = rx.recv_timeout(Duration::from_secs(1));
        drop(writer);
        handle.join().unwrap();
        assert_eq!(result.expect("waited for the remaining writer"), None);
    }

    fn identities(raw: &str) -> io::Result<HashSet<(Pin, bool)>> {
        raw.lines()
            .map(|s| pane_sample(&format!("0 {s}")))
            .collect()
    }

    const AGENT: Option<Process> = Some(Process {
        pid: 600,
        started: 70,
    });

    pub(super) fn row(identity: &str) -> Row {
        Row {
            pin: Pin::parse(identity).unwrap(),
            process: AGENT,
            captured_ms: 5,
            evidence_ms: 5,
            names: None,
            agent: Some("codex".into()),
            kind: Kind::Agent,
            state: "working".into(),
            work_mode: None,
            pane_state: "working".into(),
            state_source: "pane",
            state_reason: "osc_title_working".into(),
            active: true,
            synchronized: false,
            printed_ms: None,
            signals: Vec::new(),
        }
    }

    #[test]
    fn a_state_never_moves_to_another_life_of_the_same_pane_id() {
        let seen = "10 1700000000 $0 @0 %0 500";
        for (case, after, kept) in [
            ("unchanged", seen, 1),
            ("another server", "11 1700000000 $0 @0 %0 500", 0),
            ("the server was restarted", "10 1700000009 $0 @0 %0 500", 0),
            (
                "another process in the pane",
                "10 1700000000 $0 @0 %0 501",
                0,
            ),
            (
                "the pane moved to another window",
                "10 1700000000 $0 @4 %0 500",
                0,
            ),
            ("the pane is gone", "10 1700000000 $0 @0 %1 500", 0),
        ] {
            let (rows, skipped) = settle(vec![row(seen)], &identities(after).unwrap(), |_| AGENT);
            assert_eq!((rows.len(), skipped), (kept, 1 - kept), "{case}");
        }
        // Without a process number two lives cannot be told apart.
        let none = "10 1700000000 $0 @0 %0 0";
        assert_eq!(
            settle(vec![row(none)], &identities(none).unwrap(), |_| AGENT).1,
            1
        );
        // A pane that is down has none, and stays in the list.
        let kept_open = "10 1700000000 $0 @0 %0 ";
        let mut down = row(kept_open);
        assert_eq!(down.pin.pid, 0);
        down.state = "down".into();
        let after = identities(kept_open).unwrap();
        assert_eq!(settle(vec![down], &after, |_| AGENT).1, 0);
    }

    #[test]
    fn another_agent_from_the_same_shell_is_another_subject() {
        let seen = "10 1700000000 $0 @0 %0 500";
        let after = identities(seen).unwrap();
        for (case, now) in [
            (
                "another process",
                Some(Process {
                    pid: 601,
                    started: 90,
                }),
            ),
            (
                "the number was given out again",
                Some(Process {
                    pid: 600,
                    started: 90,
                }),
            ),
            ("no longer known", None),
        ] {
            assert_eq!(settle(vec![row(seen)], &after, |_| now).1, 1, "{case}");
        }
    }

    #[test]
    fn evidence_is_as_old_as_its_oldest_source() {
        assert_eq!(evidence("", None, 100_000), 100_000);
        assert_eq!(evidence("80000/codex/idle", None, 100_000), 80_000);
        // An expired report decides nothing.
        assert_eq!(evidence("60000/codex/idle", None, 100_000), 100_000);
        assert_eq!(evidence("", Some(90), 100_000), 90_000);
        assert_eq!(evidence("80000/codex/idle", Some(90), 100_000), 80_000);
    }

    #[test]
    fn an_incomplete_identity_is_an_error() {
        for bad in [
            "",
            "10 1700000000 $0 @0 %0",
            "10 1700000000 $0 @0 %0 500 9",
            "0 1700000000 $0 @0 %0 500",
            "10 0 $0 @0 %0 500",
            "10 1700000000 0 @0 %0 500",
            "10 1700000000 $0 %0 @0 500",
            "10 1700000000 $0 @0 %x 500",
        ] {
            assert!(Pin::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn clients_must_match_both_samples_and_the_returned_panes() {
        let panes = vec![row("10 1700000000 $0 @0 %0 500")];
        let text = "601 1700000001 10 1700000000 $0 @0 %0 500";
        let before = || parse_clients(text).unwrap();
        let kept = stable_clients(before(), before(), &panes);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].pin, panes[0].pin);
        assert!(stable_clients(before(), before(), &[]).is_empty());
        assert!(stable_clients(before(), Clients::new(), &panes).is_empty());
        for changed in [
            text.replace("1700000001", "1700000002"),
            text.replace("@0 %0", "@1 %1"),
            text.replace("10 1700000000", "11 1700000000"),
            text.replace("500", "501"),
        ] {
            assert!(stable_clients(before(), parse_clients(&changed).unwrap(), &panes).is_empty());
        }
        for bad in ["", "0", "client"] {
            assert!(parse_clients(&text.replacen("601", bad, 1)).is_err());
        }
        assert!(parse_clients(&format!("{text}\n{text}")).is_err());
    }

    #[test]
    fn a_grant_is_for_one_server_and_names_its_sessions() {
        let grant: Operator =
            toml::from_str("socket='/a/s'\nkeyboard=false\nsessions=['one','two']").unwrap();
        for (session, listed) in [("one", true), ("two", true), ("on", false), ("one ", false)] {
            assert_eq!(granted(Some(&grant), "/a/s", session).unwrap(), listed);
        }
        assert!(granted(Some(&grant), "/a/t", "one").is_err());
        assert!(granted(None, "/a/t", "any").unwrap());

        let raw = "1 a\t/a/s\tone\n2 b\t/a/s\tother\n3 c\t/a/s\ttwo";
        assert_eq!(in_scope(raw, Some(&grant)).unwrap(), ["1 a", "3 c"]);
        assert_eq!(in_scope(raw, None).unwrap(), ["1 a", "2 b", "3 c"]);
        assert!(in_scope("1 a\t/a/t\tone", Some(&grant)).is_err());
        assert!(in_scope("1 a", None).is_err());
    }

    #[test]
    fn the_last_output_is_read_with_or_without_a_record() {
        for (text, expected) in [
            ("9 7 2/5/claude", Some(7_000)),
            ("9 7 ", Some(7_000)),
            ("9 50 ", Some(50_000)),
            // The pass began at 50.813 s, and the pane printed in the second after that.
            ("9 51 ", None),
            ("9 9999 ", None),
            ("9 0 ", None),
            // Before the first output, and an older tmux.
            ("9  2/5/claude", None),
            ("9  ", None),
            ("9 x ", None),
            ("9", None),
        ] {
            assert_eq!(printed(text, 50_813), expected, "{text:?}");
        }
    }

    #[test]
    fn synchronization_must_be_known_and_stable() {
        let identity = "10 1700000000 $0 @0 %0 500";
        let on = pane_sample(&format!("1 {identity}")).unwrap();
        assert!(on.1);
        let after = HashSet::from([on]);
        assert_eq!(settle(vec![row(identity)], &after, |_| AGENT).1, 1);
        let mut synced = row(identity);
        synced.synchronized = true;
        assert_eq!(settle(vec![synced], &after, |_| AGENT).1, 0);
        for flag in ["", "?", "2", "off"] {
            assert!(pane_sample(&format!("{flag} {identity}")).is_err());
        }
    }

    #[test]
    fn the_document_has_a_version_a_time_and_no_free_text() {
        let value = serde_json::to_value(Snapshot {
            version: VERSION,
            request: None,
            host: None,
            captured_ms: 5,
            finished_ms: 6,
            skipped: 0,
            clients: None,
            limited: false,
            views: None,
            own_view: None,
            panes: vec![row("10 1700000000 $0 @0 %0 500")],
        })
        .unwrap();
        assert_eq!(value["version"], 1);
        assert!(value.get("host").is_none());
        let pane = value["panes"][0].as_object().unwrap();
        assert_eq!(
            pane["pin"],
            serde_json::json!({"server": 10, "started": 1_700_000_000_u64, "session": 0,
                               "window": 0, "pane": 0, "pid": 500})
        );
        let mut keys: Vec<&str> = pane.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "active",
                "agent",
                "captured_ms",
                "evidence_ms",
                "kind",
                "pane_state",
                "pin",
                "process",
                "state",
                "state_reason",
                "state_source",
                "synchronized"
            ]
        );
    }
}
