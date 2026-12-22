//! Is somebody on it already? One holder for a key, asked before the work starts.
//!
//! A trial: the commands work, and the help does not name them yet. A key is a word of the caller, an
//! issue, a file or a machine. A claim stops nobody. It tells who asks that somebody was first.
//!
//! The claims have a file of their own beside the Flow journal and under its lock. An older KOVAN that
//! writes the journal drops what it does not know, and would drop them.
use super::{calling_pane, check, journal, now, span, store_at, text, Mux, Pin, Worker};
use crate::mux::DirLock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

const FILE: &str = "claims-v1.json";
/// What the trial counts, for the last events only.
const LOG: usize = 4096;

#[derive(Default, Serialize, Deserialize)]
struct Book {
    claims: Vec<Claim>,
    log: Vec<Entry>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Claim {
    project: String,
    key: String,
    holder: String,
    since_ms: u64,
    why: String,
    /// The pane that claimed it. An older journal can come back, and its enrollments with it.
    pin: Pin,
    /// Who had it before, when it was taken over.
    #[serde(default)]
    taken_from: Option<String>,
}
/// No name and no key: the count at the end of the trial needs neither.
#[derive(Serialize, Deserialize)]
struct Entry {
    at_ms: u64,
    project: String,
    kind: String,
}

/// Whether the pane in which a holder is enrolled still lives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Pane {
    Here,
    Gone,
    /// Another tmux server, no answer or no enrollment. Nobody may take a claim over because of that.
    Unknown,
}

pub(super) fn is_claim_command(op: &str) -> bool {
    matches!(op, "claim" | "release")
}

/// None: not a command of this file.
pub(super) fn run(mux: &Mux, project: &str, args: &[&str]) -> Option<io::Result<Value>> {
    Some(match args {
        ["claims"] => list(mux, project),
        ["claim", key, name] => claim(mux, project, key, name, "", None),
        ["claim", key, name, "--take-from", old] => claim(mux, project, key, name, "", Some(old)),
        ["claim", key, name, why] => claim(mux, project, key, name, why, None),
        ["claim", key, name, why, "--take-from", old] => {
            claim(mux, project, key, name, why, Some(old))
        }
        ["release", key, name] => release(mux, project, key, name),
        ["claim" | "release" | "claims", ..] => Err(io::Error::other(
            "claim KEY NAME [WHY] [--take-from OLD] | release KEY NAME | claims",
        )),
        _ => return None,
    })
}

/// What a decision stands on. It is read twice, because tmux is asked without the lock in between.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Basis {
    caller: Pin,
    held: Option<Claim>,
    /// Where the holder is enrolled now.
    enrolled: Option<Pin>,
}
impl Basis {
    /// The caller has to be the one it names, as for `verify`: enrolled in the pane that it runs in.
    fn read(
        workers: &[Worker],
        book: &Book,
        project: &str,
        key: &str,
        name: &str,
        (pane, server): (&str, u32),
    ) -> io::Result<Self> {
        let caller = enrolled(workers, project, name)
            .filter(|pin| pin.server == server && pin.id() == pane)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "{name} is not enrolled in this pane; run: flow {project} enroll {name} claims {pane}"
                ))
            })?;
        let held = book.find(project, key).map(|i| book.claims[i].clone());
        let enrolled = held
            .as_ref()
            .and_then(|c| enrolled(workers, project, &c.holder));
        Ok(Self {
            caller: caller.clone(),
            enrolled: enrolled.cloned(),
            held,
        })
    }
    fn holder(&self, raw: Option<&str>) -> Pane {
        self.held.as_ref().map_or(Pane::Unknown, |held| {
            holder_pane(raw, self.enrolled.as_ref(), &held.pin)
        })
    }
}

fn enrolled<'a>(workers: &'a [Worker], project: &str, name: &str) -> Option<&'a Pin> {
    let mut workers = workers.iter();
    workers
        .find(|w| w.project == project && w.name == name)
        .map(|w| &w.pin)
}

/// All panes of the server. None: no answer.
fn panes(mux: &Mux) -> Option<String> {
    let format = "#{pid} #{start_time} #{pane_id} #{pane_pid} #{pane_dead}";
    mux.query(&["-N", "list-panes", "-a", "-F", format]).ok()
}
fn pane_of(raw: Option<&str>, pin: &Pin) -> Pane {
    raw.map_or(Pane::Unknown, |raw| {
        pane_in(
            raw,
            &format!("{} {} ", pin.server, pin.started),
            &format!("{} {} 0", pin.id(), pin.pid),
        )
    })
}
/// Gone is a proof: both the pane that claimed and the pane enrolled now have ended. Without an
/// enrollment the holder may be anywhere.
fn holder_pane(raw: Option<&str>, enrolled: Option<&Pin>, claimed: &Pin) -> Pane {
    let now = enrolled.map_or(Pane::Unknown, |pin| pane_of(raw, pin));
    match (now, pane_of(raw, claimed)) {
        (Pane::Here, _) | (_, Pane::Here) => Pane::Here,
        (Pane::Gone, Pane::Gone) => Pane::Gone,
        _ => Pane::Unknown,
    }
}
/// `server` and `pane` as one line of `raw` has them. A list from another server says nothing.
fn pane_in(raw: &str, server: &str, pane: &str) -> Pane {
    if !raw.lines().any(|l| l.starts_with(server)) {
        Pane::Unknown
    } else if raw.lines().any(|l| l.strip_prefix(server) == Some(pane)) {
        Pane::Here
    } else {
        Pane::Gone
    }
}

fn load(dir: &Path) -> io::Result<Book> {
    let path = dir.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Book::default()),
        Err(e) => Err(e),
        Ok(m) => {
            check(
                m.is_file() && m.permissions().mode() & 0o077 == 0,
                "expected a private claims file",
            )?;
            Ok(serde_json::from_reader(File::open(path)?)?)
        }
    }
}
fn save(dir: &Path, lock: &File, book: &Book) -> io::Result<()> {
    let temp = format!(".claims-{}-{}", std::process::id(), now());
    journal::replace_file(dir, &temp, FILE, |f| {
        serde_json::to_writer(&mut *f, book)?;
        f.write_all(b"\n")
    })?;
    lock.sync_all()
}

impl Book {
    fn find(&self, project: &str, key: &str) -> Option<usize> {
        let same = |c: &Claim| c.project == project && c.key == key;
        self.claims.iter().position(same)
    }
    fn note(&mut self, project: &str, kind: &str, at_ms: u64) {
        if self.log.len() >= LOG {
            self.log.remove(0);
        }
        self.log.push(Entry {
            at_ms,
            project: project.into(),
            kind: kind.into(),
        });
    }
    /// `over`: the holder that is to be replaced, and what is known of its pane.
    /// The outer error changes nothing. A refusal is counted, so the book has changed.
    fn claim(
        &mut self,
        wanted: Claim,
        over: Option<(&str, Pane)>,
        held_by: Pane,
    ) -> io::Result<Result<Claim, String>> {
        let (project, at) = (wanted.project.clone(), wanted.since_ms);
        let Some(i) = self.find(&project, &wanted.key) else {
            check(
                over.is_none(),
                "nobody holds this key; claim it without --take-from",
            )?;
            self.note(&project, "claimed", at);
            self.claims.push(wanted.clone());
            return Ok(Ok(wanted));
        };
        let held = &self.claims[i];
        if held.holder == wanted.holder {
            // Asking again is no news and does not restart the time. The holder may sit elsewhere now.
            self.claims[i].pin = wanted.pin;
            return Ok(Ok(self.claims[i].clone()));
        }
        if let Some((old, pane)) = over {
            if held.holder != old {
                return Err(io::Error::other(format!(
                    "{} is held by {}, not by {old}",
                    held.key, held.holder
                )));
            }
            match pane {
                Pane::Gone => {}
                Pane::Here => {
                    return Err(io::Error::other(format!(
                        "the pane of {old} is still there; ask {old} to release it"
                    )))
                }
                Pane::Unknown => {
                    return Err(io::Error::other(format!(
                        "cannot tell whether the pane of {old} is still there"
                    )))
                }
            }
            let taken = Claim {
                taken_from: Some(old.into()),
                ..wanted
            };
            self.claims[i] = taken.clone();
            self.note(&project, "taken_over", at);
            return Ok(Ok(taken));
        }
        let mut why = format!(
            "{} is held by {} since {}",
            held.key,
            held.holder,
            span(at.saturating_sub(held.since_ms))
        );
        if !held.why.is_empty() {
            why.push_str(&format!(": {}", held.why));
        }
        if held_by == Pane::Gone {
            why.push_str(&format!(
                " (its pane is gone; --take-from {} takes it over)",
                held.holder
            ));
        }
        self.note(&project, "refused", at);
        Ok(Err(why))
    }
    fn release(&mut self, project: &str, key: &str, name: &str, at: u64) -> io::Result<Claim> {
        let i = self
            .find(project, key)
            .ok_or_else(|| io::Error::other("nobody holds this key"))?;
        let holder = &self.claims[i].holder;
        if holder != name {
            return Err(io::Error::other(format!("{key} is held by {holder}")));
        }
        self.note(project, "released", at);
        Ok(self.claims.remove(i))
    }
    fn counts(&self, project: &str) -> BTreeMap<&str, usize> {
        let mut counts: BTreeMap<_, _> = ["claimed", "refused", "released", "taken_over"]
            .map(|kind| (kind, 0))
            .into();
        for entry in self.log.iter().filter(|e| e.project == project) {
            *counts.entry(entry.kind.as_str()).or_default() += 1;
        }
        counts
    }
}

/// The claims under the lock, and what tmux says about them. The caller sits in its own pane, and
/// nothing that a decision stands on has changed while tmux was asked.
fn settled(
    mux: &Mux,
    dir: &Path,
    project: &str,
    key: &str,
    name: &str,
) -> io::Result<(DirLock, Book, Basis, Option<String>)> {
    let (pane, server) =
        calling_pane().ok_or_else(|| io::Error::other("claim and release run in a tmux pane"))?;
    let read = || {
        let (lock, db) = store_at(dir)?;
        let book = load(dir)?;
        let basis = Basis::read(&db.workers, &book, project, key, name, (&pane, server))?;
        io::Result::Ok((lock, book, basis))
    };
    for _ in 0..4 {
        let (lock, _, before) = read()?;
        drop(lock);
        let raw = panes(mux);
        // A person may have scrolled back in this pane. That changes nothing about who asks.
        check(
            pane_of(raw.as_deref(), &before.caller) == Pane::Here,
            "this pane is not the enrolled one any more",
        )?;
        let (lock, book, basis) = read()?;
        if basis == before {
            return Ok((lock, book, basis, raw));
        }
    }
    Err(super::super::refuse(
        "busy",
        io::Error::other("the claim or an enrollment changed repeatedly; retry the command"),
    ))
}

fn claim(
    mux: &Mux,
    project: &str,
    key: &str,
    name: &str,
    why: &str,
    from: Option<&str>,
) -> io::Result<Value> {
    text(key, 128)?;
    if !why.is_empty() {
        text(why, 200)?;
    }
    let dir = journal::directory()?;
    let (lock, mut book, basis, raw) = settled(mux, &dir, project, key, name)?;
    let pane = basis.holder(raw.as_deref());
    let wanted = Claim {
        project: project.into(),
        key: key.into(),
        holder: name.into(),
        since_ms: now(),
        why: why.into(),
        pin: basis.caller,
        taken_from: None,
    };
    let answer = book.claim(wanted, from.map(|old| (old, pane)), pane)?;
    save(&dir, &lock, &book)?;
    match answer {
        Ok(claim) => Ok(json!(claim)),
        Err(why) => Err(super::super::refuse("conflict", io::Error::other(why))),
    }
}

fn release(mux: &Mux, project: &str, key: &str, name: &str) -> io::Result<Value> {
    let dir = journal::directory()?;
    let (lock, mut book, ..) = settled(mux, &dir, project, key, name)?;
    let released = book.release(project, key, name, now())?;
    save(&dir, &lock, &book)?;
    Ok(json!(released))
}

fn list(mux: &Mux, project: &str) -> io::Result<Value> {
    let dir = journal::directory()?;
    let (lock, db) = store_at(&dir)?;
    let book = load(&dir)?;
    drop(lock);
    let raw = panes(mux);
    let at = now();
    let mut claims: Vec<_> = book
        .claims
        .iter()
        .filter(|c| c.project == project)
        .collect();
    claims.sort_by_key(|c| c.since_ms);
    let claims: Vec<_> = claims
        .into_iter()
        .map(|c| {
            let mut row = json!(c);
            row["for_ms"] = at.saturating_sub(c.since_ms).into();
            let enrolled = enrolled(&db.workers, project, &c.holder);
            row["pane"] = match holder_pane(raw.as_deref(), enrolled, &c.pin) {
                Pane::Here => "here",
                Pane::Gone => "gone",
                Pane::Unknown => "unknown",
            }
            .into();
            row
        })
        .collect();
    Ok(json!({"project":project,"claims":claims,"counts":book.counts(project)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(key: &str, holder: &str, since_ms: u64) -> Claim {
        Claim {
            project: "p".into(),
            key: key.into(),
            holder: holder.into(),
            since_ms,
            why: String::new(),
            pin: pin(1),
            taken_from: None,
        }
    }
    fn pin(pane: u32) -> Pin {
        Pin {
            server: 10,
            started: 70,
            session: 0,
            window: 0,
            pane,
            pid: 500 + pane,
        }
    }
    fn worker(name: &str, pane: u32) -> Worker {
        Worker {
            project: "p".into(),
            name: name.into(),
            skill: "claims".into(),
            pin: pin(pane),
            enabled: true,
        }
    }

    #[test]
    fn gone_needs_an_enrollment_and_both_panes_ended() {
        let raw = Some("10 70 %1 501 0\n10 70 %2 502 0");
        let (here, there, ended, older) = (pin(1), pin(2), pin(8), pin(9));
        for (enrolled, claimed, expected) in [
            (Some(&here), &here, Pane::Here),
            (Some(&ended), &ended, Pane::Gone),
            (Some(&ended), &older, Pane::Gone),
            // Moved, and a journal from before the move.
            (Some(&there), &ended, Pane::Here),
            (Some(&older), &here, Pane::Here),
            // No enrollment is no proof of an end.
            (None, &ended, Pane::Unknown),
            (None, &here, Pane::Here),
        ] {
            let got = holder_pane(raw, enrolled, claimed);
            assert_eq!(got, expected, "{enrolled:?} {claimed:?}");
        }
        assert_eq!(holder_pane(None, Some(&ended), &ended), Pane::Unknown);
    }

    #[test]
    fn a_change_of_either_enrollment_or_of_the_claim_is_another_basis() {
        let mut book = Book::default();
        let add = |book: &mut Book, at| {
            let claimed = book.claim(wanted("305", "ada", at), None, Pane::Unknown);
            claimed.unwrap().unwrap();
        };
        add(&mut book, 1);
        let read = |workers: &[Worker], book: &Book| {
            Basis::read(workers, book, "p", "305", "bob", ("%2", 10))
        };
        let (ada, bob) = (worker("ada", 1), worker("bob", 2));
        let both = [ada.clone(), bob.clone()];
        let before = read(&both, &book).unwrap();
        assert_eq!(read(&[bob.clone(), ada.clone()], &book).unwrap(), before);
        assert_ne!(
            read(&[worker("ada", 3), bob.clone()], &book).unwrap(),
            before
        );
        assert_ne!(read(&[bob], &book).unwrap(), before);
        assert!(read(&[ada.clone(), worker("bob", 3)], &book).is_err());
        assert!(read(&[ada], &book).is_err());
        // Released and claimed again by the same name is another claim.
        book.release("p", "305", "ada", 2).unwrap();
        add(&mut book, 3);
        assert_ne!(read(&both, &book).unwrap(), before);
    }

    #[test]
    fn one_holder_and_the_second_learns_the_name() {
        let mut book = Book::default();
        let first = Claim {
            why: "red test first".into(),
            ..wanted("305", "ada", 1_000)
        };
        assert!(book.claim(first, None, Pane::Unknown).unwrap().is_ok());
        let late = 1_000 + 14 * 60_000;
        let why = book.claim(wanted("305", "bob", late), None, Pane::Here);
        assert_eq!(
            why.unwrap().unwrap_err(),
            "305 is held by ada since 14 min: red test first"
        );
        // The same holder asks again, from another pane: no error, no new time, not counted.
        let moved = Claim {
            pin: pin(2),
            ..wanted("305", "ada", late)
        };
        let again = book.claim(moved, None, Pane::Here).unwrap().unwrap();
        assert_eq!((again.since_ms, &again.pin), (1_000, &pin(2)));
        assert_eq!(book.claims[0], again);
        // Another key, and the same key of another project.
        assert!(book
            .claim(wanted("306", "bob", late), None, Pane::Unknown)
            .unwrap()
            .is_ok());
        let elsewhere = Claim {
            project: "q".into(),
            ..wanted("305", "bob", late)
        };
        assert!(book.claim(elsewhere, None, Pane::Unknown).unwrap().is_ok());
        assert_eq!(
            json!(book.counts("p")),
            json!({"claimed":2,"refused":1,"released":0,"taken_over":0})
        );
        assert!(book.release("p", "305", "bob", late).is_err());
        assert_eq!(book.release("p", "305", "ada", late).unwrap().holder, "ada");
        assert!(book.release("p", "305", "ada", late).is_err());
        assert!(book.find("q", "305").is_some());
    }

    #[test]
    fn only_a_claim_whose_pane_is_gone_is_taken_over_and_by_name() {
        let mut book = Book::default();
        let take = |book: &mut Book, old: &str, pane| {
            book.claim(wanted("305", "bob", 9), Some((old, pane)), pane)
        };
        assert!(
            take(&mut book, "ada", Pane::Gone).is_err(),
            "nobody holds it"
        );
        book.claim(wanted("305", "ada", 1), None, Pane::Unknown)
            .unwrap()
            .unwrap();
        let before = json!(book);
        for (old, pane) in [
            ("ada", Pane::Here),
            ("ada", Pane::Unknown),
            ("eve", Pane::Gone),
        ] {
            assert!(take(&mut book, old, pane).is_err(), "{old} {pane:?}");
        }
        assert_eq!(json!(book), before);
        // Without the name nobody takes over, and the refusal says how.
        let why = book.claim(wanted("305", "bob", 9), None, Pane::Gone);
        assert!(why.unwrap().unwrap_err().contains("--take-from ada"));
        let taken = take(&mut book, "ada", Pane::Gone).unwrap().unwrap();
        assert_eq!((taken.holder.as_str(), taken.since_ms), ("bob", 9));
        assert_eq!(taken.taken_from.as_deref(), Some("ada"));
        assert_eq!(book.claims.len(), 1);
    }

    #[test]
    fn a_pane_is_gone_only_when_its_own_server_says_so() {
        let raw = "10 70 %1 500 0\n10 70 %2 501 0\n10 70 %3 502 1";
        for (server, pane, expected) in [
            ("10 70 ", "%1 500 0", Pane::Here),
            ("10 70 ", "%1 499 0", Pane::Gone),
            ("10 70 ", "%3 502 0", Pane::Gone),
            ("10 70 ", "%9 500 0", Pane::Gone),
            // The number of the server again, after a restart of the computer.
            ("10 71 ", "%1 500 0", Pane::Unknown),
            ("11 70 ", "%1 500 0", Pane::Unknown),
            ("1 70 ", "%1 500 0", Pane::Unknown),
        ] {
            assert_eq!(pane_in(raw, server, pane), expected, "{server}{pane}");
        }
        assert_eq!(pane_in("", "10 70 ", "%1 500 0"), Pane::Unknown);
    }

    #[test]
    fn the_log_is_bounded_and_has_no_names() {
        let mut book = Book::default();
        for i in 0..LOG as u64 + 5 {
            book.note("p", "refused", i);
        }
        assert_eq!((book.log.len(), book.log[0].at_ms), (LOG, 5));
        book.claim(wanted("secret-key", "ada", 1), None, Pane::Unknown)
            .unwrap()
            .unwrap();
        let log = json!(book.log).to_string();
        assert!(!log.contains("ada") && !log.contains("secret-key"));
    }
}
