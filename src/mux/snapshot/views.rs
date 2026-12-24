//! Optional per-launch correlation. No word is written to disk, sent to tmux,
//! or treated as permission to type. The record is private to one local user.
use super::{Pin, Row};
use crate::mux::{journal, lifecycle};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, DirBuilder},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::Path,
};

const FILE: &str = "views-v1.json";
const MAX: usize = 256;
/// The job of a view that stays with its pane, whatever runs there. No process has these numbers, so an older KOVAN that
/// reads the same file leaves such a view out.
pub(in crate::mux) const ANY: (u32, u64) = (0, 0);

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Lease {
    word_hash: String,
    created_s: u64,
    owner: u32,
    start: u64,
    boot: String,
    target: Pin,
    // An independent view stays on the initial pane and foreground job, or with ANY on the pane alone.
    // A shared client follows the actual tmux client across focus changes.
    job: Option<(u32, u64)>,
}

#[derive(Serialize, Debug)]
pub(super) struct View {
    word_hash: String,
    created_s: u64,
    pin: Pin,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(not(target_os = "macos"))]
pub(in crate::mux) fn boot() -> io::Result<String> {
    let value = fs::read("/proc/sys/kernel/random/boot_id")?;
    Ok(digest(&value))
}

/// macOS gives each start of the computer a UUID, too.
#[cfg(target_os = "macos")]
pub(in crate::mux) fn boot() -> io::Result<String> {
    let mut value = [0u8; 64];
    let mut size = value.len();
    // SAFETY: the name ends with a zero, the buffer is writable for the call and its size is passed; nothing is set.
    let answer = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            value.as_mut_ptr().cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if answer != 0 {
        return Err(io::Error::last_os_error());
    }
    // 36 letters and the zero behind them.
    match value.get(..size) {
        Some([uuid @ .., 0]) if uuid.len() == 36 => Ok(digest(uuid)),
        _ => Err(io::Error::other("start of the computer unavailable")),
    }
}

#[cfg(target_os = "linux")]
fn started(pid: u32) -> Option<u64> {
    // Not a process that has ended and waits for its parent.
    fs::metadata(format!("/proc/{pid}/exe")).ok()?;
    crate::mux::wait::start_ticks(pid)
}

#[cfg(target_os = "macos")]
fn started(pid: u32) -> Option<u64> {
    const SZOMB: u32 = 5; // sys/proc.h
    crate::detect::launcher::lifetime(pid)
        .filter(|(state, _)| *state != SZOMB)
        .map(|(_, started)| started)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn started(_: u32) -> Option<u64> {
    None
}

fn live(row: &Lease, boot: &str) -> bool {
    row.boot == boot && started(row.owner) == Some(row.start)
}

fn private(path: &Path, directory: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
        Ok(m)
            if (if directory {
                m.is_dir()
            } else {
                m.is_file() && m.nlink() == 1 && m.len() <= 256 * 1024
            }) && m.mode() & 0o077 == 0
                && m.uid() == rustix::process::geteuid().as_raw() =>
        {
            Ok(true)
        }
        _ => Err(io::Error::other("expected private view storage")),
    }
}

fn load(dir: &Path) -> io::Result<Vec<Lease>> {
    let file = dir.join(FILE);
    if !private(dir, true)? || !private(&file, false)? {
        return Ok(vec![]);
    }
    let rows: Vec<Lease> = serde_json::from_slice(&fs::read(file)?)?;
    let mut hashes = HashSet::new();
    if rows.len() > MAX
        || rows.iter().any(|r| {
            r.word_hash.len() != 64
                || !hex(&r.word_hash)
                || !hashes.insert(&r.word_hash)
                || r.created_s == 0
                || r.owner == 0
                || r.start == 0
                || r.boot.len() != 64
                || !hex(&r.boot)
        })
    {
        return Err(io::Error::other("invalid view ledger"));
    }
    Ok(rows)
}

// A suspended terminal still owns the word but cannot show fresh output.
// Treat an unknown process state as unavailable to readers, not as release.
// D is no suspension: an own view waits like that for a moment, each time it starts tmux. When both were stopped in that
// moment the new process never begins, and the view stays in D.
#[cfg(not(target_os = "macos"))]
fn updating(pid: u32) -> bool {
    match state(pid) {
        Some(b'R' | b'S') => true,
        Some(b'D') => {
            let children = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"));
            !children
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(|child| child.parse().ok())
                .any(|child| matches!(state(child), Some(b'T' | b't')))
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn updating(pid: u32) -> bool {
    // SRUN and SSLEEP of sys/proc.h, not SSTOP.
    matches!(crate::detect::launcher::lifetime(pid), Some((2 | 3, _)))
}

#[cfg(not(target_os = "macos"))]
fn state(pid: u32) -> Option<u8> {
    let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
    let end = stat.iter().rposition(|&b| b == b')')?;
    stat.get(end + 2).copied()
}

pub(super) fn sample() -> io::Result<Vec<Lease>> {
    let mut rows = load(&journal::directory()?)?;
    if !rows.is_empty() {
        let boot = boot()?;
        rows.retain(|r| live(r, &boot) && updating(r.owner));
    }
    Ok(rows)
}

pub(in crate::mux) fn reserve(word: &str, pin: &str, job: Option<(u32, u64)>) -> io::Result<()> {
    if !(32..=64).contains(&word.len()) || !hex(word) {
        return Err(io::Error::other(
            "expected a fresh 32 to 64 character lowercase hexadecimal view id",
        ));
    }
    let target = Pin::parse(pin)?;
    let owner = std::process::id();
    let start = started(owner).ok_or_else(|| io::Error::other("view lifetime unavailable"))?;
    let boot = boot()?;
    let word_hash = digest(word.as_bytes());
    let dir = journal::directory()?;
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    if !private(&dir, true)? {
        return Err(io::Error::other("missing view directory"));
    }
    let lock = journal::lock_state(&dir)?;
    let mut rows = load(&dir)?;
    rows.retain(|r| live(r, &boot));
    if rows.len() >= MAX || rows.iter().any(|r| r.word_hash == word_hash) {
        return Err(io::Error::other("duplicate or too many active views"));
    }
    rows.push(Lease {
        word_hash,
        owner,
        start,
        boot,
        target,
        job,
        created_s: lifecycle::now() / 1000,
    });
    journal::replace_file(
        &dir,
        &format!(".view-{owner}-{}", lifecycle::now()),
        FILE,
        |f| {
            serde_json::to_writer(f, &rows)?;
            Ok(())
        },
    )?;
    lock.sync_all()
}

pub(super) fn settle(
    before: Vec<Lease>,
    after: &[Lease],
    clients: &[super::Client],
    panes: &[Row],
) -> Vec<View> {
    before
        .into_iter()
        .filter_map(|r| {
            if !after.contains(&r) {
                return None;
            }
            let pin = match r.job {
                Some(job) => {
                    let row = panes.iter().find(|p| p.pin == r.target)?;
                    let same = || {
                        let process = row.process.as_ref();
                        process.is_some_and(|p| (p.pid, p.started) == job)
                    };
                    if !(job == ANY || same()) || row.synchronized || row.state == "down" {
                        return None;
                    }
                    &row.pin
                }
                None => {
                    let client = clients.iter().find(|c| c.client_pid == r.owner)?;
                    if (client.pin.server, client.pin.started)
                        != (r.target.server, r.target.started)
                    {
                        return None;
                    }
                    &client.pin
                }
            };
            Some(View {
                word_hash: r.word_hash,
                created_s: r.created_s,
                pin: pin.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::row;
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_view_of_macos_is_live_until_its_process_ends_and_updates_unless_it_is_stopped() {
        use rustix::process::{kill_process, Pid, Signal};
        let first = boot().unwrap();
        assert!(first.len() == 64 && hex(&first) && first == boot().unwrap());
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let id = child.id();
        let lease = |start, boot: &str| Lease {
            word_hash: "b".repeat(64),
            created_s: 10,
            owner: id,
            start,
            boot: boot.into(),
            target: Pin::parse("10 1700000000 $0 @0 %0 500").unwrap(),
            job: None,
        };
        let start = started(id).unwrap();
        assert!(live(&lease(start, &first), &first) && updating(id));
        assert!(!live(&lease(start + 1, &first), &first));
        assert!(!live(&lease(start, &"a".repeat(64)), &first));
        let turns = |want: bool| {
            (0..200).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(5));
                updating(id) == want
            })
        };
        kill_process(Pid::from_child(&child), Signal::STOP).unwrap();
        assert!(turns(false), "a stopped view cannot show fresh output");
        assert!(live(&lease(start, &first), &first), "but it keeps its word");
        kill_process(Pid::from_child(&child), Signal::CONT).unwrap();
        assert!(turns(true));
        child.kill().unwrap();
        let ended = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            started(id).is_none()
        });
        assert!(
            ended,
            "nobody has waited for it yet, and it is over all the same"
        );
        child.wait().unwrap();
        assert!(started(id).is_none() && !updating(id));
    }

    #[test]
    fn independent_views_need_two_identical_readings_and_one_live_subject() {
        let text = "10 1700000000 $0 @0 %0 500";
        let view = || Lease {
            word_hash: "b".repeat(64),
            created_s: 10,
            owner: 8,
            start: 10,
            boot: "a".repeat(64),
            target: Pin::parse(text).unwrap(),
            job: Some((600, 70)),
        };
        let mut pane = row(text);
        let seen = |p: &Row| settle(vec![view()], &[view()], &[], std::slice::from_ref(p)).len();
        assert_eq!(seen(&pane), 1);
        let mut changed = view();
        changed.start += 1;
        assert!(settle(vec![view()], &[changed], &[], std::slice::from_ref(&pane)).is_empty());
        assert!(settle(vec![view()], &[], &[], std::slice::from_ref(&pane)).is_empty());
        pane.synchronized = true;
        assert_eq!(seen(&pane), 0);
        pane.synchronized = false;
        pane.process.as_mut().unwrap().started += 1;
        assert_eq!(seen(&pane), 0);
        pane.process = None;
        assert_eq!(seen(&pane), 0);
        // One that stays with its pane is named whatever runs there, but not while keys go to other panes too.
        let follows = || Lease {
            job: Some(ANY),
            ..view()
        };
        let seen =
            |p: &Row| settle(vec![follows()], &[follows()], &[], std::slice::from_ref(p)).len();
        assert_eq!(seen(&pane), 1);
        assert_eq!(seen(&row(text)), 1);
        assert_eq!(seen(&row("10 1700000000 $0 @0 %1 500")), 0);
        pane.synchronized = true;
        assert_eq!(seen(&pane), 0);
    }
}
