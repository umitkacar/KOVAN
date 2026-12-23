//! Single-user task coordination. Only the journal owner can operate the queue.
//! Worker labels are routing metadata, not separate OS identities.
use super::{check_target, inventory, journal, lifecycle::now, load, session_name, Mux, Pin, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, File},
    io::{self, IsTerminal, Read, Write},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
    thread,
    time::{Duration, Instant},
};

mod claims;
mod desk;
const STALE: u64 = 5000;
const LEASE: u64 = 300_000;
const HELP: &str = "kovan [-S SOCKET | -L SERVER] flow [--via FILE HOST] PROJECT ACTION
  enroll NAME SKILL %PANE        Register one current pane for one skill
  pause NAME | resume NAME       Control new assignments
  submit ID ORIGIN SKILL TITLE   Submit once, route only to a ready worker
  status | tick | show ID        Inspect, refresh scheduling, or open a thread
  mail NAME | read ID NAME SEQ   List unread events or acknowledge through SEQ
  quiet NAME FROM TO             Mute alerts between UTC hours (0 0 clears)
  seen|accept|decline|started|heartbeat|cancel|stopped ID ACTOR ATTEMPT
  verify ID ACTOR ATTEMPT [--subject WORD]  For the version that the result names
  ask|answer ID ACTOR ATTEMPT TEXT
  result ID WORKER ATTEMPT ok|failed|partial SUMMARY EVIDENCE [--subject WORD]
  retry ID ORIGIN ATTEMPT NEW_ID  Reassign closed unsuccessful work once
  watch NAME SECONDS             Refresh queue and show new alerts
  serve NAME SECONDS             Opt in to fixed inventory checks only
  jump NAME                      Focus an enrolled local pane
  desk                           Compact read-only project view
No agents are started and no prompt is typed. See docs/flow.md.";

fn check(ok: bool, why: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(why))
    }
}
fn text(value: &str, max: usize) -> io::Result<()> {
    check(
        journal::printable(value, max) && super::clean(value) == value,
        "expected short printable text",
    )
}
#[derive(Default, Serialize, Deserialize)]
struct Store {
    workers: Vec<Worker>,
    jobs: Vec<Job>,
    quiet: BTreeMap<String, [u8; 2]>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Worker {
    project: String,
    name: String,
    skill: String,
    pin: Pin,
    enabled: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum State {
    Waiting,
    Recorded,
    Seen,
    Accepted,
    Running,
    NeedsInput,
    Uncertain,
    Cancelling,
    Cancelled,
    Declined,
    Result,
    Verified,
}
use State::*;
#[derive(Serialize, Deserialize)]
struct Event {
    seq: usize,
    at_ms: u64,
    kind: String,
    actor: String,
    to: String,
    body: String,
}
#[derive(Serialize, Deserialize)]
struct Job {
    project: String,
    id: String,
    origin: String,
    skill: String,
    title: String,
    worker: String,
    pin: Option<Pin>,
    attempt: u32,
    #[serde(default)]
    previous: Option<String>,
    state: State,
    events: Vec<Event>,
    read: BTreeMap<String, usize>,
    heartbeat_ms: u64,
    outcome: String,
    evidence: String,
    summary: String,
}
/// The event right after a result that names the version of the work, an opaque word. It is no field
/// of the job: an older KOVAN that writes the journal drops the fields it does not know, and keeps the
/// thread as it is.
const SUBJECT: &str = "subject";
/// A review that nobody can tie to a version. Not the same as a checked version.
const NO_VERSION: &str = "no version given";
/// The steps that happen once in an attempt, and the event that each one leaves. After a lost reply the
/// same words come again; `submit` and `result` then give the same answer, and these are refused.
const ONCE: &[(&str, &str)] = &[
    ("seen", "seen"),
    ("accept", "accepted"),
    ("decline", "decline"),
    ("started", "started"),
    ("cancel", "cancel"),
    ("stopped", "stopped"),
];
impl Job {
    fn new(project: &str, id: &str, origin: &str, skill: &str, title: &str, at: u64) -> Self {
        let mut j = Self {
            project: project.into(),
            id: id.into(),
            origin: origin.into(),
            skill: skill.into(),
            title: title.into(),
            worker: String::new(),
            pin: None,
            attempt: 1,
            previous: None,
            state: Waiting,
            events: vec![],
            read: BTreeMap::new(),
            heartbeat_ms: 0,
            outcome: String::new(),
            evidence: String::new(),
            summary: String::new(),
        };
        j.event(at, "submitted", origin, "", "");
        j
    }
    fn event(&mut self, at: u64, kind: &str, actor: &str, to: &str, body: &str) {
        self.events.push(Event {
            seq: self.events.len() + 1,
            at_ms: at,
            kind: kind.into(),
            actor: actor.into(),
            to: to.into(),
            body: body.into(),
        });
    }
    /// Whether this very actor has taken this step in this attempt already. For a worker the caller has to
    /// find it still enrolled on the pane of the task. Nobody else hears more than a plain refusal.
    fn repeats(&self, op: &str, actor: &str, attempt: &str, enrolled: bool) -> bool {
        let Some((_, kind)) = ONCE.iter().find(|(step, _)| *step == op) else {
            return false;
        };
        let may = match op {
            "cancel" => actor == self.origin,
            _ => enrolled && actor == self.worker,
        };
        may && self.attempt.to_string() == attempt
            && self
                .events
                .iter()
                .any(|e| e.kind == *kind && e.actor == actor)
    }
    fn holds_slot(&self) -> bool {
        matches!(
            self.state,
            Recorded | Seen | Accepted | Running | NeedsInput | Uncertain | Cancelling
        )
    }
    /// Who has to act next, the name if one is known, and since when. None: the work goes on, or the
    /// task is closed.
    fn waits_for(&self, at: u64) -> Option<(&'static str, &str, u64)> {
        let since = |kind: &str| {
            let of_kind = self.events.iter().rfind(|e| e.kind == kind);
            of_kind.or(self.events.last()).map_or(at, |e| e.at_ms)
        };
        let worker = self.worker.as_str();
        Some(match self.state {
            Waiting => ("worker", "", since("submitted")),
            // Marking an offer seen does not restart its time.
            Recorded | Seen => ("worker", worker, since("recorded")),
            Accepted => ("worker", worker, since("accepted")),
            Running if self.overdue(at) => ("worker", worker, self.heartbeat_ms),
            Uncertain => ("worker", worker, self.heartbeat_ms),
            Cancelling => ("worker", worker, since("cancel")),
            NeedsInput => ("origin", &self.origin, since("question")),
            Result => ("reviewer", "", since("result")),
            Running | Cancelled | Declined | Verified => return None,
        })
    }
    fn overdue(&self, at: u64) -> bool {
        matches!(self.state, Running | Accepted) && at.saturating_sub(self.heartbeat_ms) >= LEASE
    }
    fn tick(&mut self, at: u64) {
        // Each retry has its own event log. Seeing an offer neither renews
        // its lease nor clears an alert already delivered to the origin.
        if matches!(self.state, Recorded | Seen) {
            let offer = self
                .events
                .iter()
                .rev()
                .find(|e| matches!(e.kind.as_str(), "recorded" | "unopened"));
            if let Some(event) = offer {
                let age = at.saturating_sub(event.at_ms);
                if event.kind == "recorded" && age >= LEASE {
                    self.event(
                        at,
                        "unopened",
                        "system",
                        &self.origin.clone(),
                        &format!(
                            "Offer to {} was still unaccepted after {} seconds at the last check.",
                            self.worker,
                            age / 1000
                        ),
                    );
                }
            }
        } else if self.overdue(at) {
            self.state = Uncertain;
            self.event(
                at,
                "stalled",
                "system",
                &self.origin.clone(),
                "No current heartbeat",
            );
        } else if self.state == Cancelling
            && self
                .events
                .last()
                .is_some_and(|e| at.saturating_sub(e.at_ms.max(self.heartbeat_ms)) >= LEASE)
        {
            self.state = Cancelled;
            self.event(
                at,
                "unconfirmed_stop",
                "system",
                &self.origin.clone(),
                "Unconfirmed stop: no worker response within the lease",
            );
        }
    }
    /// The version that the result names. None: nobody said. An error: the thread contradicts itself.
    fn subject(&self) -> io::Result<Option<&str>> {
        let mut named = (0..self.events.len()).filter(|i| self.events[*i].kind == SUBJECT);
        let Some(i) = named.next() else {
            return Ok(None);
        };
        let event = &self.events[i];
        let result = i.checked_sub(1).map(|i| &self.events[i]);
        let fits = result.is_some_and(|r| {
            matches!(r.kind.as_str(), "result" | "late_result") && r.actor == event.actor
        });
        check(
            fits && !event.body.is_empty() && named.next().is_none(),
            "the version of the result is not consistent",
        )?;
        Ok(Some(&event.body))
    }
    /// A review counts for a version only if its own event names the one of the result. An older KOVAN
    /// can record a review without looking at the version.
    fn review(&self) -> &'static str {
        let reviewed = self.events.iter().rfind(|e| e.kind == "verified");
        match (&self.state, self.subject(), reviewed) {
            (Verified, Ok(Some(word)), Some(event)) if event.body == word => "subject",
            (Verified, ..) => NO_VERSION,
            _ => "none",
        }
    }
    /// The job as callers see it.
    fn reply(&self) -> Value {
        let mut value = json!(self);
        value["subject"] = self.subject().ok().flatten().into();
        value["review"] = self.review().into();
        value
    }
    fn assign(&mut self, w: &Worker, at: u64) {
        self.pin = Some(w.pin.clone());
        self.worker = w.name.clone();
        self.state = Recorded;
        self.event(at, "recorded", "system", &w.name, &self.title.clone());
    }
    fn advance(
        &mut self,
        op: &str,
        actor: &str,
        attempt: &str,
        args: &[&str],
        at: u64,
    ) -> io::Result<()> {
        session_name(actor)?;
        check(self.attempt.to_string() == attempt, "wrong attempt")?;
        check(
            at >= self.heartbeat_ms && self.events.last().is_none_or(|e| at >= e.at_ms),
            "clock moved backwards",
        )?;
        let worker = actor == self.worker;
        let owner = actor == self.origin;
        let mut to = if worker {
            self.origin.clone()
        } else {
            self.worker.clone()
        };
        let mut body = "";
        let mut kind = op;
        let (args, subject) = match (op, args) {
            ("result", [rest @ .., "--subject", word]) if rest.len() == 3 => (rest, Some(*word)),
            ("verify", ["--subject", word]) => (&args[..0], Some(*word)),
            _ => (args, None),
        };
        if let Some(word) = subject {
            text(word, 128)?;
        }
        // Only a scheduler tick reports an outstanding offer or closes a
        // cancellation. Worker actions still check the heartbeat lease.
        if matches!(self.state, Accepted | Running) {
            self.tick(at);
        }
        // A stalled job recovers by the step it missed: "started" if it never started (it then
        // gets the first-start check), "heartbeat" only if it had started.
        let started_before = self.events.iter().any(|e| e.kind == "started");
        match (op, &self.state, args) {
            ("seen", Recorded, []) if worker => {
                self.read.insert(actor.into(), self.events.len());
                self.state = Seen;
            }
            ("accept", Seen, []) if worker => {
                self.state = Accepted;
                kind = "accepted";
                self.heartbeat_ms = at;
            }
            ("decline", Recorded | Seen, []) if worker => self.state = Declined,
            ("started", Accepted, []) if worker => {
                self.state = Running;
                self.heartbeat_ms = at;
            }
            ("started", Uncertain, []) | ("heartbeat", Uncertain, [])
                if worker && (op == "started") != started_before =>
            {
                body = "Recovered from stall";
                self.state = Running;
                self.heartbeat_ms = at;
            }
            ("heartbeat", Running, []) if worker => {
                self.heartbeat_ms = at;
                return Ok(());
            }
            ("ask", Running, [question]) if worker => {
                text(question, 1000)?;
                kind = "question";
                body = question;
                self.state = NeedsInput;
            }
            ("answer", NeedsInput, [answer]) if owner => {
                text(answer, 1000)?;
                body = answer;
                self.state = Running;
                self.heartbeat_ms = at;
            }
            ("cancel", Waiting | Recorded | Seen | Accepted, []) if owner => self.state = Cancelled,
            ("cancel", Uncertain, [])
                if owner && !self.events.iter().any(|e| e.kind == "started") =>
            {
                self.state = Cancelled
            }
            ("cancel", Running | NeedsInput | Uncertain, []) if owner => self.state = Cancelling,
            ("stopped", Cancelling, []) if worker => self.state = Cancelled,
            ("result", _, [status, summary, evidence]) if worker => {
                check(
                    matches!(*status, "ok" | "failed" | "partial"),
                    "invalid result status",
                )?;
                text(summary, 1000)?;
                text(evidence, 512)?;
                if !self.outcome.is_empty() {
                    return check(
                        self.outcome == *status
                            && self.summary == *summary
                            && self.evidence == *evidence
                            && self.subject()? == subject,
                        "conflicting result",
                    )
                    .map_err(|e| super::refuse("conflict", e));
                }
                check(
                    self.events.iter().any(|e| e.kind == "started"),
                    "missing worker start",
                )?;
                match self.state {
                    Running | Uncertain | NeedsInput => self.state = Result,
                    Cancelling | Cancelled => {
                        kind = "late_result";
                        self.state = Cancelled;
                    }
                    _ => return Err(io::Error::other("unexpected result")),
                }
                self.outcome = status.to_string();
                self.summary = summary.to_string();
                self.evidence = evidence.to_string();
                body = summary;
            }
            ("verify", Result, []) if !worker && !owner && actor != "system" => {
                let named = self.subject()?;
                check(
                    named == subject,
                    match (named, subject) {
                        (Some(_), None) => "the result names a version; verify it with --subject",
                        (None, _) => "the result names no version",
                        _ => "the result is for another version",
                    },
                )?;
                body = subject.unwrap_or(NO_VERSION);
                self.state = Verified;
                to = self.origin.clone();
                kind = "verified";
            }
            _ => return Err(io::Error::other("wrong actor, arguments or task state")),
        }
        self.event(at, kind, actor, &to, body);
        if let ("result", Some(word)) = (op, subject) {
            self.event(at, SUBJECT, actor, "", word);
        }
        Ok(())
    }
}

fn store_at(dir: &Path) -> io::Result<(crate::mux::DirLock, Store)> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    check(
        meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
        "expected private state directory",
    )?;
    let lock = journal::lock_state(dir)?;
    let path = dir.join("flow-v1.json");
    let db = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Store::default(),
        Err(e) => return Err(e),
        Ok(m) => {
            check(
                m.is_file() && m.permissions().mode() & 0o077 == 0,
                "expected private ledger",
            )?;
            serde_json::from_reader(File::open(path)?)?
        }
    };
    Ok((lock, db))
}
fn save(dir: &Path, lock: &File, db: &Store) -> io::Result<()> {
    let temp = format!(".flow-{}-{}", std::process::id(), now());
    // The temporary file is removed on any failure (#64).
    journal::replace_file(dir, &temp, "flow-v1.json", |f| {
        serde_json::to_writer(&mut *f, db)?;
        f.write_all(b"\n")
    })?;
    lock.sync_all()
}
fn muted(hours: [u8; 2], hour: u8) -> bool {
    let [from, to] = hours;
    if from <= to {
        (from..to).contains(&hour)
    } else {
        hour >= from || hour < to
    }
}

// Snapshot failure clears eligibility even if an earlier status was idle.
struct Scan {
    at: u64,
    rows: Vec<Row>,
}
impl Scan {
    fn take(mux: &Mux, pins: Vec<&Pin>) -> Self {
        let at = now();
        Self {
            at,
            rows: super::scan_inventory(mux, Some(&pins))
                .map(|i| i.panes)
                .unwrap_or_default(),
        }
    }
    fn live(&self, pin: &Pin) -> Option<&Row> {
        self.rows.iter().find(|r| &r.pin == pin && r.available)
    }
    fn stale(&self, pin: &Pin) -> bool {
        self.live(pin).is_none() || now().checked_sub(self.at).is_none_or(|age| age > STALE)
    }
    fn ready(&self, w: &Worker) -> bool {
        w.enabled
            && !self.stale(&w.pin)
            && self
                .live(&w.pin)
                .is_some_and(|r| r.safe_idle && r.task.is_empty())
    }
}
impl Store {
    fn available(&self, w: &Worker) -> bool {
        !self
            .jobs
            .iter()
            .any(|j| j.holds_slot() && j.pin.as_ref() == Some(&w.pin))
    }
    fn dispatch(&mut self, project: &str, scan: &Scan, mux: &Mux) -> io::Result<()> {
        for i in 0..self.jobs.len() {
            let j = &self.jobs[i];
            if j.project != project || j.state != Waiting {
                continue;
            }
            if let Some(w) = self.workers.iter().find(|w| {
                w.project == project
                    && w.skill == j.skill
                    && w.name != j.origin
                    && scan.ready(w)
                    && self.available(w)
            }) {
                if w.confirm(mux) {
                    self.jobs[i].assign(w, now());
                }
            }
        }
        Ok(())
    }
    fn mail(&self, project: &str, name: &str, at: u64) -> Value {
        let mut items = vec![];
        for j in self.jobs.iter().filter(|j| j.project == project) {
            let cursor = j.read.get(name).copied().unwrap_or(0);
            for e in &j.events {
                if e.to == name && e.seq > cursor {
                    items.push(json!({"id":j.id,"attempt":j.attempt,"title":j.title,"event":e,"state":j.state}));
                }
            }
        }
        let quiet_window = self
            .quiet
            .get(&format!("{project}/{name}"))
            .copied()
            .filter(|hours| *hours != [0, 0]);
        let quiet = quiet_window.is_some_and(|hours| muted(hours, ((at / 3600000) % 24) as u8));
        json!({"unread":items.len(),"quiet":quiet,"quiet_window":quiet_window,"items":items})
    }
    /// The tasks in which somebody has to act, the oldest first.
    fn waiting(&self, project: &str, at: u64) -> Vec<Value> {
        let mut found: Vec<_> = self
            .jobs
            .iter()
            .filter(|j| j.project == project)
            .filter_map(|j| Some((j, j.waits_for(at)?)))
            .collect();
        found.sort_by_key(|(_, (_, _, since))| *since);
        found
            .into_iter()
            .map(|(j, (role, name, since))| {
                let name = Some(name).filter(|n| !n.is_empty());
                json!({"id":j.id,"title":j.title,"role":role,"name":name,"skill":j.skill,
                    "since_ms":since,"for_ms":at.saturating_sub(since)})
            })
            .collect()
    }
    fn report(&self, project: &str, scan: &Scan) -> Value {
        let at = now();
        let workers: Vec<_> = self
            .workers
            .iter()
            .filter(|w| w.project == project)
            .map(|w| {
                let row = scan.live(&w.pin);
                json!({"name":w.name,"server":w.pin.server,"pane":w.pin.id(),"skill":w.skill,"enabled":w.enabled,
              "source":row.map(|r|r.source.as_str()).unwrap_or("disconnected"),
              "sampled_ms":scan.at,"age_ms":at.saturating_sub(scan.at),"stale":scan.stale(&w.pin),
              "eligible":scan.ready(w)&&self.available(w),
              "state":row.map(|r|r.state.as_str()).unwrap_or("offline"),
              "unread":self.mail(project,&w.name,at)["unread"]})
            })
            .collect();
        let jobs:Vec<_>=self.jobs.iter().filter(|j|j.project==project).map(|j|
            json!({"id":j.id,"title":j.title,"worker":j.worker,"attempt":j.attempt,"state":j.state,
            "overdue":j.overdue(at),"origin":j.origin,"skill":j.skill,"outcome":j.outcome,
            "subject":j.subject().ok().flatten(),"review":j.review(),
            "server":j.pin.as_ref().map(|p|p.server)})
        ).collect();
        let waiting = self.waiting(project, at);
        json!({"project":project,"workers":workers,"jobs":jobs,"waiting":waiting})
    }
}

impl Store {
    fn scan(&self, mux: &Mux, project: &str) -> Scan {
        Scan::take(
            mux,
            self.workers
                .iter()
                .filter(|w| w.project == project)
                .map(|w| &w.pin)
                .collect(),
        )
    }
}

impl Worker {
    fn confirm(&self, mux: &Mux) -> bool {
        let scan = Scan::take(mux, vec![&self.pin]);
        scan.ready(self) && check_target(mux, &self.pin).is_ok() && !scan.stale(&self.pin)
    }
}

pub(super) fn empty_composer(kind: &str, screen: &str) -> bool {
    let tail: Vec<_> = screen
        .lines()
        .rev()
        .filter(|s| !s.trim().is_empty())
        .take(12)
        .collect();
    if tail.iter().any(|s| {
        let line = s.to_ascii_lowercase();
        line.contains("queued")
            || line.contains("esc to interrupt")
            || line.contains("tab to queue")
    }) || crate::detect::classify(kind, screen, "").0 != "idle"
    {
        return false;
    }
    match kind {
        "codex" => tail
            .iter()
            .take(6)
            .find(|s| s.starts_with('›'))
            .is_some_and(|row| {
                *row == "› Ask Codex to do anything" || crate::detect::side_placeholder(row)
            }),
        "claude" => tail.windows(3).any(|rows| {
            let border = |s: &str| s.starts_with("────") && s.chars().all(|c| c == '─');
            border(rows[0]) && matches!(rows[1], "❯" | "❯ ") && border(rows[2])
        }),
        _ => false,
    }
}

fn execute(mux: &Mux, project: &str, args: &[&str]) -> io::Result<Value> {
    session_name(project)?;
    if let Some(answer) = claims::run(mux, project, args) {
        return answer;
    }
    let dir = journal::directory()?;
    for _ in 0..4 {
        let (lock, mut db) = store_at(&dir)?;
        drop(lock);
        let before = serde_json::to_vec(&db)?;
        let out = evaluate(mux, project, args, &mut db)?;
        if serde_json::to_vec(&db)? == before {
            return Ok(out);
        }
        // Scans and confirmations run outside the directory lock. Re-evaluate
        // a competing mutation against current state before reporting success.
        let (lock, current) = store_at(&dir)?;
        if serde_json::to_vec(&current)? == before {
            save(&dir, &lock, &db)?;
            return Ok(out);
        }
    }
    Err(super::refuse(
        "busy",
        io::Error::other("Flow ledger changed repeatedly; retry the command"),
    ))
}

/// The pane this process was started in and the process id of the server that owns it,
/// as that server exported them: `TMUX_PANE`, and the middle field of `TMUX`.
fn calling_pane() -> Option<(String, u32)> {
    let pane = std::env::var("TMUX_PANE").ok()?;
    let server = std::env::var("TMUX")
        .ok()?
        .rsplit(',')
        .nth(1)?
        .parse::<u32>()
        .ok()?;
    Some((pane, server))
}

/// #43: the verifier is the worker enrolled on the calling pane, not a name typed on the
/// command line. ACTOR only selects among that pane's own enrollments.
fn verifier<'a>(
    workers: &'a [Worker],
    job: &Job,
    actor: &str,
    caller: Option<&(String, u32)>,
) -> io::Result<&'a Worker> {
    let (pane, server) =
        caller.ok_or_else(|| io::Error::other("verify must run in an enrolled pane"))?;
    let here: Vec<&Worker> = workers
        .iter()
        .filter(|w| w.project == job.project && w.pin.server == *server && w.pin.id() == *pane)
        .collect();
    // The pane that did the work, or one also enrolled as its worker or origin, is the writer.
    let worked_here = job
        .pin
        .as_ref()
        .is_some_and(|p| p.server == *server && p.id() == *pane);
    let alias = here
        .iter()
        .any(|w| w.name == job.worker || w.name == job.origin);
    check(
        !worked_here && !alias,
        "a task cannot be verified from its own pane",
    )?;
    here.into_iter()
        .find(|w| w.name == actor)
        .ok_or_else(|| io::Error::other("verifier is not enrolled on the calling pane"))
}

/// Actions that address one task: `ACTION ID ...` (see HELP).
const TASK_ACTIONS: [&str; 13] = [
    "show",
    "read",
    "seen",
    "accept",
    "decline",
    "started",
    "heartbeat",
    "cancel",
    "stopped",
    "verify",
    "ask",
    "answer",
    "result",
];

fn evaluate(mux: &Mux, project: &str, args: &[&str], db: &mut Store) -> io::Result<Value> {
    let at = now();
    let out = match args {
        ["enroll", name, skill, pane] => {
            session_name(name)?;
            session_name(skill)?;
            check(*name != "system", "reserved worker name")?;
            let rows = inventory(mux)?.panes;
            let mut matched = rows.iter().filter(|r| r.available && r.pin.id() == *pane);
            let row = matched
                .next()
                .ok_or_else(|| super::refuse("unavailable", io::Error::other("no live pane")))?;
            check(matched.next().is_none(), "ambiguous linked pane")?;
            check(
                !db.jobs
                    .iter()
                    .any(|j| j.project == project && j.worker == *name && j.holds_slot()),
                "worker has an active task",
            )?;
            check_target(mux, &row.pin).map_err(|e| super::refuse("unavailable", e))?;
            db.workers
                .retain(|w| w.project != project || w.name != *name);
            let w = Worker {
                project: project.into(),
                name: name.to_string(),
                skill: skill.to_string(),
                pin: row.pin.clone(),
                enabled: true,
            };
            let reply = json!(&w);
            db.workers.push(w);
            reply
        }
        [op @ ("pause" | "resume"), name] => {
            let w = db
                .workers
                .iter_mut()
                .find(|w| w.project == project && w.name == *name)
                .ok_or_else(|| io::Error::other("unknown worker"))?;
            if *op == "resume" {
                check_target(mux, &w.pin).map_err(|e| super::refuse("unavailable", e))?;
            }
            w.enabled = *op == "resume";
            json!(w)
        }
        ["retry", old, owner, attempt, id] => {
            session_name(id)?;
            let original = db
                .jobs
                .iter()
                .find(|j| j.project == project && j.id == *old)
                .ok_or_else(|| io::Error::other("unknown original task"))?;
            check(
                original.origin == *owner
                    && original.attempt.to_string() == *attempt
                    && (matches!(original.state, Cancelled | Declined)
                        || (original.state == Verified && original.outcome != "ok")),
                "retry requires the origin and a closed unsuccessful attempt",
            )?;
            if let Some(existing) = db.jobs.iter().find(|j| {
                j.project == project && (j.id == *id || j.previous.as_deref() == Some(old))
            }) {
                check(
                    existing.id == *id && existing.previous.as_deref() == Some(old),
                    "conflicting retry",
                )
                .map_err(|e| super::refuse("conflict", e))?;
                return Ok(existing.reply());
            }
            let mut job = Job::new(project, id, owner, &original.skill, &original.title, at);
            job.previous = Some(old.to_string());
            job.attempt = original
                .attempt
                .checked_add(1)
                .ok_or_else(|| io::Error::other("attempt overflow"))?;
            db.jobs.push(job);
            db.dispatch(project, &db.scan(mux, project), mux)?;
            db.jobs.last().map(Job::reply).into()
        }
        ["submit", id, origin, skill, title] => {
            session_name(id)?;
            session_name(origin)?;
            session_name(skill)?;
            text(title, 120)?;
            check(*origin != "system", "reserved origin")?;
            if let Some(j) = db.jobs.iter().find(|j| j.project == project && j.id == *id) {
                check(
                    j.previous.is_none()
                        && j.origin == *origin
                        && j.skill == *skill
                        && j.title == *title,
                    "request ID conflict",
                )
                .map_err(|e| super::refuse("conflict", e))?;
                return Ok(j.reply());
            }
            db.jobs
                .push(Job::new(project, id, origin, skill, title, at));
            db.dispatch(project, &db.scan(mux, project), mux)?;
            db.jobs.last().map(Job::reply).into()
        }
        [op @ ("status" | "tick")] => {
            let scan = db.scan(mux, project);
            if *op == "status" {
                return Ok(db.report(project, &scan));
            }
            for j in db.jobs.iter_mut().filter(|j| j.project == project) {
                j.tick(at);
            }
            db.dispatch(project, &scan, mux)?;
            db.report(project, &scan)
        }
        ["mail", name] => {
            session_name(name)?;
            return Ok(db.mail(project, name, at));
        }
        ["quiet", name, from, to] => {
            session_name(name)?;
            let hours = [from.parse().unwrap_or(24), to.parse().unwrap_or(24)];
            check(hours.iter().all(|h| *h < 24), "expected UTC hours 0 to 23")?;
            db.quiet.insert(format!("{project}/{name}"), hours);
            json!(hours)
        }
        ["jump", name] => {
            let w = db
                .workers
                .iter()
                .find(|w| w.project == project && w.name == *name)
                .ok_or_else(|| io::Error::other("unknown worker"))?;
            check_target(mux, &w.pin)?;
            let mut selected = mux.clone();
            selected.anchor = Some(format!("${}:", w.pin.session));
            selected.focus(&w.pin.id())?;
            return Ok(json!({"pane":w.pin.id()}));
        }
        // Only per-task actions look a task up. A known command with the wrong
        // number of arguments, or an unknown command, prints usage (#63).
        [op, id, rest @ ..] if TASK_ACTIONS.contains(op) => {
            let j = db
                .jobs
                .iter_mut()
                .find(|j| j.project == project && j.id == *id)
                .ok_or_else(|| io::Error::other("unknown task in project"))?;
            match (*op, rest) {
                ("show", []) => return Ok(j.reply()),
                ("read", [actor, seq]) => {
                    let n = seq.parse::<usize>().unwrap_or(0);
                    check(
                        j.events.iter().any(|e| e.to == *actor && e.seq == n),
                        "no such notification",
                    )?;
                    let last = j.read.entry(actor.to_string()).or_default();
                    *last = (*last).max(n);
                }
                (_, [actor, attempt, params @ ..]) => {
                    let w = db.workers.iter().find(|w| {
                        w.project == project && w.name == *actor && Some(&w.pin) == j.pin.as_ref()
                    });
                    // Before the look at the pane: who has started is busy, and would read that it is not idle.
                    if params.is_empty() && j.repeats(op, actor, attempt, w.is_some()) {
                        let e = io::Error::other("this step is recorded already; look with show");
                        return Err(super::refuse("repeated", e));
                    }
                    if matches!(*op, "started" | "accept") {
                        let w = w.ok_or_else(|| io::Error::other("worker changed"))?;
                        check(w.confirm(mux), "worker no longer idle or permitted")?;
                    }
                    if *op == "verify" {
                        // #43: identity comes from the calling pane, which must still be
                        // the enrolled one; the name alone is not trusted.
                        let w = verifier(&db.workers, j, actor, calling_pane().as_ref())?;
                        check_target(mux, &w.pin)?;
                    }
                    j.advance(op, actor, attempt, params, now())?;
                }
                _ => return Err(io::Error::other(HELP)),
            }
            j.reply()
        }
        _ => return Err(io::Error::other(HELP)),
    };
    Ok(out)
}

// The only autonomous action is an explicitly enrolled, read-only inventory.
// Work is never constructed from a title, answer or result.
fn inventory_once(mux: &Mux, project: &str, name: &str) -> io::Result<()> {
    let dir = journal::directory()?;
    let (lock, mut db) = store_at(&dir)?;
    drop(lock);
    let before = serde_json::to_vec(&db)?;
    let w = db
        .workers
        .iter()
        .find(|w| w.project == project && w.name == name && w.skill == "inventory")
        .ok_or_else(|| io::Error::other("serve requires an enrolled inventory worker"))?;
    check(w.enabled, "worker paused")?;
    let Some(j) = db.jobs.iter_mut().find(|j| {
        j.project == project && j.worker == name && j.skill == "inventory" && j.state == Recorded
    }) else {
        return Ok(());
    };
    let pin = w.pin.clone();
    if j.pin.as_ref() != Some(&pin) || !w.confirm(mux) {
        return Ok(());
    }
    let attempt = j.attempt.to_string();
    let id = j.id.clone();
    for action in ["seen", "accept", "started"] {
        j.advance(action, name, &attempt, &[], now())?;
    }
    let (lock, current) = store_at(&dir)?;
    if serde_json::to_vec(&current)? != before {
        return Ok(());
    }
    save(&dir, &lock, &db)?;
    drop(lock);
    let result = inventory(mux).and_then(|snap| {
        check_target(mux, &pin)?;
        Ok(format!("{} panes observed", snap.panes.len()))
    });
    let (status, summary) = match result {
        Ok(s) => ("ok", s),
        Err(_) => ("failed", "Inventory unavailable".to_owned()),
    };
    execute(
        mux,
        project,
        &[
            "result",
            &id,
            name,
            &attempt,
            status,
            &summary,
            &format!("pane/{}@{}", pin.encode(), now()),
        ],
    )?;
    Ok(())
}

fn monitor(mux: &Mux, project: &str, mode: &str, name: &str, seconds: &str) -> io::Result<()> {
    session_name(name)?;
    let duration = seconds.parse::<u64>().unwrap_or(0);
    check((1..=3600).contains(&duration), "choose 1 to 3600 seconds")?;
    if mode == "serve" {
        let (_lock, db) = store_at(&journal::directory()?)?;
        check(
            db.workers.iter().any(|w| {
                w.project == project && w.name == name && w.enabled && w.skill == "inventory"
            }),
            "serve requires an enabled inventory worker",
        )?;
    }
    let end = Instant::now() + Duration::from_secs(duration);
    let mut announced = std::collections::HashSet::new();
    while Instant::now() < end {
        execute(mux, project, &["tick"])?;
        if mode == "serve" && Instant::now() < end {
            inventory_once(mux, project, name)?;
        }
        let mail = execute(mux, project, &["mail", name])?;
        if mail["quiet"] == false {
            for item in mail["items"].as_array().unwrap() {
                let key = (item["id"].to_string(), item["event"]["seq"].as_u64());
                if announced.insert(key) {
                    writeln!(io::stdout().lock(), "{item}")?;
                }
            }
        }
        thread::sleep(Duration::from_secs(1).min(end.saturating_duration_since(Instant::now())));
    }
    Ok(())
}
/// The state for a person. A review without a version does not read like a checked version.
fn state_word(job: &Value) -> String {
    if job["review"] == NO_VERSION {
        "reviewed".into()
    } else {
        super::clean(job["state"].as_str().unwrap_or(""))
    }
}
/// A time span for a person: 42 s, 14 min, 3 h, 2 d.
fn span(ms: u64) -> String {
    match ms / 1000 {
        s @ 0..60 => format!("{s} s"),
        s @ 60..3600 => format!("{} min", s / 60),
        s @ 3600..86400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86400),
    }
}
fn display(data: &Value) -> io::Result<()> {
    render(&mut io::stdout().lock(), data)
}
fn render(out: &mut impl Write, data: &Value) -> io::Result<()> {
    let s = |v: &Value| super::clean(v.as_str().unwrap_or(""));
    writeln!(
        out,
        "KOVAN  /  {}\n\n  WORKER        STATUS       MAIL   SKILL",
        s(&data["project"])
    )?;
    for w in data["workers"]
        .as_array()
        .ok_or_else(|| io::Error::other("no worker list"))?
    {
        let mark = if w["eligible"] == true { "+" } else { " " };
        writeln!(
            out,
            "{mark} {:<13} {:<12} {:>4}   {}",
            s(&w["name"]),
            s(&w["state"]),
            w["unread"].to_string(),
            s(&w["skill"])
        )?;
    }
    writeln!(
        out,
        "\n  TASK          STATE         OWNER          SERVER     TITLE"
    )?;
    for j in data["jobs"]
        .as_array()
        .ok_or_else(|| io::Error::other("no task list"))?
    {
        let state = if j["overdue"] == true {
            "overdue".to_string()
        } else {
            state_word(j)
        };
        // #42: a task with no recorded server prints "-", never a guessed one.
        let server = j["server"]
            .as_u64()
            .map_or_else(|| "-".to_string(), |n| n.to_string());
        writeln!(
            out,
            "  {:<13} {:<13} {:<14} {:<10} {}",
            s(&j["id"]),
            state,
            s(&j["worker"]),
            server,
            s(&j["title"])
        )?;
    }
    // Missing from an older coordinator.
    let waiting = data["waiting"].as_array().map_or(&[][..], Vec::as_slice);
    if !waiting.is_empty() {
        writeln!(
            out,
            "\n  WAITS FOR                 SINCE    TASK          TITLE"
        )?;
    }
    for w in waiting {
        let whom = match (s(&w["role"]).as_str(), s(&w["name"]).as_str()) {
            ("worker", "") => format!("a worker for {}", s(&w["skill"])),
            (role, "") => format!("a {role}"),
            (role, name) => format!("{role} {name}"),
        };
        writeln!(
            out,
            "  {whom:<25} {:<8} {:<13} {}",
            span(w["for_ms"].as_u64().unwrap_or_default()),
            s(&w["id"]),
            s(&w["title"])
        )?;
    }
    Ok(())
}
/// The "refused" value of a remote reply: the reason code when the refusal carries one (#59),
/// else the error kind as before. An unknown reason stays unknown.
fn refusal_code(e: &io::Error) -> String {
    match super::reason(e) {
        Some(code) => code.to_owned(),
        None => e.kind().to_string(),
    }
}
/// What the caller is told. Only the four known codes say more; any other value, including
/// an older coordinator's, keeps the unspecific text.
fn refusal_text(code: Option<&str>) -> &'static str {
    match code {
        Some("conflict") => "coordinator refused request: conflict; do not retry it unchanged",
        Some("busy") => "coordinator refused request: busy; retry the same command",
        Some("unavailable") => "coordinator refused request: unavailable; check the pane first",
        Some("repeated") => {
            "coordinator refused request: repeated; this step is recorded already, look with show"
        }
        _ => "coordinator refused request",
    }
}
pub(super) fn receive(mux: &Mux) -> io::Result<()> {
    let args: Vec<String> = serde_json::from_reader(io::stdin().lock().take(16384))?;
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let [project, cmd @ ..] = words.as_slice() else {
        return Err(io::Error::other(HELP));
    };
    check(!matches!(cmd.first(), Some(&"jump")), "focus is local only")?;
    // #43: a relayed request has no calling pane, so it cannot name a verifier.
    check(
        !matches!(cmd.first(), Some(&"verify")),
        "verify is local only",
    )?;
    check(
        !cmd.first().is_some_and(|op| claims::is_claim_command(op)),
        "claim and release are local only",
    )?;
    let result = execute(mux, project, cmd);
    let mut value = match result {
        Ok(row) => json!({"version":1,"reply":row}),
        Err(e) => json!({"version":1,"refused":refusal_code(&e)}),
    };
    value["request"] = json!(args);
    serde_json::to_writer(io::stdout().lock(), &value)?;
    Ok(())
}
pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return Ok(());
    }
    let (host, args) = if let ["--via", file, name, rest @ ..] = args {
        let h = load(file)?
            .into_iter()
            .find(|m| m.name == *name)
            .ok_or_else(|| io::Error::other("unknown coordinator"))?;
        (Some(h), rest)
    } else {
        (None, args)
    };
    let [project, action @ ..] = args else {
        return Err(io::Error::other(HELP));
    };
    let desk = action == ["desk"];
    if desk && host.is_none() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return desk::run(project, |cmd| execute(mux, project, cmd));
    }
    let action = if desk { &["status"][..] } else { action };
    let data = if let Some(host) = host {
        let input = serde_json::to_vec(&[&[*project], action].concat())?;
        check(input.len() < 16384, "oversized request")?;
        let unknown =
            || io::Error::other("delivery unconfirmed; inspect the same task ID before retrying");
        let receipt = host
            .request("machine-flow", None, Some(input.clone()))
            .map_err(|_| unknown())?;
        let mut v: Value = serde_json::from_slice(&receipt).map_err(|_| unknown())?;
        if v["version"] != 1 || serde_json::to_vec(&v["request"])? != input {
            return Err(unknown());
        }
        if let Some(code) = v.get("refused") {
            return Err(io::Error::other(refusal_text(code.as_str())));
        }
        if v.get("reply").is_none() {
            return Err(unknown());
        }
        let reply = v["reply"].take();
        if matches!(
            action.first(),
            Some(
                &("submit"
                    | "retry"
                    | "show"
                    | "seen"
                    | "read"
                    | "accept"
                    | "decline"
                    | "started"
                    | "heartbeat"
                    | "ask"
                    | "answer"
                    | "cancel"
                    | "stopped"
                    | "verify"
                    | "result")
            )
        ) {
            let id = if action[0] == "retry" {
                action.last()
            } else {
                action.get(1)
            };
            if reply["project"] != *project || reply["id"].as_str() != id.copied() {
                return Err(unknown());
            }
        }
        reply
    } else if let [mode @ ("watch" | "serve"), name, seconds] = action {
        return monitor(mux, project, mode, name, seconds);
    } else {
        execute(mux, project, action)?
    };
    if desk {
        display(&data)
    } else {
        writeln!(io::stdout().lock(), "{data}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrong_arity_and_unknown_actions_print_usage() {
        // #63: these fell into the per-task arm and reported "unknown task in project".
        let mux = Mux {
            socket: vec!["-S".into(), "/dev/null/flow-usage-test".into()],
            anchor: None,
        };
        for args in [
            &["submit", "x"][..],
            &["retry", "old", "owner"],
            &["quiet", "reader"],
            &["enroll", "reader", "review"],
            &["pause", "reader", "extra"],
            &["mail", "reader", "extra"],
            &["frobnicate", "x"],
        ] {
            let mut db = Store::default();
            let error = evaluate(&mux, "studio", args, &mut db).unwrap_err();
            assert_eq!(error.to_string(), HELP, "{args:?}");
        }
        // A per-task action on a missing task still says so.
        let mut db = Store::default();
        let error = evaluate(&mux, "studio", &["show", "x"], &mut db).unwrap_err();
        assert_eq!(error.to_string(), "unknown task in project");
    }
    #[test]
    fn a_remote_refusal_carries_its_reason() {
        // #59: every refusal reached the caller as "coordinator refused request".
        let mux = Mux {
            socket: vec!["-S".into(), "/dev/null/flow-refusal-test".into()],
            anchor: None,
        };
        let mut db = Store::default();
        db.jobs
            .push(Job::new("studio", "docs", "author", "review", "done", 1));
        let same = ["submit", "docs", "author", "review", "done"];
        assert!(evaluate(&mux, "studio", &same, &mut db).is_ok());
        let changed = ["submit", "docs", "author", "review", "partial result"];
        let error = evaluate(&mux, "studio", &changed, &mut db).unwrap_err();
        assert_eq!(error.to_string(), "request ID conflict");
        assert_eq!(refusal_code(&error), "conflict");
        // A worker that repeats a result with other content is told the same.
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        job.advance("result", "reader", "1", &["ok", "done", "ref"], 6)
            .unwrap();
        let error = job
            .advance("result", "reader", "1", &["failed", "done", "ref"], 7)
            .unwrap_err();
        assert_eq!(error.to_string(), "conflicting result");
        assert_eq!(refusal_code(&error), "conflict");
        for code in ["conflict", "busy", "unavailable", "repeated"] {
            let tagged = super::super::refuse(code, io::Error::other("x"));
            assert_eq!(refusal_code(&tagged), code);
            assert_ne!(refusal_text(Some(code)), refusal_text(None));
            assert!(refusal_text(Some(code)).contains(code));
        }
        // No code: the old value on the wire and the old text for the caller.
        let plain = evaluate(&mux, "studio", &["show", "x"], &mut db).unwrap_err();
        assert_eq!(refusal_code(&plain), plain.kind().to_string());
        assert_eq!(
            refusal_text(Some("other error")),
            "coordinator refused request"
        );
        assert_eq!(refusal_text(None), "coordinator refused request");
    }
    #[test]
    fn a_step_that_is_recorded_already_says_so_to_its_own_actor_alone() {
        // No server answers here, so each look at a pane fails: the word has to come before it.
        let mux = Mux {
            socket: vec!["-S".into(), "/dev/null/flow-repeat-test".into()],
            anchor: None,
        };
        fn code(mux: &Mux, db: &mut Store, words: &[&str]) -> String {
            refusal_code(&evaluate(mux, "studio", words, db).unwrap_err())
        }
        let plain = io::Error::other("").kind().to_string();
        let mut worker = reader();
        worker.pin = Pin::parse("1.2.3.4.5.6").unwrap();
        let mut db = Store::default();
        db.workers.push(worker);
        db.workers.push(Worker {
            name: "stranger".into(),
            ..reader()
        });
        // The heartbeat of this job is of 1970, so nothing but the word can be the reason of an answer.
        db.jobs.push(accepted());
        for step in ["seen", "accept"] {
            assert_eq!(
                code(&mux, &mut db, &[step, "docs", "reader", "1"]),
                "repeated"
            );
            // Another name, also an enrolled one, the origin, another attempt, one word more, another task.
            for words in [
                vec![step, "docs", "stranger", "1"],
                vec![step, "docs", "nobody", "1"],
                vec![step, "docs", "author", "1"],
                vec![step, "docs", "reader", "2"],
                vec![step, "docs", "reader", "1", "more"],
                vec![step, "other", "reader", "1"],
            ] {
                assert_eq!(code(&mux, &mut db, &words), plain, "{words:?}");
            }
        }
        // Not taken yet: whatever refuses it, it is not this word.
        for step in ["started", "decline", "stopped"] {
            assert_ne!(
                code(&mux, &mut db, &[step, "docs", "reader", "1"]),
                "repeated"
            );
        }
        // The last answers have marked the old job as stalled, now. It goes on from there.
        let at = now();
        db.jobs[0]
            .advance("started", "reader", "1", &[], at)
            .unwrap();
        let events = db.jobs[0].events.len();
        assert_eq!(
            code(&mux, &mut db, &["started", "docs", "reader", "1"]),
            "repeated"
        );
        // A repeated result is no error, and it still is the same answer.
        db.jobs[0]
            .advance("result", "reader", "1", &["ok", "Done", "ref"], at)
            .unwrap();
        let again = ["result", "docs", "reader", "1", "ok", "Done", "ref"];
        assert!(evaluate(&mux, "studio", &again, &mut db).is_ok());
        assert_eq!(db.jobs[0].events.len(), events + 1);
        // The worker is enrolled on another pane now: it is not the one that has done it.
        db.workers[0].pin = Pin::parse("1.2.3.4.9.6").unwrap();
        for step in ["seen", "accept", "started"] {
            assert_eq!(code(&mux, &mut db, &[step, "docs", "reader", "1"]), plain);
        }
        // The origin's own step, and nobody else's.
        db.jobs
            .push(Job::new("studio", "notes", "author", "review", "Notes", 1));
        assert!(evaluate(&mux, "studio", &["cancel", "notes", "author", "1"], &mut db).is_ok());
        assert_eq!(
            code(&mux, &mut db, &["cancel", "notes", "author", "1"]),
            "repeated"
        );
        assert_eq!(
            code(&mux, &mut db, &["cancel", "notes", "reader", "1"]),
            plain
        );
    }
    #[test]
    fn the_status_says_who_waits_for_whom_oldest_first() {
        const MIN: u64 = 60_000;
        let result: &[&str] = &["ok", "done", "ref"];
        let start = ("started", "reader", &[][..], 5);
        // "reader" has accepted, and then these steps.
        let with = |id: &str, steps: &[(&str, &str, &[&str], u64)]| {
            let mut job = accepted();
            job.id = id.into();
            for (op, actor, args, at) in steps {
                job.advance(op, actor, "1", args, *at).unwrap();
            }
            job
        };
        let mut offer = accepted();
        (offer.id, offer.state) = ("offer".into(), Recorded);
        offer.events.truncate(2);
        offer.events[1].at_ms = 8;
        offer.heartbeat_ms = 0;
        offer.advance("seen", "reader", "1", &[], 3 * MIN).unwrap();
        let queued = Job::new("studio", "queued", "author", "review", "Docs", 3 * MIN);
        let mut elsewhere = with("elsewhere", &[]);
        elsewhere.project = "other".into();
        let jobs = vec![
            with("works", &[start, ("heartbeat", "reader", &[], 2 * MIN)]),
            with("asks", &[start, ("ask", "reader", &["Which?"], 2 * MIN)]),
            with("done", &[start, ("result", "reader", result, MIN)]),
            queued,
            offer,
            with("taken", &[]),
            with("stops", &[start, ("cancel", "author", &[], 3 * MIN + 1)]),
            with(
                "closed",
                &[
                    start,
                    ("result", "reader", result, 6),
                    ("verify", "judge", &[], 7),
                ],
            ),
            elsewhere,
        ];
        let mut db = Store {
            jobs,
            ..Store::default()
        };
        let rows = |db: &Store, at| -> Vec<String> {
            let row = |w: &Value| {
                let text = format!("{} {} {} {}", w["id"], w["role"], w["name"], w["since_ms"]);
                text.replace('"', "")
            };
            db.waiting("studio", at).iter().map(row).collect()
        };
        let expected = [
            "taken worker reader 4",
            "offer worker reader 8",
            "done reviewer null 60000",
            "asks origin author 120000",
            "queued worker null 180000",
            "stops worker reader 180001",
        ];
        assert_eq!(rows(&db, 4 * MIN), expected);
        let data = json!({"project":"studio","workers":[],"jobs":[],"waiting":db.waiting("studio", 5 * MIN)});
        let text = |data: &Value| {
            let mut text = Vec::new();
            render(&mut text, data).unwrap();
            String::from_utf8(text).unwrap()
        };
        let shown = text(&data);
        for line in [
            "  worker reader             4 min    taken         Docs",
            "  a reviewer                4 min    done          Docs",
            "  origin author             3 min    asks          Docs",
            "  a worker for review       2 min    queued        Docs",
        ] {
            assert!(shown.contains(line), "{shown}");
        }
        // Work without a sign of life for the lease waits for its worker, since the last sign,
        // before a tick has called it stalled and after it.
        let late = 2 * MIN + LEASE;
        let works = "works worker reader 120000".to_string();
        assert!(!rows(&db, late - 1).contains(&works));
        assert!(rows(&db, late).contains(&works));
        for job in &mut db.jobs {
            job.tick(late);
        }
        assert!(rows(&db, late).contains(&works));
        // A clock that was set back gives no huge number.
        assert!(db.waiting("studio", 0).iter().all(|w| w["for_ms"] == 0));
        // An older coordinator sends no list, and an empty one needs no heading.
        for data in [
            json!({"project":"studio","workers":[],"jobs":[]}),
            json!({"project":"studio","workers":[],"jobs":[],"waiting":[]}),
        ] {
            assert!(!text(&data).contains("WAITS FOR"));
        }
        let spans = [59_999, 60_000, 3_599_999, 3_600_000, 86_399_999, 86_400_000].map(span);
        assert_eq!(spans, ["59 s", "1 min", "59 min", "1 h", "23 h", "1 d"]);
    }
    #[test]
    fn a_review_is_for_the_version_of_the_result() {
        let result = |word: Option<&'static str>| {
            let mut job = accepted();
            job.advance("started", "reader", "1", &[], 5).unwrap();
            let args = ["ok", "done", "ref", "--subject", word.unwrap_or("")];
            let n = if word.is_some() { 5 } else { 3 };
            job.advance("result", "reader", "1", &args[..n], 6).unwrap();
            job
        };
        let mut job = result(Some("tree-1"));
        // The same result again is the same only for the same version.
        for (args, same) in [
            (&["ok", "done", "ref", "--subject", "tree-1"][..], true),
            (&["ok", "done", "ref", "--subject", "tree-2"], false),
            (&["ok", "done", "ref"], false),
        ] {
            assert_eq!(job.advance("result", "reader", "1", args, 7).is_ok(), same);
        }
        assert_eq!(job.reply()["review"], "none");
        let before = json!(job);
        for (args, why) in [
            (&["--subject", "tree-2"][..], "another version"),
            (&[], "--subject"),
            (&["--subject", ""], "printable"),
            (&["--subject", &"x".repeat(129)], "printable"),
            (&["--subject"], "wrong actor, arguments"),
        ] {
            let error = job.advance("verify", "judge", "1", args, 8).unwrap_err();
            assert!(error.to_string().contains(why), "{args:?}: {error}");
        }
        assert_eq!(json!(job), before);
        let checked = &["--subject", "tree-1"];
        job.advance("verify", "judge", "1", checked, 9).unwrap();
        assert_eq!(job.events.last().unwrap().body, "tree-1");
        let shown = job.reply();
        assert_eq!(
            (&shown["review"], &shown["subject"]),
            (&json!("subject"), &json!("tree-1"))
        );
        assert_eq!(state_word(&shown), "verified");
        // A result without a version cannot get one from the reviewer.
        let mut job = result(None);
        assert!(job.advance("verify", "judge", "1", checked, 9).is_err());
        job.advance("verify", "judge", "1", &[], 9).unwrap();
        let shown = job.reply();
        assert_eq!(
            (&shown["state"], &shown["review"]),
            (&json!("verified"), &json!(NO_VERSION))
        );
        assert_eq!(state_word(&shown), "reviewed");
    }
    /// What 0.9.0-alpha.5 writes back: the fields that it knows, and nothing else.
    fn rewritten_by_an_older_kovan(job: &Job) -> Job {
        let keep = |value: &Value, names: &str| -> Value {
            let of = value.as_object().unwrap();
            let known = names.split(' ').map(|n| (n.to_string(), of[n].clone()));
            Value::Object(known.collect())
        };
        let whole = json!(job);
        let mut old = keep(
            &whole,
            "project id origin skill title worker pin attempt previous state events read heartbeat_ms outcome evidence summary",
        );
        let events = whole["events"].as_array().unwrap();
        old["events"] = events
            .iter()
            .map(|e| keep(e, "seq at_ms kind actor to body"))
            .collect();
        serde_json::from_value(old).unwrap()
    }
    #[test]
    fn an_older_kovan_that_writes_the_journal_keeps_the_version() {
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        let named = &["ok", "done", "ref", "--subject", "tree-1"];
        job.advance("result", "reader", "1", named, 6).unwrap();
        let mut job = rewritten_by_an_older_kovan(&job);
        assert_eq!(job.reply()["subject"], "tree-1");
        // The rule still stands after it.
        assert!(job.advance("verify", "judge", "1", &[], 7).is_err());
        let other = &["--subject", "tree-2"];
        assert!(job.advance("verify", "judge", "1", other, 7).is_err());
        assert_eq!(job.reply()["review"], "none");
        // An older KOVAN records a review without asking for the version.
        let mut blind = rewritten_by_an_older_kovan(&job);
        blind.state = Verified;
        blind.event(8, "verified", "judge", "author", "");
        let shown = blind.reply();
        assert_eq!(
            (&shown["review"], &shown["subject"]),
            (&json!(NO_VERSION), &json!("tree-1"))
        );
        assert_eq!(state_word(&shown), "reviewed");
        job.advance("verify", "judge", "1", &["--subject", "tree-1"], 8)
            .unwrap();
        assert_eq!(
            rewritten_by_an_older_kovan(&job).reply()["review"],
            "subject"
        );
    }
    #[test]
    fn a_thread_that_contradicts_itself_is_for_no_version() {
        let named = |also: fn(&mut Job)| {
            let mut job = accepted();
            job.advance("started", "reader", "1", &[], 5).unwrap();
            let args = &["ok", "done", "ref", "--subject", "tree-1"];
            job.advance("result", "reader", "1", args, 6).unwrap();
            also(&mut job);
            job
        };
        let cases: [fn(&mut Job); 4] = [
            |job| job.event(7, SUBJECT, "reader", "", "tree-2"),
            |job| job.events.last_mut().unwrap().actor = "judge".into(),
            |job| job.events.last_mut().unwrap().body.clear(),
            |job| {
                let n = job.events.len();
                job.events.swap(n - 1, n - 2);
            },
        ];
        for also in cases {
            let mut job = named(also);
            for args in [&["--subject", "tree-1"][..], &["--subject", "tree-2"], &[]] {
                assert!(job.advance("verify", "judge", "1", args, 9).is_err());
            }
            assert_eq!(job.reply()["subject"], Value::Null);
            job.state = Verified;
            job.event(9, "verified", "judge", "author", "tree-1");
            assert_eq!(job.reply()["review"], NO_VERSION);
        }
    }
    #[test]
    fn a_journal_from_before_has_no_version() {
        let mut job = reviewed();
        job.advance("verify", "judge", "1", &[], 9).unwrap();
        assert!(json!(job).get("subject").is_none());
        assert_eq!(job.reply()["review"], NO_VERSION);
        // Other actions do not take the option.
        let mut job = accepted();
        assert!(job
            .advance("started", "reader", "1", &["--subject", "a"], 5)
            .is_err());
    }
    fn accepted() -> Job {
        let mut job = Job::new("studio", "docs", "author", "review", "Docs", 1);
        job.assign(
            &Worker {
                project: "studio".into(),
                name: "reader".into(),
                skill: "review".into(),
                pin: Pin::parse("1.2.3.4.5.6").unwrap(),
                enabled: true,
            },
            2,
        );
        job.advance("seen", "reader", "1", &[], 3).unwrap();
        job.advance("accept", "reader", "1", &[], 4).unwrap();
        job
    }
    fn reviewed() -> Job {
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        job.advance("result", "reader", "1", &["ok", "Reviewed", "ref"], 6)
            .unwrap();
        job
    }
    #[test]
    fn a_name_on_the_command_line_is_not_a_verifier() {
        // #43: any third name used to be accepted. Nobody is enrolled here, so no calling
        // pane can be the verifier and the socket is never contacted.
        let mux = Mux {
            socket: vec!["-S".into(), "/dev/null/flow-verify-test".into()],
            anchor: None,
        };
        let mut db = Store::default();
        db.jobs.push(reviewed());
        let verify = ["verify", "docs", "checker", "1"];
        assert!(evaluate(&mux, "studio", &verify, &mut db).is_err());
        assert_eq!(db.jobs[0].state, Result);
    }
    #[test]
    fn the_verifier_is_the_worker_enrolled_on_the_calling_pane() {
        fn refusal(workers: &[Worker], job: &Job, actor: &str, pane: &str, server: u32) -> String {
            verifier(workers, job, actor, Some(&(pane.to_string(), server)))
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        }
        const OWN: &str = "a task cannot be verified from its own pane";
        const STRANGER: &str = "verifier is not enrolled on the calling pane";
        let enrolled = |name: &str, pin: &str| Worker {
            project: "studio".into(),
            name: name.into(),
            skill: "review".into(),
            pin: Pin::parse(pin).unwrap(),
            enabled: true,
        };
        // The work ran on pane %5 of server 1; "checker" is enrolled on %7 of that server.
        let job = reviewed();
        let mut workers = vec![
            enrolled("reader", "1.2.3.4.5.6"),
            enrolled("checker", "1.2.3.4.7.8"),
        ];
        let checker = ("%7".to_string(), 1u32);
        let verified = verifier(&workers, &job, "checker", Some(&checker));
        assert_eq!(verified.ok().map(|w| w.name.as_str()), Some("checker"));
        // No calling pane, a pane that is not enrolled, the same pane id on another server,
        // or a name the calling pane is not enrolled under.
        assert!(verifier(&workers, &job, "checker", None).is_err());
        assert_eq!(refusal(&workers, &job, "checker", "%9", 1), STRANGER);
        assert_eq!(refusal(&workers, &job, "checker", "%7", 2), STRANGER);
        assert_eq!(refusal(&workers, &job, "auditor", "%7", 1), STRANGER);
        // The pane that did the work cannot verify it, under its own or a second name.
        assert_eq!(refusal(&workers, &job, "checker", "%5", 1), OWN);
        workers.push(enrolled("auditor", "1.2.3.4.5.6"));
        assert_eq!(refusal(&workers[1..], &job, "auditor", "%5", 1), OWN);
        // Nor can a pane that is also enrolled under the origin's name.
        workers.push(enrolled("author", "1.2.3.4.7.8"));
        assert_eq!(refusal(&workers, &job, "checker", "%7", 1), OWN);
    }
    #[test]
    fn an_expired_acceptance_cannot_supply_a_result_without_a_start() {
        let mut job = accepted();
        job.tick(4 + LEASE);
        assert_eq!(job.state, Uncertain);
        let before = serde_json::to_value(&job).unwrap();
        let error = job
            .advance(
                "result",
                "reader",
                "1",
                &["ok", "Reviewed", "ref"],
                5 + LEASE,
            )
            .unwrap_err();
        assert_eq!(error.to_string(), "missing worker start");
        assert_eq!(serde_json::to_value(&job).unwrap(), before);

        let mut started = accepted();
        started.advance("started", "reader", "1", &[], 5).unwrap();
        started.tick(5 + LEASE);
        assert_eq!(started.state, Uncertain);
        started
            .advance(
                "result",
                "reader",
                "1",
                &["ok", "Reviewed", "ref"],
                6 + LEASE,
            )
            .unwrap();
        assert_eq!(started.state, Result);
    }

    #[test]
    fn no_action_on_ambiguous_input() {
        let claude = "──────────────\n❯ \n──────────────\n? for shortcuts";
        assert!(empty_composer("claude", claude));
        assert!(!empty_composer(
            "claude",
            &claude.replace("❯ ", "❯ unfinished draft")
        ));
        let screen="› Ask Codex to do anything\nGPT-6.x Astra · demo · medium\n← to return · ? for shortcuts";
        assert!(empty_composer("codex", screen));
        let side = screen.replace("anything", "anything   │").replace(
            "← to return · ? for shortcuts",
            "← for agents · ^/ for side",
        );
        assert!(empty_composer("codex", &side));
        assert!(!empty_composer(
            "codex",
            &side.replace("anything", "anything draft")
        ));
        for changed in [
            format!("Queued messages\n{screen}"),
            screen.replace("anything", "anything  "),
            screen.replace("Ask Codex to do anything", "work in progress"),
        ] {
            assert!(!empty_composer("codex", &changed));
        }
        assert!(!empty_composer("unknown", screen));
    }
    #[test]
    fn late_start_recovers_an_expired_acceptance() {
        let mut job = accepted();
        let at = 4 + LEASE;
        job.advance("started", "reader", "1", &[], at).unwrap();
        assert_eq!(job.state, Running);
        assert_eq!(job.heartbeat_ms, at);
        let event = job.events.last().unwrap();
        assert_eq!(event.kind, "started");
        assert_eq!(event.body, "Recovered from stall");
    }
    #[test]
    fn heartbeat_recovers_a_stalled_job_only_once() {
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        job.tick(5 + LEASE);
        assert_eq!(job.state, Uncertain);
        let at = 6 + LEASE;
        job.advance("heartbeat", "reader", "1", &[], at).unwrap();
        assert_eq!(job.state, Running);
        assert_eq!(job.heartbeat_ms, at);
        let event = job.events.last().unwrap();
        assert_eq!(event.kind, "heartbeat");
        assert_eq!(event.body, "Recovered from stall");
        let count = job.events.len();
        job.advance("heartbeat", "reader", "1", &[], at + 1)
            .unwrap();
        assert_eq!(job.events.len(), count);
        job.advance("result", "reader", "1", &["ok", "done", "ref"], at + 2)
            .unwrap();
        assert_eq!(job.state, Result);
    }
    #[test]
    fn a_stalled_job_recovers_only_by_the_step_it_missed() {
        // Never started: heartbeat cannot skip the start, and its later start can deliver.
        let mut never = accepted();
        never.tick(4 + LEASE);
        assert!(never
            .advance("heartbeat", "reader", "1", &[], 5 + LEASE)
            .is_err());
        assert_eq!(never.state, Uncertain);
        never
            .advance("started", "reader", "1", &[], 6 + LEASE)
            .unwrap();
        never
            .advance("result", "reader", "1", &["ok", "done", "ref"], 7 + LEASE)
            .unwrap();
        assert_eq!(never.state, Result);
        // Started before: a second start is refused; only its heartbeat recovers.
        let mut ran = accepted();
        ran.advance("started", "reader", "1", &[], 5).unwrap();
        ran.tick(5 + LEASE);
        assert!(ran
            .advance("started", "reader", "1", &[], 6 + LEASE)
            .is_err());
        // Only the worker recovers a job.
        assert!(ran
            .advance("heartbeat", "author", "1", &[], 6 + LEASE)
            .is_err());
        assert_eq!(ran.state, Uncertain);
    }
    #[test]
    fn accepted_is_not_a_start() {
        let mut job = accepted();
        job.tick(4 + LEASE);
        assert_eq!(job.state, Uncertain);
        assert!(job
            .advance("accept", "reader", "1", &[], 5 + LEASE)
            .is_err());
        job.advance("cancel", "author", "1", &[], 6 + LEASE)
            .unwrap();
        assert_eq!(job.state, Cancelled);
        assert!(!job.holds_slot());
    }
    #[test]
    fn cancellation_releases_the_slot_after_a_full_lease() {
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        let cancel_at = 5 + LEASE;
        job.advance("cancel", "author", "1", &[], cancel_at)
            .unwrap();

        job.tick(cancel_at + LEASE - 1);
        assert_eq!(job.state, Cancelling);
        assert!(job.holds_slot());
        let before = job.events.len();

        job.tick(cancel_at + LEASE);
        assert_eq!(job.state, Cancelled);
        assert!(!job.holds_slot());
        job.tick(cancel_at + LEASE + 1);
        assert_eq!(job.events.len(), before + 1);
        let event = job.events.last().unwrap();
        assert_eq!(event.kind, "unconfirmed_stop");
        assert_eq!(event.actor, "system");
        assert_eq!(event.to, "author");
    }
    #[test]
    fn slow_job_alerts_once_and_late_result_cannot_reopen() {
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        job.advance("heartbeat", "reader", "1", &[], 4 + LEASE)
            .unwrap();
        job.tick(2 * LEASE + 3);
        assert_eq!(job.state, Running);
        job.tick(2 * LEASE + 4);
        job.tick(2 * LEASE + 5);
        assert_eq!(job.events.iter().filter(|e| e.kind == "stalled").count(), 1);
        assert!(job.holds_slot());
        job.advance("cancel", "author", "1", &[], 2 * LEASE + 6)
            .unwrap();
        assert_eq!(job.state, Cancelling);
        assert!(job.holds_slot());
        job.advance("stopped", "reader", "1", &[], 2 * LEASE + 7)
            .unwrap();
        job.advance(
            "result",
            "reader",
            "1",
            &["partial", "partial result", "log"],
            2 * LEASE + 8,
        )
        .unwrap();
        assert_eq!(job.state, Cancelled);
        assert_eq!(job.events.last().unwrap().kind, "late_result");
        assert!(!job.holds_slot());
    }
    fn reader() -> Worker {
        Worker {
            project: "studio".into(),
            name: "reader".into(),
            skill: "review".into(),
            pin: Pin::parse("7.2.3.4.5.6").unwrap(),
            enabled: true,
        }
    }
    fn two_tasks() -> Store {
        let reader = reader();
        let mut assigned = Job::new("studio", "docs", "author", "review", "Docs", 1);
        assigned.assign(&reader, 2);
        let mut db = Store::default();
        db.jobs.push(assigned);
        db.jobs
            .push(Job::new("studio", "notes", "author", "review", "Notes", 1));
        db
    }
    #[test]
    fn unopened_cancel_before_overdue_tick_sends_no_alert() {
        let mut db = two_tasks();
        let job = &mut db.jobs[0];
        job.advance("cancel", "author", "1", &[], LEASE + 3)
            .unwrap();
        job.tick(2 * LEASE);
        assert_eq!(job.state, Cancelled);
        assert!(!job.holds_slot());
        assert_eq!(
            job.events
                .iter()
                .map(|e| e.kind.as_str())
                .collect::<Vec<_>>(),
            ["submitted", "recorded", "cancel"]
        );
        assert_eq!(db.mail("studio", "author", 2 * LEASE)["unread"], 0);
    }

    #[test]
    fn unopened_late_accept_before_tick_sends_no_alert() {
        let mut db = two_tasks();
        let job = &mut db.jobs[0];
        job.advance("seen", "reader", "1", &[], 3).unwrap();
        job.advance("accept", "reader", "1", &[], LEASE + 3)
            .unwrap();
        job.tick(LEASE + 4);
        assert_eq!(job.state, Accepted);
        assert!(job.holds_slot());
        assert!(job.events.iter().all(|e| e.kind != "unopened"));
    }

    #[test]
    fn unopened_late_decline_before_tick_sends_no_alert() {
        let mut db = two_tasks();
        let job = &mut db.jobs[0];
        job.advance("decline", "reader", "1", &[], LEASE + 3)
            .unwrap();
        job.tick(2 * LEASE);
        assert_eq!(job.state, Declined);
        assert!(!job.holds_slot());
        assert!(job.events.iter().all(|e| e.kind != "unopened"));
    }

    #[test]
    fn unopened_recorded_offer_alerts_once() {
        check_unopened(Recorded);
    }
    #[test]
    fn unopened_seen_offer_alerts_once() {
        check_unopened(Seen);
    }
    fn check_unopened(state: State) {
        let mut db = two_tasks();
        let worker = reader();
        if state == Seen {
            db.jobs[0]
                .advance("seen", "reader", "1", &[], LEASE)
                .unwrap();
        }
        let count = db.jobs[0].events.len();
        db.jobs[0].tick(LEASE + 1);
        assert_eq!(db.jobs[0].events.len(), count);
        db.jobs[0].tick(LEASE + 2);
        assert_eq!(db.jobs[0].events.len(), count + 1);
        let alert = db.jobs[0].events.last().unwrap();
        assert_eq!(alert.kind, "unopened");
        assert_eq!(alert.actor, "system");
        assert_eq!(alert.to, "author");
        assert_eq!(alert.at_ms, LEASE + 2);
        assert_eq!(db.jobs[0].state, state);
        assert!(!db.available(&worker));
        assert_eq!(db.jobs[1].state, Waiting);
        let mut restored: Store = serde_json::from_value(json!(db)).unwrap();
        restored.jobs[0].tick(2 * LEASE + 2);
        assert_eq!(restored.jobs[0].events.len(), count + 1);
        if state == Recorded {
            restored.jobs[0]
                .advance("seen", "reader", "1", &[], 2 * LEASE + 3)
                .unwrap();
        }
        restored.jobs[0].tick(3 * LEASE + 4);
        let mail = restored.mail("studio", "author", 3 * LEASE + 4);
        assert_eq!(
            mail["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["event"]["kind"] == "unopened")
                .count(),
            1
        );
        restored.jobs[0]
            .advance("accept", "reader", "1", &[], 3 * LEASE + 5)
            .unwrap();
        assert_eq!(restored.jobs[0].state, Accepted);
    }

    #[test]
    fn unopened_lease_starts_at_assignment_and_restarts_only_for_a_new_attempt() {
        let mut db = two_tasks();
        let mut retry = db.jobs.pop().unwrap();
        retry.attempt = 2;
        retry.previous = Some("docs".into());
        let worker = reader();
        let original = &mut db.jobs[0];
        original.tick(LEASE + 3);
        original
            .advance("decline", "reader", "1", &[], LEASE + 4)
            .unwrap();
        assert!(!original.holds_slot());
        retry.tick(2 * LEASE);
        retry.assign(&worker, 2 * LEASE);
        retry.tick(3 * LEASE - 1);
        assert_eq!(retry.events.len(), 2);
        retry.tick(3 * LEASE);
        retry
            .advance("cancel", "author", "2", &[], 3 * LEASE + 1)
            .unwrap();
        assert!(!retry.holds_slot());
        db.jobs.push(retry);
        let mail = db.mail("studio", "author", 4 * LEASE);
        let attempts: Vec<_> = mail["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"]["kind"] == "unopened")
            .map(|e| e["attempt"].as_u64().unwrap())
            .collect();
        assert_eq!(attempts, [1, 2]);
    }

    #[test]
    fn unopened_does_not_replace_stall_or_time_out_questions() {
        let mut job = accepted();
        job.tick(LEASE + 2);
        assert_eq!(job.state, Accepted);
        job.tick(LEASE + 4);
        assert_eq!(job.events.last().unwrap().kind, "stalled");
        assert!(job.events.iter().all(|e| e.kind != "unopened"));
        let mut job = accepted();
        job.advance("started", "reader", "1", &[], 5).unwrap();
        job.advance("ask", "reader", "1", &["Which file?"], 6)
            .unwrap();
        let count = job.events.len();
        job.tick(10 * LEASE);
        assert_eq!(job.events.len(), count);
        assert_eq!(job.state, NeedsInput);
        assert!(job.holds_slot());
    }

    fn no_live_panes() -> Scan {
        Scan {
            at: 0,
            rows: vec![],
        }
    }
    #[test]
    fn every_reported_task_carries_its_server() {
        // #42: task rows carried no server, so another server's tasks looked local.
        let report = two_tasks().report("studio", &no_live_panes());
        assert_eq!(report["jobs"][0]["server"].as_u64(), Some(7));
        // Not assigned yet: the server is unknown and is reported as unknown.
        assert!(report["jobs"][1]["server"].is_null());
    }
    #[test]
    fn every_task_row_prints_a_server_label() {
        let report = two_tasks().report("studio", &no_live_panes());
        let mut out = Vec::<u8>::new();
        render(&mut out, &report).unwrap();
        let text = String::from_utf8(out).unwrap();
        let row = |id: &str| {
            text.lines()
                .find(|l| l.trim_start().starts_with(id))
                .unwrap()
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert!(text.contains("SERVER"), "{text}");
        assert_eq!(row("docs"), ["docs", "recorded", "reader", "7", "Docs"]);
        // No worker and no server yet: the label is "-", not a guess.
        assert_eq!(row("notes"), ["notes", "waiting", "-", "Notes"]);
    }
    #[test]
    fn quiet_hours_wrap_utc_midnight() {
        for hour in 0..24 {
            assert_eq!(muted([21, 7], hour), !(7..21).contains(&hour));
            assert_eq!(muted([7, 21], hour), (7..21).contains(&hour));
            assert!(!muted([0, 0], hour));
        }
    }
}

#[cfg(test)]
#[test]
fn no_completion_before_start_and_no_time_reversal() {
    let mut job = Job::new("demo", "edit", "author", "review", "Report", 100);
    job.worker = "reviewer".into();
    job.state = Accepted;
    job.heartbeat_ms = 100;
    assert!(job
        .advance("result", "reviewer", "1", &["ok", "done", "ref"], 101)
        .is_err());
    assert!(job.advance("started", "reviewer", "1", &[], 99).is_err());
    assert_eq!(job.state, Accepted);
    assert!(job.outcome.is_empty());
}
