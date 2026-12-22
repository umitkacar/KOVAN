//! Is somebody on it already? One holder for a key, asked before the work starts.
//!
//! A trial: the commands work, and the help does not name them yet. A key is a word of the caller, an
//! issue, a file or a machine. A claim stops nobody. It tells who asks that somebody was first.
//!
//! The claims have a file of their own beside the Flow journal and under its lock. An older KOVAN that
//! writes the journal drops what it does not know, and would drop them.
use super::{calling_pane, check, journal, now, span, store_at, text, Mux, Store, Worker};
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
    /// Another tmux server, or no answer. Nobody may take a claim over because of that.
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

/// The caller has to be the one it names, as for `verify`: enrolled in the pane that it runs in.
fn caller<'a>(mux: &Mux, db: &'a Store, project: &str, name: &str) -> io::Result<&'a Worker> {
    let (pane, server) =
        calling_pane().ok_or_else(|| io::Error::other("claim and release run in a tmux pane"))?;
    let worker = db
        .workers
        .iter()
        .find(|w| {
            w.project == project
                && w.name == name
                && w.pin.server == server
                && w.pin.id() == pane
        })
        .ok_or_else(|| {
            io::Error::other(format!(
                "{name} is not enrolled in this pane; run: flow {project} enroll {name} claims {pane}"
            ))
        })?;
    // A person may have scrolled back in this pane. That changes nothing about who asks.
    check(
        pane_of(mux, Some(worker)) == Pane::Here,
        "this pane is not the enrolled one any more",
    )?;
    Ok(worker)
}

fn pane_of(mux: &Mux, worker: Option<&Worker>) -> Pane {
    let Some(worker) = worker else {
        return Pane::Gone;
    };
    let format = "#{pid} #{start_time} #{pane_id} #{pane_pid} #{pane_dead}";
    let Ok(raw) = mux.query(&["-N", "list-panes", "-a", "-F", format]) else {
        return Pane::Unknown;
    };
    let pin = &worker.pin;
    pane_in(
        &raw,
        &format!("{} {} ", pin.server, pin.started),
        &format!("{} {} 0", pin.id(), pin.pid),
    )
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
            // Asking again is no news and does not restart the time.
            return Ok(Ok(held.clone()));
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

fn holder_pane(mux: &Mux, db: &Store, project: &str, name: &str) -> Pane {
    let mut workers = db.workers.iter();
    pane_of(
        mux,
        workers.find(|w| w.project == project && w.name == name),
    )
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
    // Questions to tmux are asked before the lock is taken for the change.
    let (lock, db) = store_at(&dir)?;
    let before = load(&dir)?;
    drop(lock);
    caller(mux, &db, project, name)?;
    let holder = before
        .find(project, key)
        .map(|i| before.claims[i].holder.clone());
    let pane = holder.as_deref().map_or(Pane::Unknown, |holder| {
        holder_pane(mux, &db, project, holder)
    });
    let (lock, _) = store_at(&dir)?;
    let mut book = load(&dir)?;
    // Whoever came in between was not looked at.
    let now_held = book
        .find(project, key)
        .map(|i| book.claims[i].holder.clone());
    let pane = if now_held == holder {
        pane
    } else {
        Pane::Unknown
    };
    let wanted = Claim {
        project: project.into(),
        key: key.into(),
        holder: name.into(),
        since_ms: now(),
        why: why.into(),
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
    let (lock, db) = store_at(&dir)?;
    drop(lock);
    caller(mux, &db, project, name)?;
    let (lock, _) = store_at(&dir)?;
    let mut book = load(&dir)?;
    let released = book.release(project, key, name, now())?;
    save(&dir, &lock, &book)?;
    Ok(json!(released))
}

fn list(mux: &Mux, project: &str) -> io::Result<Value> {
    let dir = journal::directory()?;
    let (lock, db) = store_at(&dir)?;
    let book = load(&dir)?;
    drop(lock);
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
            row["pane"] = match holder_pane(mux, &db, project, &c.holder) {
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
            taken_from: None,
        }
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
        // The same holder asks again: no error, no new time, not counted.
        let again = book.claim(wanted("305", "ada", late), None, Pane::Here);
        assert_eq!(again.unwrap().unwrap().since_ms, 1_000);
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
