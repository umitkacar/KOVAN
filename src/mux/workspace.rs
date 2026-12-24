//! Private layout checkpoints. Restore directories and metadata, never commands or transcripts.
mod agents;
mod data;
mod last;
mod made;
pub(super) use data::{kept as kept_data, recover as recover_data};
pub(super) use last::Answer;

use super::{journal, session_name, valid_id, Mux};
use rustix::fs::{self as unix, AtFlags, FileType, Mode, OFlags, Stat};
use rustix::process::{geteuid, test_kill_process, Pid};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime},
};

/// #12: the automatic checkpoint is replaced at most this often.
const AUTO_EVERY: Duration = Duration::from_secs(30);
/// #12: checkpoints of this many earlier servers per socket are kept; older ones are removed
/// only once they are also older than AUTO_KEEP_AGE.
const AUTO_KEEP: usize = 3;
const AUTO_KEEP_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const PARTIAL_KEEP_AGE: Duration = Duration::from_secs(3600);
/// The names of checkpoints, each with its age.
type Checkpoints = Vec<(String, Duration)>;
/// How long a recovery waits at most before it counts what stayed open, and how long all shells have to be at their prompts
/// when it counts before that. A startup file can put the terminal into the same mode for a moment, to ask it something.
const SETTLE: Duration = Duration::from_secs(2);
const AT_REST: Duration = Duration::from_millis(200);

pub(super) fn disabled() -> bool {
    std::env::var_os("KOVAN_CHECKPOINTS").as_deref() == Some(std::ffi::OsStr::new("off"))
}

struct Automatic {
    socket_hash: u32,
    start: u64,
    server: Pid,
    partial: bool,
    /// A layout, and not the small file beside one.
    layout: bool,
}

// Accept only the leaf forms written by store and by agents::write, including the
// writer PID before .tmp. The PID in the middle identifies the tmux server in each of them.
fn automatic(file: &str) -> Option<Automatic> {
    fn pid(s: &str) -> Option<Pid> {
        let n: i32 = s.parse().ok()?;
        if n <= 0 || n.to_string() != s {
            return None;
        }
        Pid::from_raw(n)
    }
    let stem = file.strip_prefix("workspace-v1-")?;
    let (name, partial) = if let Some(name) = stem.strip_suffix(".json") {
        (name, false)
    } else if let Some(name) = stem.strip_suffix(".agents") {
        (name, false)
    } else {
        let (name, writer) = stem.strip_suffix(".tmp")?.rsplit_once('.')?;
        pid(writer)?;
        (name.strip_suffix(".agents").unwrap_or(name), true)
    };
    session_name(name).ok()?;
    let mut fields = name.strip_prefix("auto-")?.splitn(4, '-');
    let hash = fields.next()?;
    if hash.len() != 8
        || !hash
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
    {
        return None;
    }
    let stamp = fields.next()?;
    let start: u64 = stamp.parse().ok()?;
    let server = pid(fields.next()?)?;
    if start == 0 || start.to_string() != stamp || fields.next()?.is_empty() {
        return None;
    }
    Some(Automatic {
        socket_hash: u32::from_str_radix(hash, 16).ok()?,
        start,
        server,
        partial,
        layout: file.ends_with(".json"),
    })
}

fn owned_file(st: &Stat) -> bool {
    FileType::from_raw_mode(st.st_mode) == FileType::RegularFile
        && st.st_uid == geteuid().as_raw()
        && st.st_nlink == 1
}

fn private_dir(meta: &fs::Metadata) -> io::Result<()> {
    require(
        meta.is_dir() && meta.uid() == geteuid().as_raw() && meta.mode() & 0o077 == 0,
        "expected your private state directory",
    )
}

fn eligible(entry: &Automatic, age: Duration) -> bool {
    let limit = if entry.partial {
        PARTIAL_KEEP_AGE
    } else {
        AUTO_KEEP_AGE
    };
    // A reused PID, a permission error or an unknown process status is not
    // proof of death. Retain ambiguous files on both Linux and macOS.
    age > limit && test_kill_process(entry.server) == Err(rustix::io::Errno::SRCH)
}

#[derive(Default)]
struct Totals {
    count: u64,
    bytes: u64,
    oldest: Duration,
    last_layouts: usize,
}

impl Totals {
    fn add(&mut self, size: u64, age: Duration) {
        self.count += 1;
        self.bytes = self.bytes.saturating_add(size);
        self.oldest = self.oldest.max(age);
    }
}

fn inspect(dir: &File, clean: bool, apply: bool) -> io::Result<Totals> {
    require(!apply || clean, "removal requires --clean")?;
    private_dir(&dir.metadata()?)?;
    let device = unix::fstat(dir)?.st_dev;
    let now = SystemTime::now();
    let mut totals = Totals::default();
    let mut losing_last = HashMap::new();
    let mut pending = Vec::new();
    for entry in unix::Dir::read_from(dir)? {
        let entry = entry?;
        let Ok(leaf) = entry.file_name().to_str() else {
            continue;
        };
        let Some(auto) = automatic(leaf) else {
            continue;
        };
        let st = match unix::statat(dir, leaf, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(info) => info,
            Err(rustix::io::Errno::NOENT) => continue,
            Err(e) => return Err(e.into()),
        };
        if !owned_file(&st) || st.st_dev != device || auto.start > st.st_mtime.max(0) as u64 {
            continue;
        }
        let modified = SystemTime::UNIX_EPOCH.checked_add(Duration::new(
            st.st_mtime.max(0) as u64,
            st.st_mtime_nsec as u32,
        ));
        let age = modified
            .and_then(|time| now.duration_since(time).ok())
            .unwrap_or_default();
        let selected = !clean || eligible(&auto, age);
        // A socket loses its last layout only if every complete save is
        // selected. Partial writes cannot restore a layout.
        if clean && !apply && auto.layout {
            *losing_last.entry(auto.socket_hash).or_insert(true) &= selected;
        }
        if !selected {
            continue;
        }
        if apply {
            pending.push((leaf.to_owned(), st, age));
        } else {
            totals.add(st.st_size as u64, age);
        }
    }
    totals.last_layouts = losing_last.values().filter(|&&lost| lost).count();
    // Finish enumeration before mutating it. Both checks and removal stay
    // relative to the same directory descriptor even if its path changes.
    remove_pending(dir, pending, &mut totals)?;
    Ok(totals)
}

fn remove_pending(
    dir: &File,
    pending: Vec<(String, Stat, Duration)>,
    totals: &mut Totals,
) -> io::Result<()> {
    pending
        .into_iter()
        .try_for_each(|(leaf, prior, age)| -> io::Result<()> {
            private_dir(&dir.metadata()?)?;
            let auto =
                automatic(&leaf).ok_or_else(|| io::Error::other("invalid checkpoint name"))?;
            let st = unix::statat(dir, &leaf, AtFlags::SYMLINK_NOFOLLOW)?;
            require(
                owned_file(&st)
                    && st.st_dev == prior.st_dev
                    && st.st_ino == prior.st_ino
                    && st.st_mtime == prior.st_mtime
                    && st.st_mtime_nsec == prior.st_mtime_nsec
                    && st.st_ctime == prior.st_ctime
                    && st.st_ctime_nsec == prior.st_ctime_nsec
                    && st.st_size == prior.st_size
                    && eligible(&auto, age),
                "checkpoint changed, cleanup stopped",
            )?;
            unix::unlinkat(dir, &leaf, AtFlags::empty())?;
            totals.add(st.st_size as u64, age);
            Ok(())
        })
        .map_err(|err| {
            let plural = if totals.count == 1 { "" } else { "s" };
            io::Error::new(
                err.kind(),
                format!(
                    "Removed {} file{plural} before stopping: {err}",
                    totals.count
                ),
            )
        })
}

pub(super) fn checkpoints(flags: &[&str]) -> io::Result<()> {
    let (clean, apply, label) = match flags {
        [] => (false, false, "Automatic checkpoints:"),
        ["--clean"] => (true, false, "Would remove"),
        ["--clean", "--apply"] => (true, true, "Removed"),
        _ => {
            return Err(io::Error::other(
                "usage: kovan checkpoints [--clean [--apply]]",
            ))
        }
    };
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let totals = match unix::open(journal::directory()?, flags, Mode::empty()) {
        Ok(fd) => inspect(&File::from(fd), clean, apply)?,
        Err(rustix::io::Errno::NOENT) => Totals::default(),
        Err(e) => return Err(e.into()),
    };
    let mut out = io::stdout().lock();
    write!(
        out,
        "{label} {} files, {} bytes, oldest age {} seconds",
        totals.count,
        totals.bytes,
        totals.oldest.as_secs()
    )?;
    if totals.last_layouts > 0 {
        let plural = if totals.last_layouts == 1 { "" } else { "s" };
        write!(
            out,
            ", including the last saved layout of {} socket{plural}",
            totals.last_layouts
        )?;
    }
    writeln!(out)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    index: u32,
    name: String,
    layout: String,
    current: bool,
    sidebar: bool,
    panes: Vec<Pane>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pane {
    dir: String,
    task: String,
    lane: String,
    label: String,
    active: bool,
}

fn require(ok: bool, reason: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(reason))
    }
}

fn path(mux: &Mux, name: &str) -> io::Result<PathBuf> {
    session_name(name)?;
    require(!mux.socket.is_empty(), "specify -L SERVER or -S SOCKET")?;
    let dir = journal::directory()?;
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let meta = fs::symlink_metadata(&dir)?;
    require(
        meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
        "expected private state directory",
    )?;
    Ok(dir.join(format!("workspace-v1-{name}.json")))
}

fn field(s: &str) -> bool {
    s.is_empty() || (journal::printable(s, 256) && !s.ends_with(';'))
}

/// A text as recovery takes it. Somebody can set anything through tmux, and one odd name never stops the save of the rest.
fn kept(s: &str) -> String {
    let text: String = s.chars().filter(|c| !c.is_control()).take(256).collect();
    let text = text.trim_end_matches(';');
    if field(text) {
        text.to_owned()
    } else {
        String::new()
    }
}

/// A folder that can be handed to tmux: it reads a word that ends in `;` as the end of a command.
pub(super) fn usable(dir: &str) -> bool {
    dir.starts_with('/') && !dir.ends_with(';') && !dir.chars().any(char::is_control)
}

/// The folder of a pane as it was seen, also one that is not `usable`: recovery takes the nearest one above it and says so. Linux names
/// a folder that was removed `PATH (deleted)`.
fn folder(dir: &str) -> String {
    let dir = match dir.strip_suffix(" (deleted)") {
        Some(before) if !Path::new(dir).is_dir() => before,
        _ => dir,
    };
    if dir.starts_with('/') { dir } else { "/" }.to_owned()
}

fn validate(windows: &[Window]) -> io::Result<()> {
    require(windows.len() <= 64, "more than 64 windows")?;
    require(
        !windows.is_empty()
            && windows.iter().filter(|w| w.current).count() == 1
            && windows.windows(2).all(|pair| pair[0].index < pair[1].index),
        "invalid window inventory",
    )?;
    for w in windows {
        require(w.panes.len() <= 32, "a window has more than 32 panes")?;
        require(
            !w.panes.is_empty()
                && field(&w.name)
                && !w.name.is_empty()
                && w.panes.iter().filter(|p| p.active).count() <= 1,
            "invalid window or pane count",
        )?;
        let layout: serde_json::Value = serde_json::from_str(&w.layout)?;
        require(
            layout["V"] == 2
                && layout["L"].is_object()
                && w.layout.len() <= 32768
                && !w.layout.chars().any(char::is_control),
            "expected tmux 3.8a layout",
        )?;
        for p in &w.panes {
            require(p.dir.starts_with('/'), "invalid working directory")?;
            require(
                field(&p.task)
                    && field(&p.label)
                    && matches!(p.lane.as_str(), "" | "todo" | "doing" | "review" | "done"),
                "invalid task, lane or label",
            )?;
        }
    }
    Ok(())
}

/// The session's windows as a validated checkpoint document, and the agents that sit in them.
struct Taken {
    windows: usize,
    data: Vec<u8>,
    seats: Vec<agents::Seat>,
}

/// In a folder a DEL stands for a line break or our own separator: `folder` then takes the one above and not another one of a
/// similar name. tmux knows no present folder of a program with other rights, only the one in which the pane began.
macro_rules! folder_of_a_pane {
    () => {
        concat!(
            "#{?pane_current_path,#{s/[\x01-\x1f]+/\x7f/:pane_current_path},",
            "#{s/[\x01-\x1f]+/\x7f/:pane_start_path}}"
        )
    };
}

/// The kind and the folder of each agent on the whole server that sits in one of `folders`. A pane that several sessions show
/// counts once.
fn everywhere(mux: &Mux, folders: &HashSet<&str>) -> io::Result<Vec<(&'static str, String)>> {
    let format = concat!(
        "#{pane_id}\x1f#{pane_dead}\x1f#{pane_pid}\x1f",
        folder_of_a_pane!(),
        "\x1f#{s/[\x01-\x1f\x7f]+/ /:@kovan-agent}\x1f#{s/[\x01-\x1f\x7f]+/ /:pane_current_command}"
    );
    let raw = mux.query(&["-N", "list-panes", "-a", "-F", format])?;
    let mut seen = HashSet::new();
    let mut found = vec![];
    for row in raw.lines() {
        let [id, dead, pid, dir, tag, command] = row.split('\x1f').collect::<Vec<_>>()[..] else {
            return Err(io::Error::other("unsupported pane metadata"));
        };
        let dir = folder(dir);
        if dead != "0" || !seen.insert(id) || !folders.contains(dir.as_str()) {
            continue;
        }
        found.extend(agents::kind(tag, command, pid).map(|agent| (agent, dir)));
    }
    Ok(found)
}

fn snapshot(mux: &Mux) -> io::Result<Taken> {
    let target = mux
        .anchor
        .as_deref()
        .filter(|t| t.starts_with('$'))
        .ok_or_else(|| io::Error::other("use -t SESSION"))?;
    // A task or a folder can hold a line break or our own separator. tmux takes them out, so that one odd pane never spoils the
    // rows of all.
    let format = concat!(
        "#{window_index}\x1f#{window_active}\x1f#{s/[\x01-\x1f\x7f]+/ /:window_name}\x1f#{window_layout}\x1f",
        "#{?@kovan-sidebar,1,0}\x1f",
        folder_of_a_pane!(),
        "\x1f#{s/[\x01-\x1f\x7f]+/ /:@kovan-task}\x1f",
        "#{s/[\x01-\x1f\x7f]+/ /:@kovan-lane}\x1f#{s/[\x01-\x1f\x7f]+/ /:@kovan-name}\x1f#{pane_active}\x1f",
        "#{s/[\x01-\x1f\x7f]+/ /:@kovan-agent}\x1f#{s/[\x01-\x1f\x7f]+/ /:pane_current_command}\x1f#{pane_pid}\x1f#{pane_dead}"
    );
    let mut windows: Vec<Window> = vec![];
    let mut seats = vec![];
    let raw = mux.query(&["-N", "list-panes", "-s", "-t", target, "-F", format])?;
    for row in raw.lines() {
        let cols: Vec<_> = row.split('\x1f').collect();
        let [idx, current, title, layout, side, dir, task, lane, label, active, tag, command, pid, dead] =
            cols.as_slice()
        else {
            return Err(io::Error::other("unsupported pane metadata"));
        };
        // A pane always began somewhere. A cut answer is asked for again by `query`; this is the net below it, so that the root
        // is never written over a folder that is known.
        if dir.is_empty() {
            return Err(super::whole::unanswered());
        }
        let index = idx
            .parse::<u32>()
            .map_err(|_| io::Error::other("invalid window index"))?;
        if windows.last().is_none_or(|w| w.index != index) {
            windows.push(Window {
                index,
                name: Some(kept(title))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| "window".into()),
                layout: layout.to_string(),
                current: *current == "1",
                sidebar: false,
                panes: vec![],
            });
        }
        let w = windows.last_mut().unwrap();
        if *side == "1" {
            require(
                !w.sidebar && w.panes.is_empty(),
                "expected one leftmost sidebar",
            )?;
            w.sidebar = true;
        } else {
            let agent = (*dead == "0").then(|| agents::kind(tag, command, pid));
            if let Some(agent) = agent.flatten() {
                seats.push(agents::Seat {
                    window: index,
                    pane: w.panes.len(),
                    agent: agent.into(),
                    alone: false,
                });
            }
            w.panes.push(Pane {
                dir: folder(dir),
                task: kept(task),
                lane: Some(*lane)
                    .filter(|lane| matches!(*lane, "todo" | "doing" | "review" | "done"))
                    .unwrap_or_default()
                    .to_owned(),
                label: kept(label),
                active: *active == "1",
            });
        }
    }
    validate(&windows)?;
    let data = serde_json::to_vec(&windows)?;
    require(data.len() <= 4 * 1024 * 1024, "checkpoint exceeds 4 MiB")?;
    // Each session has a checkpoint of its own, but a conversation belongs to a folder: an agent of the same kind in another
    // session would take the same one. Without an answer nobody is alone, and the offer is the program's own list.
    let dir = |seat: &agents::Seat| {
        let at = windows.iter().find(|w| w.index == seat.window);
        at.map_or("", |w| w.panes[seat.pane].dir.as_str())
    };
    if !seats.is_empty() {
        let all = everywhere(mux, &seats.iter().map(dir).collect());
        for seat in &mut seats {
            let same = |found: &&(&str, String)| found.0 == seat.agent && found.1 == dir(seat);
            let count = all
                .as_ref()
                .map_or(0, |all| all.iter().filter(same).count());
            seat.alone = count == 1;
        }
    }
    Ok(Taken {
        windows: windows.len(),
        data,
        seats,
    })
}

pub(super) fn save(mux: &Mux, name: &str) -> io::Result<()> {
    require(
        !name.starts_with("auto-"),
        "names starting with auto- are kept for automatic checkpoints",
    )?;
    let file = path(mux, name)?;
    let taken = snapshot(mux)?;
    // Publish only complete checkpoints. A concurrent save must still lose
    // with AlreadyExists rather than replacing the first writer's file.
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let publish = || -> io::Result<()> {
        output.write_all(&taken.data)?;
        output.sync_all()?;
        drop(output);
        use rustix::fs::{renameat_with, RenameFlags, CWD};
        renameat_with(CWD, &tmp, CWD, &file, RenameFlags::NOREPLACE)?;
        Ok(())
    };
    if let Err(error) = publish() {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    File::open(file.parent().unwrap())?.sync_all()?;
    println!("Saved {} windows to {}", taken.windows, file.display());
    if let Err(e) = agents::write(&file, &taken.data, taken.seats, None, None) {
        println!("Which agents sat there could not be noted: {e}");
    }
    Ok(())
}

/// #12: identity of one tmux server instance and its sessions' automatic checkpoints.
/// Every name is `auto-HASH-START-PID-SESSION`: HASH is FNV-1a of the full socket path, START
/// and PID are the server's `start_time` and `pid`. A new server of the same socket therefore
/// never writes the file of one that stopped; no clock comparison or rename is involved.
#[derive(Clone)]
pub(super) struct Instance {
    server: Mux,
    prefix: String,
    own: String,
}

impl Instance {
    /// Read `socket_path`, `start_time` and `pid` of the server that holds session `sid`.
    pub(super) fn of(mux: &Mux, sid: &str) -> Option<Self> {
        let place = mux
            .query(&[
                "display-message",
                "-p",
                "-t",
                sid,
                "#{socket_path}\x1f#{start_time}\x1f#{pid}",
            ])
            .ok()?;
        let [socket, start, pid] = place.split('\x1f').collect::<Vec<_>>()[..] else {
            return None;
        };
        let (start, pid) = (start.parse::<u64>().ok()?, pid.parse::<u32>().ok()?);
        let server = Mux {
            socket: vec!["-S".into(), socket.into()],
            anchor: Some(sid.to_owned()),
        };
        let prefix = Self::prefix(socket);
        let own = format!("{prefix}{start}-{pid}-");
        Some(Self {
            server,
            prefix,
            own,
        })
    }

    /// How the names of all automatic checkpoints of a socket begin.
    fn prefix(socket: &str) -> String {
        format!("auto-{:08x}-", fnv1a(socket.as_bytes()))
    }

    /// Whether a session of this name is kept in this checkpoint. What the file beside it says is held against its own name.
    fn name_fits(&self, checkpoint: &str, session: &str) -> bool {
        self.server_of(checkpoint).is_some_and(|(start, pid)| {
            let by = Self {
                server: self.server.clone(),
                prefix: self.prefix.clone(),
                own: format!("{}{start}-{pid}-", self.prefix),
            };
            by.name(session) == checkpoint
        })
    }

    /// Keeps `session` as it stands now, under its own name. The sidebar does the same, but only every 30 seconds.
    fn keep_now(&self, session: &str) -> io::Result<()> {
        let taken = snapshot(&self.server)?;
        let name = self.name(session);
        let file = path(&self.server, &name)?;
        let layout = taken.data.clone();
        store(&mut None, &file, name, taken.data, |_| true)?;
        agents::write(&file, &layout, taken.seats, made::here(), Some(session))
    }

    pub(super) fn socket(&self) -> &str {
        &self.server.socket[1]
    }

    /// The checkpoint name of `session` on this server instance, within the 48-byte limit.
    /// A session name that had to be cleaned or cut ends in `_` and 8 hex digits of its own
    /// hash, so two sessions never share a file.
    fn name(&self, session: &str) -> String {
        let clean: String = session
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let room = 48 - self.own.len();
        if clean == session && clean.len() <= room {
            return format!("{}{clean}", self.own);
        }
        let tag = format!("_{:08x}", fnv1a(session.as_bytes()));
        let keep = room.saturating_sub(tag.len()).min(clean.len());
        format!("{}{}{tag}", self.own, &clean[..keep])
    }

    /// Checkpoints of earlier servers on this socket, newest server first (by START, then by
    /// file time). Checkpoints of servers beyond the AUTO_KEEP newest that are also older than
    /// AUTO_KEEP_AGE, and partial files older than an hour, are removed best-effort: one
    /// regular file at a time, only names this socket's servers write, never a directory.
    pub(super) fn previous(&self) -> io::Result<Checkpoints> {
        let (names, stale) = self.earlier()?;
        for file in stale {
            let _ = agents::forget(&file);
        }
        Ok(names)
    }

    /// The checkpoints that earlier servers of this socket left, those of the newest server first, and the files that a start may
    /// remove. This itself removes nothing.
    fn earlier(&self) -> io::Result<(Checkpoints, Vec<PathBuf>)> {
        let dir = path(&self.server, "probe")?
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| io::Error::other("no state directory"))?;
        let mut found: Vec<(u64, SystemTime, String, PathBuf)> = vec![];
        let mut stale = vec![];
        for entry in fs::read_dir(&dir)?.flatten() {
            let Some(file) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(name) = file
                .strip_prefix("workspace-v1-")
                .filter(|n| n.starts_with(&self.prefix))
            else {
                continue;
            };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            let Ok(modified) = meta.modified() else {
                continue;
            };
            let age = modified.elapsed().unwrap_or_default();
            if !meta.is_file() {
                continue;
            }
            if name.ends_with(".tmp") {
                if age > Duration::from_secs(3600) {
                    stale.push(entry.path());
                }
                continue;
            }
            let Some(name) = name.strip_suffix(".json") else {
                continue;
            };
            let mut parts = name[self.prefix.len()..].splitn(3, '-');
            let (Some(start), Some(pid), Some(_)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if start.parse::<u64>().is_err()
                || pid.parse::<u32>().is_err()
                || session_name(name).is_err()
            {
                continue;
            }
            if !name.starts_with(&self.own) {
                let server = format!("{}{start}-{pid}-", self.prefix);
                found.push((start.parse().unwrap_or(0), modified, server, entry.path()));
            }
        }
        // Order servers by START, then by their newest file (PIDs are not chronological).
        let mut servers: Vec<(u64, SystemTime, String)> = vec![];
        for (start, modified, server, _) in &found {
            match servers.iter_mut().find(|s| &s.2 == server) {
                Some(s) => s.1 = s.1.max(*modified),
                None => servers.push((*start, *modified, server.clone())),
            }
        }
        servers.sort_unstable_by_key(|s| std::cmp::Reverse((s.0, s.1)));
        let keep: Vec<&String> = servers.iter().take(AUTO_KEEP).map(|s| &s.2).collect();
        let mut names = vec![];
        for server in servers.iter().map(|s| &s.2) {
            for (_, modified, owner, file) in found.iter().filter(|f| &f.2 == server) {
                let name = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix("workspace-v1-"))
                    .and_then(|n| n.strip_suffix(".json"))
                    .unwrap_or_default()
                    .to_owned();
                let old = modified.elapsed().unwrap_or_default() > AUTO_KEEP_AGE;
                if keep.contains(&owner) || !old {
                    names.push((name, modified.elapsed().unwrap_or_default()));
                } else {
                    stale.push(file.clone());
                }
            }
        }
        Ok((names, stale))
    }

    /// The session name to checkpoint when `window` holds the session's first sidebar (one
    /// writer per session), `None` when another sidebar writes or the name is empty. Fails
    /// when the server behind the socket is no longer the one this instance was read from.
    fn writer(&self, window: &str) -> io::Result<Option<String>> {
        let sid = self.server.anchor.as_deref().unwrap_or_default();
        let place = self.server.query(&[
            "display-message",
            "-p",
            "-t",
            sid,
            "#{start_time}-#{pid}-\x1f#{session_name}",
        ])?;
        let (id, session) = place.split_once('\x1f').unwrap_or_default();
        require(self.is_own(id), "the server behind the socket changed")?;
        let first = self
            .server
            .query(&[
                "list-panes",
                "-s",
                "-t",
                sid,
                "-F",
                "#{?@kovan-sidebar,#{window_id},}",
            ])?
            .lines()
            .find(|w| !w.is_empty())
            .map(str::to_owned);
        Ok((first.as_deref() == Some(window) && !session.is_empty()).then(|| session.to_owned()))
    }

    /// Whether `id`, the `START-PID-` a server reports now, names the server this instance
    /// was read from. An empty or partial answer is never this server.
    fn is_own(&self, id: &str) -> bool {
        format!("{}{id}", self.prefix) == self.own
    }

    /// Whether a session of this server now checkpoints under `name`. A failed query counts
    /// as claimed: a file is removed only when it is known to belong to no session.
    fn claimed(&self, name: &str) -> bool {
        match self
            .server
            .query(&["list-sessions", "-F", "#{session_name}"])
        {
            Ok(sessions) => sessions.lines().any(|s| self.name(s) == name),
            Err(_) => true,
        }
    }

    /// #12: the start hint: every kept earlier server's checkpoints with their age, or nothing.
    pub(super) fn hint(&self) -> Vec<String> {
        let previous = self.previous().unwrap_or_default();
        if previous.is_empty() {
            return vec![];
        }
        let socket = format!("'{}'", self.socket().replace('\'', "'\\''"));
        let mut lines =
            vec!["Layouts saved automatically by earlier servers of this socket:".to_owned()];
        for (name, age) in previous {
            let age = ago(age);
            lines.push(format!(
                "  kovan -S {socket} recover-workspace {name} NEW-NAME   ({age})"
            ));
        }
        lines
    }
}

/// #12: FNV-1a, 32 bits: a stable short tag of the socket path in checkpoint names.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)
    })
}

/// Why the sidebar of this pane cannot save the layout. Empty or absent: it can.
const UNSAVED: &str = "@kovan-unsaved";

/// A sidebar with KOVAN_CHECKPOINTS=off says so to `kovan -L SERVER checkpoints`. It was asked not to save, so its row stays calm.
pub(super) fn switched_off(mux: &Mux, pane: &str) {
    let reason = "switched off by KOVAN_CHECKPOINTS=off";
    let _ = mux.query(&["set-option", "-pt", pane, "--", UNSAVED, reason]);
}

/// What the first sidebar of a session, the one that writes, says about its saves: nothing, or why there are none.
/// `None` without a sidebar.
fn first_sidebar(mux: &Mux, sid: &str) -> io::Result<Option<String>> {
    let format = format!("#{{?@kovan-sidebar,1,0}}#{{{UNSAVED}}}");
    let panes = mux.query(&["-N", "list-panes", "-s", "-t", sid, "-F", &format])?;
    let first = panes.lines().find_map(|row| row.strip_prefix('1'));
    Ok(first.map(str::to_owned))
}

fn to_say(missed: u32, saved: bool) -> bool {
    missed > 1 || (missed == 1 && !saved)
}

fn ago(age: Duration) -> String {
    match age.as_secs() / 60 {
        0 => "just now".to_owned(),
        m if m < 120 => format!("{m} min ago"),
        m if m < 48 * 60 => format!("{} h ago", m / 60),
        m => format!("{} days ago", m / 60 / 24),
    }
}

/// `kovan -L SERVER checkpoints`: for each session of one running server, when its layout was saved last, or why it is not.
pub(super) fn saved(mux: &Mux) -> io::Result<()> {
    let sessions = mux.query(&["-N", "list-sessions", "-F", "#{session_id} #{session_name}"])?;
    let mut out = io::stdout().lock();
    if sessions.is_empty() {
        writeln!(out, "No session is open on this server.")?;
    }
    for (sid, session) in sessions.lines().filter_map(|row| row.split_once(' ')) {
        let instance = Instance::of(mux, sid)
            .ok_or_else(|| io::Error::other("could not identify the server"))?;
        let writer = first_sidebar(mux, sid);
        let file = path(&instance.server, &instance.name(session));
        let last = file
            .as_ref()
            .ok()
            .and_then(|file| fs::symlink_metadata(file).ok()?.modified().ok())
            .map(|time| ago(time.elapsed().unwrap_or_default()));
        let now = match (writer, file) {
            (Err(fault), _) => format!("unknown: {fault}"),
            (Ok(None), _) => "NOT SAVED: no sidebar is open in it".to_owned(),
            (Ok(Some(reason)), _) if !reason.is_empty() => {
                format!("NOT SAVED: {}", super::clean(&reason))
            }
            (_, Err(fault)) => format!("NOT SAVED: {fault}"),
            _ if last.is_some() => "saved".to_owned(),
            _ => "no save yet".to_owned(),
        };
        let last = last.map_or(String::new(), |age| format!(", last change written {age}"));
        writeln!(out, "{}: {now}{last}", super::clean(session))?;
    }
    Ok(())
}

/// #12: the sidebar's automatic checkpoint of one session. `tick` replaces the file
/// atomically if the session's layout or task metadata changed.
pub(super) struct AutoCheckpoint {
    instance: Instance,
    window: String,
    pane: String,
    saved: Option<(String, Vec<u8>)>,
    missed: u32,
    said: bool,
    watch: Arc<SaveWatch>,
}

/// What the list knows of the saves beside it. One that never comes back cannot say so itself.
pub(super) struct SaveWatch {
    server: Mux,
    pane: String,
    begun: Mutex<Instant>,
    said: AtomicBool,
}

impl SaveWatch {
    /// Whether no save has begun for two rounds: the disk does not answer the last one, or its thread has ended. The reason
    /// goes to where `unsaved` puts its own.
    pub(super) fn is_lost(&self) -> bool {
        let lost = self
            .begun
            .lock()
            .map_or(true, |at| at.elapsed() > 2 * AUTO_EVERY);
        if lost && !self.said.swap(true, Ordering::Relaxed) {
            let reason = "the last save has not come back for a minute";
            let _ = self
                .server
                .query(&["set-option", "-pt", &self.pane, "--", UNSAVED, reason]);
        }
        lost
    }
}

impl AutoCheckpoint {
    /// The checkpoint kept by the sidebar of `window`; it writes only while that window holds
    /// the session's first sidebar, and follows a renamed session.
    pub(super) fn new(instance: Instance, window: &str, pane: &str) -> Self {
        let watch = Arc::new(SaveWatch {
            server: instance.server.clone(),
            pane: pane.to_owned(),
            begun: Mutex::new(Instant::now()),
            said: AtomicBool::new(false),
        });
        Self {
            instance,
            watch,
            window: window.to_owned(),
            pane: pane.to_owned(),
            saved: None,
            missed: 0,
            said: false,
        }
    }

    /// Save now and then every AUTO_EVERY, as long as the sidebar lives. This goes on beside the list and never in its way: a
    /// save waits for the disk, and a busy one takes seconds. `say` hears each time whether the sidebar has to say that this
    /// layout is not saved.
    pub(super) fn run(mut self, say: impl Fn(bool) + Send + 'static) -> io::Result<Arc<SaveWatch>> {
        let watch = self.watch.clone();
        std::thread::Builder::new()
            .name("sidebar-save".into())
            .spawn(move || loop {
                let begun = Instant::now();
                if let Ok(mut last) = self.watch.begun.lock() {
                    *last = begun;
                }
                say(self.unsaved());
                std::thread::sleep(AUTO_EVERY.saturating_sub(begun.elapsed()));
            })
            .map(|_| watch)
    }

    /// Save, and answer whether the sidebar has to say that this layout is not saved: at once while there is
    /// no save yet, else from the second failure on, because a busy server can miss one. The reason goes to the sidebar's
    /// own pane, where `kovan -L SERVER checkpoints` and the session's other sidebars find it: a person looks at the one in
    /// front of them, and only the first one writes. A full disk has no room for it, tmux has.
    fn unsaved(&mut self) -> bool {
        let result = self.tick();
        // It has come back after all, so the word of the list is over.
        self.said |= self.watch.said.swap(false, Ordering::Relaxed);
        self.missed = if result.is_err() { self.missed + 1 } else { 0 };
        let say = to_say(self.missed, self.saved.is_some());
        if say || self.said {
            let reason = result.err().map(|e| kept(&super::clean(&e.to_string())));
            let reason = reason.unwrap_or_default();
            let _ = self.instance.server.query(&[
                "set-option",
                "-pt",
                &self.pane,
                "--",
                UNSAVED,
                &reason,
            ]);
        }
        self.said = say;
        let sid = self.instance.server.anchor.as_deref().unwrap_or_default();
        let first = first_sidebar(&self.instance.server, sid);
        say || first.is_ok_and(|first| first.is_some_and(|why| !why.is_empty()))
    }

    fn tick(&mut self) -> io::Result<bool> {
        // Another server on the same socket is never written under this server's name.
        let Some(session) = self.instance.writer(&self.window)? else {
            return Ok(false);
        };
        let name = self.instance.name(&session);
        let taken = snapshot(&self.instance.server)?;
        let file = path(&self.instance.server, &name)?;
        let instance = &self.instance;
        let layout = taken.data.clone();
        let written = store(&mut self.saved, &file, name, taken.data, |old| {
            instance.claimed(old)
        })?;
        // An agent comes or goes without a change of the layout. The layout is safe here, so a failure is no missed save.
        let _ = agents::write(&file, &layout, taken.seats, made::here(), Some(&session));
        Ok(written)
    }
}

/// #12: keep `file` equal to `data` and remember it in `saved`. Nothing is written while the
/// remembered name and bytes are unchanged and the file holds them. A file that went missing
/// (a recovery retired it, or another session's rename removed it) or holds something else (a
/// second sidebar was about to end with an older save) is written again.
/// After a session rename the file under the old name is removed, unless `claimed` reports
/// that a session checkpoints under that name now: a new session may have taken it.
fn store(
    saved: &mut Option<(String, Vec<u8>)>,
    file: &Path,
    name: String,
    data: Vec<u8>,
    claimed: impl FnOnce(&str) -> bool,
) -> io::Result<bool> {
    let held = || {
        fs::symlink_metadata(file).is_ok_and(|meta| meta.is_file())
            && fs::read(file).is_ok_and(|bytes| bytes == data)
    };
    if saved
        .as_ref()
        .is_some_and(|(n, d)| n == &name && d == &data)
        && held()
    {
        return Ok(false);
    }
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let written = (|| {
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        output.write_all(&data)?;
        output.sync_all()?;
        fs::rename(&tmp, file)?;
        File::open(file.parent().unwrap())?.sync_all()
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written?;
    if let Some((old, _)) = saved.take().filter(|(old, _)| old != &name) {
        if !claimed(old.as_str()) {
            let _ = agents::forget(&file.with_file_name(format!("workspace-v1-{old}.json")));
        }
    }
    *saved = Some((name, data));
    Ok(true)
}

/// Folders are removed while nobody looks, and that is no reason to refuse all the others: such a pane opens in the nearest
/// folder above that is still there. So does one whose folder cannot be named to tmux. One line for each says so.
fn stand_in(windows: &mut [Window]) -> Vec<String> {
    let mut gone = vec![];
    for w in windows {
        for p in &mut w.panes {
            let mut above = Path::new(&p.dir).ancestors().filter_map(Path::to_str);
            let there = above.find(|d| usable(d) && super::enterable(Path::new(d)));
            let there = there.unwrap_or("/").to_owned();
            if there != p.dir {
                let line = format!("{}:{}  {} -> {there}", w.index, w.name, p.dir);
                gone.push(super::clean(&line));
                p.dir = there;
            }
        }
    }
    gone
}

/// Waits until all shells have sat at their prompts for a moment, at most SETTLE. Whether it was the first.
fn settle(mut at_prompts: impl FnMut() -> bool) -> bool {
    let begun = Instant::now();
    let mut since = None;
    while let Some(left) = SETTLE.checked_sub(begun.elapsed()) {
        since = at_prompts().then(|| since.unwrap_or_else(Instant::now));
        if since.is_some_and(|since| since.elapsed() >= AT_REST) {
            return true;
        }
        std::thread::sleep(left.min(Duration::from_millis(20)));
    }
    false
}

/// Whether a shell is at its prompt there. One that edits its line takes the terminal out of line mode and its echo away behind its
/// startup files, and not before. A startup file that asks for one key can do both, too, but it leaves Enter alone, and a program in
/// raw mode does not leave the output alone: bash and fish read Enter as it is at the prompt, and zsh changes both ends of a line.
/// One that edits no line, as dash, never looks like that, and neither does a terminal whose shell has gone. It is opened for each
/// look alone: as long as somebody holds it, tmux does not see that its shell has ended.
fn at_prompt(tty: &Path) -> bool {
    use rustix::termios::{tcgetattr, InputModes, LocalModes, OutputModes};
    let flags = OFlags::RDONLY | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    unix::open(tty, flags, Mode::empty())
        .and_then(tcgetattr)
        .is_ok_and(|modes| {
            let (keys, ends) = (modes.local_modes, modes.input_modes);
            !keys.intersects(LocalModes::ICANON | LocalModes::ECHO)
                && modes.output_modes.contains(OutputModes::OPOST)
                && (!ends.contains(InputModes::ICRNL) || ends.contains(InputModes::INLCR))
        })
}

/// How many work panes of a session are open. An answer that tmux could not give counts as none.
fn open_panes(mux: &Mux, sid: &str) -> usize {
    let format = "#{pane_dead}#{@kovan-sidebar}";
    mux.query(&["-N", "list-panes", "-s", "-t", sid, "-F", format])
        .map_or(0, |rows| rows.lines().filter(|row| *row == "0").count())
}

pub(super) fn recover(mux: &Mux, name: &str, session: &str) -> io::Result<()> {
    let _lock = Mux::launch_lock()?;
    let back = rebuild(mux, name, session, session, true, true)?;
    if back.whole && name.starts_with("auto-") {
        // #12: a recovered automatic checkpoint is retired, so later starts stop naming it.
        if agents::forget(&back.file).is_ok() {
            println!("The automatic checkpoint {name} is retired.");
        }
    }
    Ok(())
}

/// A layout that stands again.
struct Back {
    sid: String,
    /// The checkpoint that it came from.
    file: PathBuf,
    /// Each pane is in its own folder.
    whole: bool,
    /// What stands now is kept under its name, or KOVAN does not keep this one by itself.
    kept: bool,
    /// The agents that sat there, each with the line that gets it back.
    offers: Vec<agents::Offer>,
    /// The panes in the order of the layout: the index of the window, the place in it, the pane of now, whether its folder is gone.
    panes: Vec<(u32, usize, String, bool)>,
}

/// Builds the checkpoint `name` as `session`; `shown` is the name that the person knows it by, and `say` whether a person reads
/// along. The caller holds the launch lock.
fn rebuild(
    mux: &Mux,
    name: &str,
    session: &str,
    shown: &str,
    own: bool,
    say: bool,
) -> io::Result<Back> {
    session_name(session)?;
    let file = path(mux, name)?;
    let meta = fs::symlink_metadata(&file)?;
    require(
        meta.is_file() && meta.len() <= 4 * 1024 * 1024 && meta.permissions().mode() & 0o077 == 0,
        "expected private checkpoint",
    )?;
    let data = fs::read(&file)?;
    let mut windows: Vec<Window> = serde_json::from_slice(&data)?;
    validate(&windows)?;
    let seats = agents::read(&file, &data);
    let folder = |p: &Pane| p.dir.clone();
    let folders: Vec<Vec<_>> = windows
        .iter()
        .map(|w| w.panes.iter().map(folder).collect())
        .collect();
    let gone = stand_in(&mut windows);
    super::launch::check_server(mux)?;
    let first = &windows[0];
    let layout: serde_json::Value = serde_json::from_str(&first.layout)?;
    let size = |key: &str| {
        layout["L"][key]
            .as_u64()
            .unwrap_or(80)
            .clamp(10, 4096)
            .to_string()
    };
    // No command: tmux opens the shell of the person, as it does for `kovan start`.
    let shell_dir = |p: &Pane| super::literal(&p.dir);
    // A server that this starts reads the settings of the person, unless it is KOVAN's own.
    let settings: &[&str] = if own { &["-f", "/dev/null"] } else { &[] };
    let (width, height) = (size("w"), size("h"));
    let (called, folder) = (super::literal(&first.name), shell_dir(&first.panes[0]));
    let begin = [
        "new-session",
        "-d",
        "-s",
        session,
        "-n",
        &called,
        "-c",
        &folder,
        "-x",
        &width,
        "-y",
        &height,
        "-P",
        "-F",
        "#{session_id} #{window_id}",
    ];
    let initial = mux.query(&[settings, &begin].concat())?;
    let (sid, first_id) = initial
        .split_once(' ')
        .ok_or_else(|| io::Error::other("missing session identity"))?;
    require(
        valid_id(sid, '$') && valid_id(first_id, '@'),
        "invalid session identity",
    )?;
    let ids = restore_windows(mux, &windows, sid, first_id, &shell_dir).map_err(|e| {
        io::Error::other(format!(
            "Partial recovery in {session}. Inspect it before retrying. {e}"
        ))
    })?;
    if say {
        println!(
            "Restored {} windows in {shown}. Shells only. Reopen agents manually.",
            windows.len()
        );
    }
    if say && !gone.is_empty() {
        println!(
            "These folders are gone, or KOVAN cannot open them. Each pane opened in the nearest folder above:"
        );
        for line in &gone {
            println!("  {line}");
        }
        println!("The checkpoint {name} is kept, for another try when they are back.");
    }
    // The startup files of a shell can end it. What is left behind them decides whether the layout came back.
    io::stdout().flush()?;
    // KOVAN's own sidebar is no shell and never sits at a prompt.
    let format = "#{?@kovan-sidebar,,#{pane_tty}}";
    let ttys = mux.query(&["-N", "list-panes", "-s", "-t", sid, "-F", format]);
    let ttys = ttys.unwrap_or_default();
    let ttys: Vec<&Path> = ttys
        .lines()
        .filter(|tty| !tty.is_empty())
        .map(Path::new)
        .collect();
    settle(|| !ttys.is_empty() && ttys.iter().all(|tty| at_prompt(tty)));
    let all: usize = windows.iter().map(|w| w.panes.len()).sum();
    let open = open_panes(mux, sid).max(open_panes(mux, sid));
    require(
        open >= all,
        &format!(
            "{open} of {all} panes are still open in {session}. The startup files of your shell may end it. \
             The checkpoint {name} is kept"
        ),
    )?;
    let offers = agents::offers(&seats, |window, pane| {
        let at = windows.iter().position(|w| w.index == window)?;
        let folder = folders[at].get(pane)?.clone();
        Some(agents::Place {
            id: ids[at].get(pane)?.clone(),
            window: format!("{window}:{}", windows[at].name),
            gone: folder != windows[at].panes[pane].dir,
            folder,
        })
    });
    if say && !offers.is_empty() {
        println!(
            "Agents that sat here. None was started. To get one back, type its line in its pane:"
        );
        for offer in &offers {
            println!("{offer}");
        }
    }
    let mut panes = vec![];
    for (at, w) in windows.iter().enumerate() {
        for (n, pane) in w.panes.iter().enumerate() {
            panes.push((w.index, n, ids[at][n].clone(), folders[at][n] != pane.dir));
        }
    }
    Ok(Back {
        sid: sid.to_owned(),
        whole: gone.is_empty(),
        kept: true,
        offers,
        panes,
        file,
    })
}

fn restore_windows(
    mux: &Mux,
    windows: &[Window],
    sid: &str,
    first_id: &str,
    dir: &impl Fn(&Pane) -> String,
) -> io::Result<Vec<Vec<String>>> {
    let mut chosen = String::new();
    let mut ids = vec![];
    for (n, w) in windows.iter().enumerate() {
        let dest = format!("{sid}:{}", w.index);
        let win = if n == 0 {
            let first = format!("{sid}:{first_id}");
            if mux.query(&["display-message", "-p", "-t", &first, "#{window_index}"])?
                != w.index.to_string()
            {
                mux.query(&["move-window", "-s", &first, "-t", &dest])?;
            }
            first
        } else {
            let id = mux.query(&[
                "new-window",
                "-d",
                "-t",
                &dest,
                "-n",
                &super::literal(&w.name),
                "-c",
                &dir(&w.panes[0]),
                "-P",
                "-F",
                "#{window_id}",
            ])?;
            require(valid_id(&id, '@'), "missing window identity")?;
            format!("{sid}:{id}")
        };
        if w.current {
            chosen = win.clone();
        }
        let mut pane = mux.query(&["display-message", "-p", "-t", &win, "#{pane_id}"])?;
        let mut focus = None;
        let mut own = vec![];
        for (i, p) in w.panes.iter().enumerate() {
            if i != 0 {
                pane = mux.query(&[
                    "split-window",
                    "-d",
                    "-t",
                    &format!("{win}.{pane}"),
                    "-c",
                    &dir(p),
                    "-P",
                    "-F",
                    "#{pane_id}",
                ])?;
                mux.query(&["select-layout", "-t", &win, "tiled"])?;
            }
            require(valid_id(&pane, '%'), "missing pane identity")?;
            own.push(pane.clone());
            let addr = format!("{win}.{pane}");
            if p.active {
                focus = Some(addr.clone());
            }
            for (key, value) in [
                ("@kovan-task", &p.task),
                ("@kovan-lane", &p.lane),
                ("@kovan-name", &p.label),
            ] {
                if !value.is_empty() {
                    mux.query(&["set-option", "-pt", &addr, "--", key, value])?;
                }
            }
        }
        if w.sidebar {
            let mut local = mux.clone();
            local.anchor = Some(win.clone());
            local.open_locked()?;
        }
        mux.query(&["select-layout", "-t", &win, &w.layout])?;
        if let Some(target) = focus {
            mux.query(&["select-pane", "-t", &target])?;
        }
        ids.push(own);
    }
    mux.query(&["select-window", "-t", &chosen])?;
    mux.query(&["set-option", "-t", sid, "@kovan-session", "1"])?;
    mux.query(&["set-option", "-t", sid, "mouse", "on"])?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn instance(socket: &str, start: u64, pid: u32) -> Instance {
        let prefix = format!("auto-{:08x}-", fnv1a(socket.as_bytes()));
        Instance {
            server: Mux {
                socket: vec!["-S".into(), socket.into()],
                anchor: Some("$0".into()),
            },
            own: format!("{prefix}{start}-{pid}-"),
            prefix,
        }
    }
    #[test]
    fn a_save_that_never_comes_back_is_said_by_the_list() {
        let watch = |age: Duration| SaveWatch {
            server: instance("/nobody/listens", 1_766_000_000, 4242).server,
            pane: "%1".into(),
            begun: Mutex::new(Instant::now().checked_sub(age).unwrap()),
            said: AtomicBool::new(false),
        };
        // A save that takes long, or the next one a little late, is no lost one.
        for age in [Duration::ZERO, AUTO_EVERY, AUTO_EVERY * 19 / 10] {
            assert!(!watch(age).is_lost(), "{age:?}");
        }
        let lost = watch(AUTO_EVERY * 21 / 10);
        assert!(lost.is_lost() && lost.is_lost());
        assert!(lost.said.load(Ordering::Relaxed));
        *lost.begun.lock().unwrap() = Instant::now();
        assert!(!lost.is_lost());
    }
    #[test]
    fn checkpoint_names_are_valid_and_unique_per_socket_and_server() {
        let a = instance("/tmp/tmux-501/kovan", 1_766_000_000, 4242).name("main");
        assert!(session_name(&a).is_ok(), "{a}");
        // the same socket file name in another directory is another server
        assert_ne!(
            a,
            instance("/other/kovan", 1_766_000_000, 4242).name("main")
        );
        // a later server of the same socket never writes the earlier one's file
        assert_ne!(
            a,
            instance("/tmp/tmux-501/kovan", 1_766_000_000, 4243).name("main")
        );
        let long = instance("/x", 1_766_000_000, 4_194_304).name(&"s.s".repeat(30));
        assert!(long.len() <= 48 && session_name(&long).is_ok(), "{long}");
        let i = instance("/x", 1_766_000_000, 4_194_304);
        assert_ne!(
            i.name("customer-frontend-api"),
            i.name("customer-frontend-web")
        );
        assert_ne!(i.name("a b"), i.name("a_b"));
        assert!(i.name("main").ends_with("-main"));
    }
    #[test]
    fn only_the_server_an_instance_was_read_from_is_its_own() {
        // #12: the check before every write. A sidebar does not outlive its server, so no
        // shell test reaches it.
        let i = instance("/x", 1_766_000_000, 4242);
        assert!(i.is_own("1766000000-4242-"));
        for other in [
            "",
            "-",
            "4242-",
            "1766000000-4242",
            "1766000000-4243-",
            "1766000001-4242-",
            "6000000-4242-",
        ] {
            assert!(!i.is_own(other), "{other:?}");
        }
    }
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kovan-auto-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn cleanup_requires_owner_regular_type_and_single_link() {
        let dir = scratch("metadata");
        let file = File::create(dir.join("example")).unwrap();
        let mut meta = unix::fstat(&file).unwrap();
        assert!(owned_file(&meta));
        meta.st_uid = meta.st_uid.wrapping_add(1);
        assert!(!owned_file(&meta));
        meta.st_uid = geteuid().as_raw();
        meta.st_nlink = 2;
        assert!(!owned_file(&meta));
        meta.st_nlink = 1;
        for kind in [
            FileType::Symlink,
            FileType::Directory,
            FileType::Fifo,
            FileType::Socket,
        ] {
            meta.st_mode = kind.as_raw_mode();
            assert!(!owned_file(&meta));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn interrupted_apply_counts_only_successful_removals() {
        let root = scratch("partial-apply");
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let dir = File::open(&root).unwrap();
        let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        let age = Duration::from_secs(8 * 86400);
        let mut pending = Vec::new();
        for name in ["first", "second"] {
            let leaf = format!("workspace-v1-auto-01234567-100-{pid}-{name}.json");
            File::create(root.join(&leaf))
                .unwrap()
                .set_modified(SystemTime::now() - age)
                .unwrap();
            let st = unix::statat(&dir, &leaf, AtFlags::SYMLINK_NOFOLLOW).unwrap();
            pending.push((leaf, st, age));
        }
        let first = root.join(&pending[0].0);
        let second = root.join(&pending[1].0);
        fs::write(&second, "changed after scan").unwrap();
        let err = remove_pending(&dir, pending, &mut Totals::default()).unwrap_err();
        assert!(!first.exists());
        assert_eq!(fs::read_to_string(second).unwrap(), "changed after scan");
        assert!(err.to_string().contains("Removed 1 file"), "{err}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_thresholds_are_strict() {
        let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        for (ext, limit) in [("json", 604800), ("42.tmp", 3600)] {
            let leaf = format!("workspace-v1-auto-01234567-100-{pid}-demo.{ext}");
            let auto = automatic(&leaf).unwrap();
            assert!(!eligible(&auto, Duration::from_secs(limit)));
            assert!(eligible(
                &auto,
                Duration::from_secs(limit) + Duration::from_nanos(1)
            ));
        }
    }

    fn put(
        dir: &Path,
        saved: &mut Option<(String, Vec<u8>)>,
        name: &str,
        data: &[u8],
        taken: &str,
    ) -> bool {
        let file = dir.join(format!("workspace-v1-{name}.json"));
        store(saved, &file, name.to_owned(), data.to_vec(), |old| {
            old == taken
        })
        .unwrap()
    }
    #[test]
    fn a_rename_keeps_the_checkpoint_of_a_session_that_took_the_old_name() {
        let dir = scratch("rename");
        let at = |name: &str| dir.join(format!("workspace-v1-{name}.json"));
        // "main" is checkpointed and renamed to "work"; a new session "main" writes before
        // the renamed session's next tick.
        let (mut renamed, mut newcomer) = (None, None);
        assert!(put(&dir, &mut renamed, "x-main", b"one", ""));
        assert!(put(&dir, &mut newcomer, "x-main", b"two", ""));
        assert!(put(&dir, &mut renamed, "x-work", b"one", "x-main"));
        assert_eq!(fs::read(at("x-main")).unwrap(), b"two".to_vec());
        assert_eq!(fs::read(at("x-work")).unwrap(), b"one".to_vec());
        // A name that no session holds any more is cleaned up.
        assert!(put(&dir, &mut renamed, "x-next", b"one", ""));
        assert!(!at("x-work").exists() && at("x-main").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn shells_at_their_prompts_end_the_wait_and_others_get_all_of_it() {
        let mut turn = false;
        let now_and_then = move || {
            turn = !turn;
            turn
        };
        std::thread::scope(|scope| {
            let rest = scope.spawn(|| settle(|| true));
            let busy = scope.spawn(|| settle(|| false));
            let asks = scope.spawn(|| settle(now_and_then));
            assert!(rest.join().unwrap());
            assert!(!busy.join().unwrap());
            assert!(!asks.join().unwrap());
        });
    }

    #[test]
    fn a_layout_that_is_not_saved_is_said_soon_and_one_missed_save_is_not() {
        for (missed, saved, say) in [
            (0, false, false),
            (1, false, true),
            (0, true, false),
            (1, true, false),
            (2, true, true),
        ] {
            assert_eq!(to_say(missed, saved), say, "{missed} {saved}");
        }
    }
    #[test]
    fn an_odd_name_or_folder_is_saved_as_recovery_takes_it() {
        for (text, saved) in [
            ("Tune labels", "Tune labels"),
            ("build;;", "build"),
            (";", ""),
            ("bahçe\u{7}", "bahçe"),
            (&"ş".repeat(300), &"ş".repeat(256)),
        ] {
            assert_eq!(kept(text), saved);
            assert!(field(&kept(text)));
        }
        let dir = scratch("folder");
        let real = dir.join("clone (deleted)");
        fs::create_dir_all(&real).unwrap();
        let (dir, real) = (dir.to_str().unwrap(), real.to_str().unwrap());
        for (there, saved) in [
            (dir.to_owned(), dir),
            (format!("{dir}/gone (deleted)"), &*format!("{dir}/gone")),
            // A folder can really have such a name.
            (real.to_owned(), real),
            (format!("{dir}/a;/b"), &*format!("{dir}/a;/b")),
            // These cannot be named to tmux, and recovery has to know that.
            (format!("{dir}/a;"), &*format!("{dir}/a;")),
            (format!("{dir}/a\u{7f}b/c"), &*format!("{dir}/a\u{7f}b/c")),
            (String::new(), "/"),
        ] {
            assert_eq!(folder(&there), saved, "{there}");
        }
        // Each pane that does not stand in its own folder has a line, and only those.
        let odd = format!("{dir}/a;");
        fs::create_dir(&odd).unwrap();
        let pane = |dir: &str| Pane {
            dir: dir.into(),
            task: String::new(),
            lane: String::new(),
            label: String::new(),
            active: false,
        };
        let mut windows = [Window {
            index: 1,
            name: "work".into(),
            layout: String::new(),
            current: true,
            sidebar: false,
            panes: vec![pane(dir), pane(&odd), pane(&format!("{dir}/gone"))],
        }];
        let said = stand_in(&mut windows);
        assert_eq!(
            said,
            [
                format!("1:work  {odd} -> {dir}"),
                format!("1:work  {dir}/gone -> {dir}")
            ]
        );
        assert!(windows[0].panes.iter().all(|p| p.dir == dir));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn an_unchanged_checkpoint_is_written_again_only_when_its_file_is_gone() {
        let dir = scratch("heal");
        let file = dir.join("workspace-v1-x-main.json");
        let mut saved = None;
        assert!(put(&dir, &mut saved, "x-main", b"one", ""));
        assert!(!put(&dir, &mut saved, "x-main", b"one", ""));
        assert!(put(&dir, &mut saved, "x-main", b"two", ""));
        // A recovery retired the file of a live session: the next tick writes it again.
        fs::remove_file(&file).unwrap();
        assert!(put(&dir, &mut saved, "x-main", b"two", ""));
        assert_eq!(fs::read(&file).unwrap(), b"two".to_vec());
        // Another sidebar has put an older save on top.
        fs::write(&file, b"one").unwrap();
        assert!(put(&dir, &mut saved, "x-main", b"two", ""));
        assert!(!put(&dir, &mut saved, "x-main", b"two", ""));
        assert_eq!(fs::read(&file).unwrap(), b"two".to_vec());
        // Only the checkpoint is left: no partial file.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
