//! Only explicit task metadata is persisted. No agent transcripts or input.
use super::{lifecycle, parse_inventory, valid_id, DirLock, Mux};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct Pending {
    pub id: String,
    pub session: String,
    pub from: String,
    pub to: String,
    pub task: String,
    pub note: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Target {
    server: String,
    session_id: String,
    window: String,
    pid: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum State {
    Pending,
    Assigning,
    Accepted,
    Cancelled,
    Restored,
}

impl State {
    fn label(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Assigning => "assigning",
            Self::Accepted => "accepted",
            Self::Cancelled => "cancelled",
            Self::Restored => "restored",
        }
    }
}
const DEFAULT_EXPIRE_HOURS: u64 = 72;

/// Hours after which an open handoff expires: KOVAN_HANDOFF_EXPIRE_HOURS, 1 to 8760, else 72.
fn expire_hours(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|h| (1..=24 * 365).contains(h))
        .unwrap_or(DEFAULT_EXPIRE_HOURS)
}

fn expire_after_ms() -> u64 {
    expire_hours(env::var("KOVAN_HANDOFF_EXPIRE_HOURS").ok().as_deref()) * 3_600_000
}

fn expired(r: &Record, now: u64, limit: u64) -> bool {
    now.saturating_sub(r.created) >= limit
}

/// Whether a record still holds its destination pane: a Pending handoff until it expires, an
/// Assigning one (a task write may be in flight) until it is cancelled or accepted.
fn holds(r: &Record, now: u64, limit: u64) -> bool {
    match r.state {
        State::Pending => !expired(r, now, limit),
        State::Assigning => true,
        _ => false,
    }
}

/// The state a reader should see: an open record past the limit reads "expired".
fn shown_state(r: &Record, now: u64, limit: u64) -> &'static str {
    if matches!(r.state, State::Pending | State::Assigning) && expired(r, now, limit) {
        "expired"
    } else {
        r.state.label()
    }
}

/// The journal is shared by every tmux server of this user, so a record of another server is
/// orphaned only when that server's process is gone ("pid:start_time"; kill(pid, 0) = ESRCH).
fn server_gone(server: &str) -> bool {
    server
        .split(':')
        .next()
        .and_then(|p| p.parse::<i32>().ok())
        .and_then(rustix::process::Pid::from_raw)
        .is_some_and(|pid| rustix::process::test_kill_process(pid) == Err(rustix::io::Errno::SRCH))
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Record {
    #[serde(flatten)]
    item: Pending,
    stage: String,
    state: State,
    created: u64,
    updated: u64,
    target: Target,
    parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transfer: Option<super::machines::Proposal>,
}

pub(super) fn directory() -> io::Result<PathBuf> {
    let root = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/state"))
        })
        .ok_or_else(|| io::Error::other("set HOME or XDG_STATE_HOME"))?;
    Ok(root.join("kovan"))
}

fn read(dir: &Path) -> io::Result<Vec<Record>> {
    read_at(dir, super::machines::PROTOCOL)
}

/// `read` for a build whose transfer protocol is `current`; stored transfers are checked against
/// their own version, so a protocol bump does not lock every journal command (#62).
fn read_at(dir: &Path, current: u8) -> io::Result<Vec<Record>> {
    let file = dir.join("handoffs.json");
    for (path, is_dir) in [(dir, true), (file.as_path(), false)] {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e),
            Ok(m)
                if (if is_dir { m.is_dir() } else { m.is_file() })
                    && m.permissions().mode() & 0o077 == 0 => {}
            _ => {
                return Err(io::Error::other(
                    "handoff storage must be private and link-free",
                ))
            }
        }
    }
    let rows: Vec<Record> = serde_json::from_reader(File::open(file)?)?;
    for r in &rows {
        if let Some(t) = &r.transfer {
            t.validate_stored_at(current)?;
        }
        if !valid_id(&r.item.to, '%')
            || !valid_id(&r.item.from, '%')
            || !valid_id(&r.item.id, 'h')
            || !printable(&r.item.task, 120)
            || !printable(&r.item.note, 1000)
            || !printable(&r.item.session, 256)
            || !stage(&r.stage)
        {
            return Err(io::Error::other("invalid handoff record"));
        }
    }
    Ok(rows)
}

/// Write a private temporary file in `dir` and rename it over `name`. If writing,
/// syncing or renaming fails, the temporary file is removed before the error is
/// returned, so a failed save leaves nothing behind (#64).
pub(super) fn replace_file(
    dir: &Path,
    temp_name: &str,
    name: &str,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let temp = dir.join(temp_name);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = write(&mut f)
        .and_then(|()| f.sync_all())
        .and_then(|()| fs::rename(&temp, dir.join(name)));
    if result.is_err() {
        drop(f);
        let _ = fs::remove_file(&temp);
    }
    result
}

// Serialize mutations on the directory, which survives atomic file replacement.
fn save(dir: &Path, lock: &File, rows: &[Record]) -> io::Result<()> {
    let temp = format!(".handoffs-{}-{}", std::process::id(), lifecycle::now());
    replace_file(dir, &temp, "handoffs.json", |f| {
        serde_json::to_writer(&mut *f, rows)?;
        f.write_all(b"\n")
    })?;
    lock.sync_all()
}

pub(super) fn printable(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= max
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
pub(super) fn stage(s: &str) -> bool {
    matches!(s, "discover" | "build" | "verify" | "decide")
}

/// Whether a scoped cancel may close this record: it belongs to this server and session, its
/// session is gone from this server, or its whole server is gone.
fn may_cancel(
    target: &Target,
    here: &Scope,
    gone: impl Fn(&str) -> bool,
    live_session: impl Fn(&str) -> bool,
) -> bool {
    if target.server == here.server {
        target.session_id == here.sid || !live_session(&target.session_id)
    } else {
        gone(&target.server)
    }
}

struct Scope {
    server: String,
    sid: String,
    name: String,
}
fn scope(mux: &Mux) -> io::Result<Scope> {
    let mut args = vec!["-N", "display-message", "-p"];
    if let Some(anchor) = mux.anchor.as_deref() {
        args.extend(["-t", anchor]);
    }
    args.push("#{pid}:#{start_time} #{session_id} #{session_name}");
    let raw = mux.query(&args)?;
    let mut fields = raw.splitn(3, ' ');
    let server = fields.next().unwrap_or_default();
    let sid = fields.next().unwrap_or_default();
    let name = fields.next().unwrap_or_default();
    if !valid_id(sid, '$')
        || !printable(name, 256)
        || server.split(':').count() != 2
        || !server.split(':').all(|f| f.parse::<u64>().is_ok())
        || mux
            .anchor
            .as_deref()
            .is_some_and(|a| a.starts_with('$') && a != format!("{sid}:"))
    {
        return Err(io::Error::other("cannot resolve handoff session"));
    }
    Ok(Scope {
        server: server.into(),
        sid: sid.into(),
        name: name.into(),
    })
}

pub(super) struct OpenHandoff {
    pub sid: String,
    pub item: Pending,
    pub stage: String,
    pub created: u64,
    /// Older than KOVAN_HANDOFF_EXPIRE_HOURS: shown, never accepted; a Pending one no longer
    /// holds its pane (an Assigning one does until cancelled).
    pub expired: bool,
    /// State::Assigning: a task write was started and never confirmed. Needs inspection.
    pub assigning: bool,
    /// Set when the record's tmux server is gone, so its session can never be found.
    pub orphan: Option<&'static str>,
}
pub(super) fn pending(mux: &Mux, all: bool) -> io::Result<Vec<OpenHandoff>> {
    let rows = read(&directory()?)?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let s = scope(mux)?;
    let limit = expire_after_ms();
    Ok(select(rows, &s, all, lifecycle::now(), limit, server_gone))
}

fn select(
    rows: Vec<Record>,
    s: &Scope,
    all: bool,
    now: u64,
    limit: u64,
    gone: impl Fn(&str) -> bool,
) -> Vec<OpenHandoff> {
    rows.into_iter()
        .filter_map(|mut r| {
            if !matches!(r.state, State::Pending | State::Assigning) {
                return None;
            }
            let orphan = if r.target.server == s.server {
                if !all && r.target.session_id != s.sid {
                    return None;
                }
                None
            } else if all && gone(&r.target.server) {
                Some("server gone")
            } else {
                // Another live tmux server owns it; its own inbox shows it.
                return None;
            };
            let expired = expired(&r, now, limit);
            let assigning = r.state == State::Assigning;
            if let Some(t) = r.transfer {
                r.item.from = format!("{}/{}", t.origin, r.item.from);
                r.item.to = format!("{}/{}", t.destination, r.item.to);
            }
            Some(OpenHandoff {
                sid: r.target.session_id,
                item: r.item,
                stage: r.stage,
                created: r.created,
                expired,
                assigning,
                orphan,
            })
        })
        .collect()
}

fn pane(mux: &Mux, s: &Scope, id: &str) -> io::Result<(Target, String)> {
    let raw = mux.session_rows()?;
    let e = parse_inventory(&raw)?
        .into_iter()
        .find(|e| e.session == s.sid && e.id == id && !e.dead && !e.in_mode && e.pid > 0)
        .ok_or_else(|| {
            io::Error::other("expected a live pane in this session outside copy mode")
        })?;
    Ok((
        Target {
            server: s.server.clone(),
            session_id: s.sid.clone(),
            window: e.window.into(),
            pid: e.pid,
        },
        e.task.into(),
    ))
}

fn apply(mux: &Mux, s: &Scope, id: &str, target: &Target, task: &str) -> io::Result<()> {
    let (now, current) = pane(mux, s, id)?;
    if now != *target || !current.is_empty() || scope(mux)?.server != s.server {
        return Err(io::Error::other(
            "destination changed or already has a task",
        ));
    }
    // -o is the tmux-side no-overwrite guard, including concurrent assignments.
    let addr = format!("{}:{}.{}", s.sid, target.window, id);
    mux.query(&["set-option", "-po", "-t", &addr, "--", "@kovan-task", task])?;
    let (after, title) = pane(mux, s, id)?;
    if after != *target || title != task || scope(mux)?.server != s.server {
        return Err(io::Error::other(
            "task write could not be confirmed; inspect the destination",
        ));
    }
    Ok(())
}

enum View {
    Single,
    History { notes: bool },
}

fn show(rows: &[Record], json: bool, mode: View, mut out: impl Write) -> io::Result<()> {
    let (single, notes) = match mode {
        View::Single => (true, true),
        View::History { notes } => (false, notes),
    };
    if json {
        // The stored record, with the state a reader should see ("expired" past the limit).
        let (now, limit) = (lifecycle::now(), expire_after_ms());
        let view = |r: &Record| -> io::Result<serde_json::Value> {
            let mut v = serde_json::to_value(r)?;
            v["state"] = shown_state(r, now, limit).into();
            if !notes {
                v.as_object_mut().unwrap().remove("note");
                if let Some(transfer) = v.get_mut("transfer").and_then(|t| t.as_object_mut()) {
                    transfer.remove("note");
                }
            }
            Ok(v)
        };
        if single {
            serde_json::to_writer(&mut out, &view(&rows[0])?)?;
        } else {
            let all = rows.iter().map(view).collect::<io::Result<Vec<_>>>()?;
            serde_json::to_writer(&mut out, &all)?;
        }
        writeln!(out)?;
    } else {
        for r in rows {
            if let Some(x) = &r.transfer {
                writeln!(
                    out,
                    "{} → {}  ·  request {}",
                    x.origin, x.destination, x.request
                )?;
            }
            let p = &r.item;
            let state = shown_state(r, lifecycle::now(), expire_after_ms());

            writeln!(
                out,
                "{}  {}  {}  {}  {} → {}  {}",
                p.id, state, r.stage, p.session, p.from, p.to, p.task
            )?;
            if notes {
                writeln!(out, "    {}", p.note)?;
            }
        }
        if rows.is_empty() {
            writeln!(out, "No recorded handoffs.")?;
        }
    }
    Ok(())
}

pub(super) const LOCK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) fn lock_state(dir: &Path) -> io::Result<DirLock> {
    use std::time::{Duration, Instant};
    let file = File::open(dir)?;
    // A holder syncs the state file and its directory before it releases the lock, which on
    // a loaded machine outlasted the former 1 s wait (#185). The wait stays bounded.
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(DirLock(file)),
            Err(fs::TryLockError::Error(e)) => return Err(e),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(fs::TryLockError::WouldBlock) => {
                // Contention, not a fault: a remote caller is told "busy" (#59).
                return Err(super::machines::refuse(
                    "busy",
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        "state lock timed out after 10s; retry the command",
                    ),
                ));
            }
        }
    }
}

fn locked(dir: &Path) -> io::Result<(DirLock, Vec<Record>)> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other("invalid handoff directory"));
    }
    let lock = lock_state(dir)?;
    let rows = read(dir)?;
    Ok((lock, rows))
}

fn unchanged(dir: &Path, snapshot: &[Record]) -> io::Result<DirLock> {
    let (lock, current) = locked(dir)?;
    if current != snapshot {
        return Err(io::Error::other(
            "handoff journal changed; retry the command",
        ));
    }
    Ok(lock)
}

pub(super) fn propose(
    mux: &Mux,
    p: super::machines::Proposal,
    from: &str,
    to: &str,
    check: impl Fn() -> io::Result<()>,
) -> io::Result<super::machines::Receipt> {
    let dir = directory()?;
    let mut rows = read(&dir)?;
    let receipt = |r: &Record| -> io::Result<super::machines::Receipt> {
        Ok(super::machines::Receipt {
            request: p.request.clone(),
            id: r.item.id.clone(),
            to: p.to.clone(),
            state: shown_state(r, lifecycle::now(), expire_after_ms()).to_owned(),
        })
    };
    for r in &rows {
        if let Some(previous) = &r.transfer {
            if previous.origin == p.origin && previous.request == p.request {
                if previous != &p {
                    return Err(super::machines::refuse(
                        "conflict",
                        io::Error::new(io::ErrorKind::InvalidInput, "request ID conflict"),
                    ));
                }
                return receipt(r);
            }
        }
    }
    check()?;
    let s = scope(mux)?;
    let (target, title) = pane(mux, &s, to)?;
    if !title.is_empty()
        || rows.iter().any(|r| {
            holds(r, lifecycle::now(), expire_after_ms()) && r.item.to == to && r.target == target
        })
    {
        return Err(super::machines::refuse(
            "busy",
            io::Error::new(io::ErrorKind::InvalidInput, "destination already assigned"),
        ));
    }
    let now = lifecycle::now();
    let item = Pending {
        id: format!("h{}{:06}", now, rows.len() + 1),
        session: s.name,
        from: from.into(),
        to: to.into(),
        task: p.title.clone(),
        note: p.note.clone(),
    };
    let row = Record {
        item,
        stage: p.stage.clone(),
        state: State::Pending,
        created: now,
        updated: now,
        target,
        parent: None,
        transfer: Some(p.clone()),
    };
    let result = receipt(&row)?;
    check()?;
    let lock = unchanged(&dir, &rows)?;
    rows.push(row);
    save(&dir, &lock, &rows)?;
    Ok(result)
}

pub(super) fn run(mux: &Mux, action: &str, args: &[&str]) -> io::Result<()> {
    let (args, json, notes) = match (action, args) {
        ("history", [rest @ .., "--notes", "--json"] | [rest @ .., "--json", "--notes"]) => {
            (rest, true, true)
        }
        ("history", [rest @ .., "--notes"]) => (rest, false, true),
        (_, [rest @ .., "--json"]) => (rest, true, false),
        _ => (args, false, false),
    };
    let dir = directory()?;
    if action == "history" {
        if args.len() > 1 {
            return Err(io::Error::other("history [ID] [--notes] [--json]"));
        }
        let name = mux
            .anchor
            .as_deref()
            .and_then(|a| a.strip_prefix('='))
            .and_then(|a| a.strip_suffix(':'));
        let rows: Vec<_> = read(&dir)?
            .into_iter()
            .filter(|r| {
                name.is_none_or(|n| n == r.item.session)
                    && args.first().is_none_or(|id| *id == r.item.id)
            })
            .collect();
        if !args.is_empty() && rows.is_empty() {
            return Err(io::Error::other("handoff not found"));
        }
        return show(&rows, json, View::History { notes }, io::stdout().lock());
    }
    let (lock, snapshot) = locked(&dir)?;
    drop(lock);
    let mut rows = snapshot.clone();
    let now = lifecycle::now();
    let id = format!("h{}{:06}", now, rows.len() + 1);
    let index = match (action, args) {
        ("handoff", [from, to, "--note", note, flags @ ..]) => {
            let label = match flags {
                [] => "build",
                ["--stage", label] if stage(label) => label,
                _ => {
                    return Err(io::Error::other(
                        "stage must be discover, build, verify or decide",
                    ))
                }
            };
            if from == to || !printable(note, 1000) {
                return Err(io::Error::other(
                    "choose distinct panes and a short printable note",
                ));
            }
            let s = scope(mux)?;
            let (_, task) = pane(mux, &s, from)?;
            let (target, current) = pane(mux, &s, to)?;
            if !printable(&task, 120) || task.ends_with(';') || !current.is_empty() {
                return Err(io::Error::other(
                    "assign a source task and choose an unassigned destination",
                ));
            }
            if rows
                .iter()
                .any(|r| holds(r, now, expire_after_ms()) && r.target == target && r.item.to == *to)
            {
                return Err(io::Error::other(
                    "destination already has a pending handoff",
                ));
            }
            rows.push(Record {
                item: Pending {
                    id,
                    session: s.name,
                    from: from.to_string(),
                    to: to.to_string(),
                    task,
                    note: note.to_string(),
                },
                stage: label.into(),
                state: State::Pending,
                created: now,
                updated: now,
                target,
                parent: None,
                transfer: None,
            });
            rows.len() - 1
        }
        ("cancel" | "accept", [key]) | ("restore", [key, _]) => {
            let n = rows
                .iter()
                .position(|r| r.item.id == *key)
                .ok_or_else(|| io::Error::other("handoff not found"))?;
            if action == "restore" {
                let source = &rows[n];
                if !matches!(source.state, State::Accepted | State::Restored) {
                    return Err(io::Error::other(
                        "only an accepted or restored handoff can be restored",
                    ));
                }
                let s = scope(mux)?;
                let to = args[1];
                let (target, current) = pane(mux, &s, to)?;
                if !current.is_empty() {
                    return Err(io::Error::other("choose an unassigned destination"));
                }
                if rows.iter().any(|r| {
                    holds(r, now, expire_after_ms()) && r.target == target && r.item.to == *to
                }) {
                    return Err(io::Error::other(
                        "destination already has a pending handoff",
                    ));
                }
                let mut copy = source.clone();
                copy.transfer = None;
                copy.parent = Some(source.item.id.clone());
                copy.item.id = id;
                copy.item.session = s.name.clone();
                copy.item.to = to.into();
                copy.state = State::Pending;
                copy.created = now;
                copy.updated = now;
                copy.target = target;

                rows.push(copy);
                rows.len() - 1
            } else {
                let r = &mut rows[n];
                if !matches!(r.state, State::Pending | State::Assigning) {
                    return Err(io::Error::other("handoff is already closed"));
                }
                if action == "accept" && expired(r, now, expire_after_ms()) {
                    return Err(io::Error::other(
                        "handoff expired; cancel it or send it again",
                    ));
                }
                if action == "cancel" {
                    // A bare, explicit cancellation also works after server exit. An explicit
                    // socket or session ($sid) keeps the strict check. A pane anchor (%N inside
                    // tmux) or -t NAME is scoped too (#28), except for records whose session is
                    // gone from this server or whose server is gone (orphans, #24).
                    let strict = !mux.socket.is_empty()
                        || mux.anchor.as_deref().is_some_and(|a| a.starts_with('$'));
                    if strict || mux.anchor.is_some() {
                        let s = scope(mux)?;
                        let mine = r.target.server == s.server && r.target.session_id == s.sid;
                        if strict && !mine {
                            return Err(io::Error::other("wrong server or session"));
                        }
                        if !mine {
                            // Fail closed: a failed lookup never makes a session look gone.
                            let raw = mux
                                .query(&["-N", "list-sessions", "-F", "#{session_id}"])
                                .map_err(|_| {
                                    io::Error::other("cannot list sessions to check the handoff")
                                })?;
                            let live = |sid: &str| raw.lines().any(|l| l == sid);
                            if !may_cancel(&r.target, &s, server_gone, live) {
                                return Err(io::Error::other("wrong server or session"));
                            }
                        }
                    }
                    r.state = State::Cancelled;
                    r.updated = now;
                }
                n
            }
        }
        _ => {
            return Err(io::Error::other(
                "see kovan --help for handoff, accept, cancel and restore usage",
            ))
        }
    };
    if matches!(action, "accept" | "restore" | "cancel") {
        // Serialize only competing operations on this particular handoff.
        // A crashed process releases its claim, so Assigning remains recoverable.
        let claim = dir.join(format!(".claim-{}", rows[index].item.id));
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&claim)?;
        if !fs::symlink_metadata(&claim)?.is_dir() {
            return Err(io::Error::other("invalid handoff claim"));
        }
        let claim = File::open(claim)?;
        claim
            .try_lock()
            .map_err(|_| io::Error::other("handoff in progress"))?;
        let claim = DirLock(claim);
        if action == "cancel" {
            let lock = unchanged(&dir, &snapshot)?;
            save(&dir, &lock, &rows)?;
            drop(lock);
            return show(
                &rows[index..=index],
                json,
                View::Single,
                io::stdout().lock(),
            );
        }
        let s = scope(mux)?;
        let r = &rows[index];
        let (actual, title) = pane(mux, &s, &r.item.to)?;
        let recovered = r.state == State::Assigning && title == r.item.task;
        if actual != r.target || (!title.is_empty() && !recovered) {
            return Err(io::Error::other(
                "destination changed or already has a task",
            ));
        }
        // tmux and a file cannot share a transaction. Persist intent first, so
        // a crash can be reconciled by accepting the same record again.
        let lock = unchanged(&dir, &snapshot)?;
        if !recovered {
            rows[index].state = State::Assigning;
            rows[index].updated = now;
            save(&dir, &lock, &rows)?;
            drop(lock);
            let r = &rows[index];
            apply(mux, &s, &r.item.to, &r.target, &r.item.task).map_err(|e| {
                io::Error::other(format!(
                    "{e}. Inspect history {} before retrying",
                    r.item.id
                ))
            })?;
        } else {
            // Recovery did not persist a new intent. Keep the on-disk
            // timestamp for the full record comparison below.
            drop(lock);
        }
        // Other handoffs may have changed during the tmux write.
        let (lock, latest) = locked(&dir)?;
        if latest.get(index) != Some(&rows[index]) {
            return Err(io::Error::other(
                "handoff changed during assignment; inspect history",
            ));
        }
        rows = latest;
        let r = &mut rows[index];
        r.state = if r.parent.is_some() {
            State::Restored
        } else {
            State::Accepted
        };
        r.updated = lifecycle::now();
        save(&dir, &lock, &rows)?;
        drop(lock);
        drop(claim);
        return show(
            &rows[index..=index],
            json,
            View::Single,
            io::stdout().lock(),
        );
    }
    let lock = unchanged(&dir, &snapshot)?;
    save(&dir, &lock, &rows).map_err(|e| {
        io::Error::other(format!(
            "history save failed ({e}); inspect task before retrying"
        ))
    })?;
    drop(lock);
    show(
        &rows[index..=index],
        json,
        View::Single,
        io::stdout().lock(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_save_leaves_no_temporary_file() {
        // #64: the temporary file outlived a failed write or rename.
        let dir = env::temp_dir().join(format!("kovan-replace-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let listing = || {
            let mut names: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        let error = replace_file(&dir, ".t-write", "out.json", |_| {
            Err(io::Error::other("disk full"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "disk full");
        assert!(listing().is_empty(), "{:?}", listing());
        // A rename onto a non-empty directory fails after the write succeeded.
        fs::create_dir_all(dir.join("busy/inner")).unwrap();
        replace_file(&dir, ".t-rename", "busy", |f| f.write_all(b"{}")).unwrap_err();
        assert_eq!(listing(), ["busy"]);
        replace_file(&dir, ".t-ok", "out.json", |f| f.write_all(b"{}")).unwrap();
        assert_eq!(listing(), ["busy", "out.json"]);
        assert_eq!(fs::read(dir.join("out.json")).unwrap(), b"{}");
        fs::remove_file(dir.join("out.json")).unwrap();
        for path in [dir.join("busy/inner"), dir.join("busy"), dir.clone()] {
            fs::remove_dir(path).unwrap();
        }
    }
    #[test]
    fn printable_notes_and_stages() {
        assert!(printable("Review the sidebar ✓", 1000));
        for invalid in ["", " ", "\x1b[2J", "\u{202e}hello", &"a".repeat(1001)] {
            assert!(!printable(invalid, 1000));
        }
        for valid in ["discover", "build", "verify", "decide"] {
            assert!(stage(valid));
        }
        assert!(!stage("run"));
    }

    fn record(id: &str, server: &str, sid: &str, state: State, created: u64) -> Record {
        Record {
            item: Pending {
                id: id.into(),
                session: "lab".into(),
                from: "%0".into(),
                to: "%1".into(),
                task: "test".into(),
                note: "private".into(),
            },
            stage: "build".into(),
            state,
            created,
            updated: created,
            target: Target {
                server: server.into(),
                session_id: sid.into(),
                window: "@1".into(),
                pid: 1,
            },
            parent: None,
            transfer: None,
        }
    }

    #[test]
    fn a_stored_transfer_reads_after_a_protocol_bump() {
        // #62: read() re-checked stored transfers against the current PROTOCOL, so one record from
        // before a bump made every journal command fail. A record from a newer build is refused.
        struct Root(std::path::PathBuf);
        impl Drop for Root {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0); // also on a failed assert
            }
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root =
            Root(env::temp_dir().join(format!("kovan-read-at-{}-{nonce:x}", std::process::id())));
        let dir = root.0.clone();
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let file = dir.join("handoffs.json");
        let write = |version: u8| {
            let mut r = record("h1", "1:1", "$1", State::Pending, 0);
            r.transfer = Some(super::super::machines::Proposal {
                version,
                request: "req-1".into(),
                origin: "east".into(),
                from: "2.3.4.5.6.7".into(),
                destination: "west".into(),
                to: "2.3.4.5.6.8".into(),
                title: "build the parser".into(),
                note: "handed over".into(),
                stage: "build".into(),
            });
            fs::write(&file, serde_json::to_vec(&[r]).unwrap()).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        };
        let now = super::super::machines::PROTOCOL;
        let next = now.checked_add(1).expect("room for a bump");
        write(now);
        assert_eq!(
            read_at(&dir, next).unwrap().len(),
            1,
            "an older record reads after a bump"
        );
        assert_eq!(read(&dir).unwrap().len(), 1);
        write(next);
        assert_eq!(
            read_at(&dir, next).unwrap().len(),
            1,
            "checked against its own version"
        );
        let err = match read(&dir) {
            Err(e) => e.to_string(),
            Ok(rows) => panic!("a newer record must not read ({} rows)", rows.len()),
        };
        assert!(err.contains("newer KOVAN"), "{err}");
        drop(root);
        assert!(!dir.exists());
    }
    #[test]
    fn history_notes_are_opt_in_for_text_and_json() {
        let rows = [record("h1", "1:1", "$1", State::Accepted, 0)];
        let render = |json, notes| {
            let mut out = Vec::new();
            show(&rows, json, View::History { notes }, &mut out).unwrap();
            String::from_utf8(out).unwrap()
        };
        let summary = "h1  accepted  build  lab  %0 → %1  test\n";
        assert_eq!(render(false, false), summary);
        assert_eq!(render(false, true), format!("{summary}    private\n"));
        let json = |notes| serde_json::from_str::<serde_json::Value>(&render(true, notes)).unwrap();
        assert!(json(false)[0].get("note").is_none());
        assert_eq!(json(true)[0]["note"], "private");
    }

    #[test]
    fn expiry_hours_default_valid_and_invalid() {
        assert_eq!(expire_hours(None), 72);
        assert_eq!(expire_hours(Some("24")), 24);
        assert_eq!(expire_hours(Some(" 1 ")), 1);
        assert_eq!(expire_hours(Some("8760")), 8760);
        for bad in ["", "0", "-3", "1.5", "8761", "abc", "99999999999999999999"] {
            assert_eq!(expire_hours(Some(bad)), 72, "{bad}");
        }
    }

    #[test]
    fn an_expired_handoff_stops_holding_its_destination() {
        let limit = 72 * 3_600_000;
        let r = record("h1", "1:1", "$1", State::Pending, 1_000);
        assert!(!expired(&r, 1_000 + limit - 1, limit));
        assert!(holds(&r, 1_000 + limit - 1, limit));
        assert!(expired(&r, 1_000 + limit, limit));
        assert!(!holds(&r, 1_000 + limit, limit));
        // A task write may be in flight: Assigning holds until cancelled, even when expired.
        let assigning = record("h2", "1:1", "$1", State::Assigning, 1_000);
        assert!(holds(&assigning, 1_000 + limit, limit));
        assert_eq!(shown_state(&assigning, 1_000 + limit, limit), "expired");
        assert_eq!(shown_state(&r, 1_000 + limit - 1, limit), "pending");
        let closed = record("h3", "1:1", "$1", State::Cancelled, 1_000);
        assert!(!holds(&closed, 1_001, limit));
    }

    #[test]
    fn select_marks_expired_and_orphans_without_taking_live_servers() {
        let s = Scope {
            server: "100:1".into(),
            sid: "$1".into(),
            name: "lab".into(),
        };
        let rows = vec![
            record("live", "100:1", "$1", State::Pending, 900),
            record("old", "100:1", "$1", State::Pending, 0),
            record("other-session", "100:1", "$2", State::Pending, 900),
            record("dead-server", "200:1", "$1", State::Pending, 900),
            record("live-server", "300:1", "$1", State::Assigning, 900),
            record("closed", "200:1", "$1", State::Accepted, 900),
        ];
        let gone = |server: &str| server == "200:1";
        let all = select(rows.clone(), &s, true, 1_000, 500, gone);
        let ids: Vec<_> = all
            .iter()
            .map(|h| (h.item.id.as_str(), h.expired, h.orphan))
            .collect();
        assert_eq!(
            ids,
            [
                ("live", false, None),
                ("old", true, None),
                ("other-session", false, None),
                ("dead-server", false, Some("server gone")),
            ]
        );
        // One session: neither other sessions nor other servers.
        let one = select(rows, &s, false, 1_000, 500, gone);
        let ids: Vec<_> = one.iter().map(|h| h.item.id.as_str()).collect();
        assert_eq!(ids, ["live", "old"]);
    }

    #[test]
    fn select_keeps_the_half_applied_state() {
        // #58: the Assigning state was dropped, so the inbox showed plain pending.
        let s = Scope {
            server: "100:1".into(),
            sid: "$1".into(),
            name: "lab".into(),
        };
        let rows = vec![
            record("h1", "100:1", "$1", State::Pending, 900),
            record("h2", "100:1", "$1", State::Assigning, 900),
        ];
        let open = select(rows, &s, false, 1_000, 500, |_: &str| false);
        let seen: Vec<_> = open
            .iter()
            .map(|h| (h.item.id.as_str(), h.assigning))
            .collect();
        assert_eq!(seen, [("h1", false), ("h2", true)]);
    }

    #[test]
    fn a_scoped_cancel_stays_in_its_server_and_session_except_for_orphans() {
        let here = Scope {
            server: "100:1".into(),
            sid: "$1".into(),
            name: "lab".into(),
        };
        let target = |server: &str, sid: &str| record("h", server, sid, State::Pending, 0).target;
        let gone = |server: &str| server == "200:1";
        let live = |sid: &str| sid == "$1" || sid == "$2";
        assert!(may_cancel(&target("100:1", "$1"), &here, gone, live));
        // Another live session of this server, or another live server: refused (#28).
        assert!(!may_cancel(&target("100:1", "$2"), &here, gone, live));
        assert!(!may_cancel(&target("300:1", "$1"), &here, gone, live));
        // Orphans stay cancellable (#24): session gone, or server gone.
        assert!(may_cancel(&target("100:1", "$9"), &here, gone, live));
        assert!(may_cancel(&target("200:1", "$2"), &here, gone, live));
    }

    #[test]
    fn a_state_lock_held_for_more_than_a_second_is_waited_for() {
        // #185: the wait was 1 s, so a holder slowed by a loaded machine failed the command.
        // The lock belongs to the open file, so a second handle contends like another process.
        use std::time::{Duration, Instant};
        let dir = env::temp_dir().join(format!("kovan-lock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let holder = File::open(&dir).unwrap();
        holder.lock().unwrap();
        // Another test's child may keep a duplicate open beyond the intended release.
        let _inherited = holder.try_clone().unwrap();
        let started = Instant::now();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            holder.unlock().unwrap();
        });
        let outcome = lock_state(&dir).map(drop).map_err(|e| e.to_string());
        let waited = started.elapsed();
        release.join().unwrap();
        fs::remove_dir(&dir).unwrap();
        assert_eq!(outcome, Ok(()), "a 1.5 s hold must not fail the command");
        assert!(
            waited >= Duration::from_millis(1500),
            "never contended: {waited:?}"
        );
    }

    #[test]
    fn a_server_id_without_a_process_is_gone() {
        assert!(!server_gone(&format!("{}:1", std::process::id())));
        assert!(!server_gone("not-a-pid:1"));
        assert!(!server_gone("0:1"));
        // Above the kernel's pid_max (4194304), so no process can hold it.
        assert!(server_gone("2147483647:1"));
    }
}
