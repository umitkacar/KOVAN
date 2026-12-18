//! A private tmux layout keeps the rail stationary. The real source client
//! owns its own PTY. No agent is reparented and no keys are replayed.
use super::{pretty, valid_id, Groups, Mux};
use crate::rail::{self, Item};
use std::{
    collections::{HashMap, VecDeque},
    env,
    io::{self, IsTerminal},
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn path(mux: &Mux, sid: &str, id: &str) -> io::Result<String> {
    let raw = mux.session_rows()?;
    let p = super::super::parse_inventory(&raw)?
        .into_iter()
        .find(|p| p.session == sid && p.id == id)
        .ok_or_else(|| io::Error::other("Pane moved or closed"))?;
    if p.dead {
        return Err(io::Error::other("Process exited"));
    }
    if p.in_mode {
        return Err(io::Error::other("Exit copy mode first"));
    }
    Ok(format!("{}:{}.{}", p.session, p.window, p.id))
}

pub(in crate::mux) fn managed(source: &str) -> bool {
    super::activity::Feed::load().managed(source)
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::mux) enum Mode {
    Monitor,
    Personal,
    Operator,
}

// Keyboard access is a local installation choice. A group list or an
// activity report can never authorize a terminal attachment.
fn operator_allowed(source: &str, mux: &Mux) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Grant {
        socket: String,
        keyboard: bool,
    }
    if !matches!(mux.socket.as_slice(), [flag,path] if flag=="-S" && path==source)
        || !managed(source)
    {
        return Ok(false);
    }
    let exe = env::current_exe()?;
    let Some(bin) = exe.parent().filter(|d| d.ends_with("bin")) else {
        return Ok(false);
    };
    let Some(prefix) = bin.parent() else {
        return Ok(false);
    };
    let file = prefix.join("lib/kovan/operator.toml");
    let meta = std::fs::symlink_metadata(&file)?;
    if !meta.is_file()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
        || meta.len() > 4096
    {
        return Ok(false);
    }
    let grant: Grant = toml::from_str(&std::fs::read_to_string(file)?)
        .map_err(|_| io::Error::other("Invalid operator configuration"))?;
    Ok(grant.keyboard && grant.socket == source)
}

fn desk_lock(mux: &Mux, target: &str) -> io::Result<std::fs::File> {
    let server = mux.query(&["-N", "display-message", "-p", "-t", target, "#{pid}"])?;
    let pid = server
        .parse::<u32>()
        .map_err(|_| io::Error::other("Missing server identity"))?;
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .ok_or_else(|| io::Error::other("Missing runtime directory"))?
        .join("kovan")
        .join(format!("desk-{pid}"));
    std::fs::create_dir_all(&dir)?;
    if !std::fs::symlink_metadata(&dir)?.is_dir() {
        return Err(io::Error::other("Invalid desk directory"));
    }
    let lock = std::fs::File::open(dir)?;
    lock.try_lock()
        .map_err(|_| io::Error::other("A KOVAN desk is already open for this server"))?;
    Ok(lock)
}

pub(in crate::mux) fn open(mux: Mux, groups: Option<&str>, mode: Mode) -> io::Result<()> {
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() || env::var_os("TMUX").is_some() {
        return Err(io::Error::other(
            "Run desk from a regular terminal outside tmux",
        ));
    }
    let target = if mux.socket.is_empty() {
        Mux {
            socket: vec!["-L".into(), "default".into()],
            anchor: mux.anchor,
        }
    } else {
        mux
    };
    let raw = target.session_rows()?;
    let entries = super::super::parse_inventory(&raw)?;
    let selected = entries
        .iter()
        .find(|p| p.active && !p.dead)
        .or_else(|| entries.iter().find(|p| !p.dead))
        .ok_or_else(|| io::Error::other("No live pane. Start a shell first."))?;
    launch(&target, selected.session, selected.id, groups, mode)
}

pub(super) fn launch(
    mux: &Mux,
    sid: &str,
    id: &str,
    groups: Option<&str>,
    mode: Mode,
) -> io::Result<()> {
    let dest = path(mux, sid, id)?;
    let core = crate::core_path();
    let core = core
        .to_str()
        .ok_or_else(|| io::Error::other("invalid core path"))?;
    let file = groups.unwrap_or("-");
    if file != "-" {
        Groups::load(file)?;
    }
    let source = mux.query(&["display-message", "-p", "-t", &dest, "#{socket_path}"])?;
    if !source.starts_with('/') || source.contains(';') || source.chars().any(char::is_control) {
        return Err(io::Error::other("Invalid source socket"));
    }
    let _lock = desk_lock(mux, &dest)?;
    if mode == Mode::Operator && !operator_allowed(&source, mux)? {
        return Err(io::Error::other(
            "Operator keyboard access is not enabled for this socket",
        ));
    }
    if mode == Mode::Personal && managed(&source) {
        return Err(io::Error::other(
            "Managed desks are read-only. Use the authorized input client.",
        ));
    }
    // Even an ignore-size read-only client can become the implicit client
    // for another process's tmux commands. Observers never attach.
    if mode == Mode::Monitor {
        let config = if file == "-" {
            Groups::default()
        } else {
            Groups::load(file)?
        };
        let standalone = Mux {
            socket: vec!["-S".into(), source],
            anchor: None,
        };
        let (sid, id) = (sid.to_owned(), id.to_owned());
        return monitor_sessions(standalone, config, sid, id);
    }
    let exe = env::current_exe()?;
    let bin = exe
        .to_str()
        .ok_or_else(|| io::Error::other("Invalid path"))?;
    let outer = format!(
        "kovan-desk-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let (w, _) = crossterm::terminal::size()?;
    if w < 60 {
        return Err(io::Error::other("Widen terminal to 60 columns for desk"));
    }
    let width = usize::from(w / 3).clamp(21, 38).to_string();
    // The first command attaches the only UI client. All options below
    // belong to its disposable server. The source server receives no options.
    let mut display = Command::new(crate::core_path());
    display.env_remove("KOVAN_OBSERVER");
    display.env_remove("TMUX").env_remove("TMUX_PANE").args([
        "-L",
        &outer,
        "-f",
        "/dev/null",
        "new-session",
        "-s",
        "desk",
        "-n",
        "KOVAN",
        "/usr/bin/env",
        "-u",
        "TMUX",
        "-u",
        "TMUX_PANE",
        core,
        "-N",
        "-S",
        &source,
        "attach-session",
        "-E",
        "-f",
        "ignore-size",
        "-t",
        &dest,
        ";",
        "set-option",
        "-s",
        "exit-unattached",
        "on",
        ";",
        "set-option",
        "status",
        "off",
        ";",
        "set-option",
        "prefix",
        "None",
        ";",
        "set-option",
        "prefix2",
        "None",
        ";",
        "set-option",
        "set-titles",
        "off",
        ";",
        "set-option",
        "mouse",
        "on",
        ";",
        "set-option",
        "-w",
        "pane-border-style",
        "fg=colour238,bg=colour234",
        ";",
        "set-option",
        "-w",
        "pane-active-border-style",
        "fg=colour239,bg=colour234",
        ";",
        "split-window",
        "-bhd",
        "-l",
        &width,
        bin,
        "internal-rail",
        &source,
        file,
        ";",
        "bind-key",
        "-n",
        "F9",
        "select-pane",
        "-L",
        ";",
        "bind-key",
        "-n",
        "F10",
        "select-pane",
        "-R",
    ]);
    if mode == Mode::Operator {
        // Never put initial keystrokes into another person's existing draft.
        display.args([";", "select-pane", "-L"]);
    }
    let result = display.status()?;
    if !result.success() {
        return Err(io::Error::other("KOVAN desk closed unexpectedly"));
    }
    Ok(())
}

#[derive(Clone)]
struct Connection {
    inside: Mux,
    outside: Mux,
    right: String,
    tty: String,
    pid: String,
}
impl Connection {
    fn check(&self) -> io::Result<(String, String)> {
        self.check_with(|| Duration::from_secs(3))
    }
    fn check_with(&self, left: impl Fn() -> Duration) -> io::Result<(String, String)> {
        let state = self.outside.query_with_timeout(
            &["list-panes", "-F", "#{pane_id} #{pane_tty} #{pane_pid}"],
            left(),
        )?;
        if !state
            .lines()
            .any(|row| row == format!("{} {} {}", self.right, self.tty, self.pid))
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let clients = self.inside.query_with_timeout(&[
            "-N",
            "list-clients",
            "-F",
            "#{client_tty} #{client_pid} #{session_id} #{pane_id}",
        ], left())?;
        let mut matches = clients.lines().filter_map(|l| {
            let fields: Vec<_> = l.split_whitespace().collect();
            match fields.as_slice() {
                [tty, pid, sid, pane]
                    if *tty == self.tty
                        && *pid == self.pid
                        && valid_id(sid, '$')
                        && valid_id(pane, '%') =>
                {
                    Some((sid.to_string(), pane.to_string()))
                }
                _ => None,
            }
        });
        let active = matches
            .next()
            .ok_or_else(|| io::Error::other("Waiting for terminal"))?;
        if matches.next().is_some() {
            return Err(io::Error::other("Ambiguous client"));
        }
        Ok(active)
    }
    fn activate(&self, key: &str) -> io::Result<()> {
        let (sid, pane) = key
            .split_once('/')
            .ok_or_else(|| io::Error::other("Pane unavailable"))?;
        if !valid_id(sid, '$') || !valid_id(pane, '%') {
            return Err(io::Error::other("Invalid pane"));
        }
        let mut session = self.inside.clone();
        session.anchor = Some(format!("{sid}:"));
        let dest = path(&session, sid, pane)?;
        self.check()?;
        self.inside
            .query(&["-N", "switch-client", "-E", "-c", &self.tty, "-t", &dest])?;
        self.outside.query(&["select-pane", "-t", &self.right])?;
        Ok(())
    }
}

pub(crate) fn monitor(mux: Mux, file: &str) -> io::Result<()> {
    let config = Groups::load(file)?;
    monitor_sessions(mux, config, String::new(), String::new())
}

const FRAME: Duration = Duration::from_millis(500);
const SESSION: Duration = Duration::from_millis(150);
const REFRESH: Duration = Duration::from_secs(2);

fn monitor_sessions(source: Mux, groups: Groups, sid: String, pane: String) -> io::Result<()> {
    let mut scan = Scan::default();
    rail::run_inner(
        move |end, force| {
            scan.snapshot(&source, &groups, end, force, || Ok((sid.clone(), pane.clone())))
        },
        |_| Ok(()),
        true,
        Some(FRAME),
    )
}

#[derive(Default)]
struct Observation {
    signal: String,
    observed: Option<Instant>,
    panes: Vec<super::Pane>,
    stale: bool,
}

// A desk is bound to one socket; session IDs are unique within it.
#[derive(Default)]
struct Scan {
    sessions: HashMap<String, Observation>,
    pending: VecDeque<String>,
    // FIFO candidate from the last complete probe, not yet dequeued.
    reserved: Option<(String, String)>,
}

struct Turn {
    at: Instant,
    panes: Option<Vec<super::Pane>>,
}

struct ScanOptions<'a> {
    end: Instant,
    force: bool,
    now: &'a dyn Fn() -> Instant,
}

// Membership is independent of the pane probe. The final record distinguishes
// a complete command sequence from a truncated successful read.
const PROBE: &[&str] = &[
    "-N",
    "list-sessions",
    "-F",
    "S#{session_id}\x1f#{s/[\x01-\x1f\x7f]/ /:session_name}",
    ";",
    "list-panes",
    "-a",
    "-F",
    concat!(
        "P#{session_id}\x1f#{pane_id}\x1f#{pane_output_generation}\x1f",
        "#{s/[\x01-\x1f\x7f]/ /:pane_title}"
    ),
    ";",
    "display-message",
    "-p",
    "END",
];

#[derive(Default)]
struct Signal {
    index: usize,
    text: String,
    invalid: bool,
    poll: bool,
}

impl Signal {
    fn record(&mut self, rest: &str) {
        let fields: Vec<_> = rest.split('\x1f').collect();
        let [id, generation, _] = fields.as_slice() else {
            self.invalid = true;
            return;
        };
        self.invalid |= !valid_id(id, '%') || !generation.bytes().all(|b| b.is_ascii_digit());
        // Cores without the generation format must not suppress output refresh.
        self.poll |= generation.is_empty();
        self.text.push_str(rest);
        self.text.push('\n');
    }

    fn usable(&self) -> bool {
        !self.invalid && !self.text.is_empty()
    }
}

impl Scan {
    fn snapshot(
        &mut self,
        source: &Mux,
        groups: &Groups,
        end: Instant,
        force: bool,
        preflight: impl FnOnce() -> io::Result<(String, String)> + Send,
    ) -> io::Result<rail::Frame> {
        let options = ScanOptions {
            end,
            force,
            now: &Instant::now,
        };
        self.snapshot_with(
            source,
            groups,
            options,
            || {
                let (sid, pane) = preflight()?;
                let left = end.saturating_duration_since(Instant::now());
                let pulse = source.query_with_timeout(PROBE, left)?;
                Ok((pulse, sid, pane))
            },
            |mux, limit| mux.list_before(Some(limit)),
        )
    }

    fn snapshot_with(
        &mut self,
        source: &Mux,
        groups: &Groups,
        options: ScanOptions<'_>,
        discover: impl FnOnce() -> io::Result<(String, String, String)> + Send,
        mut list: impl FnMut(&Mux, Instant) -> io::Result<Vec<super::Pane>>,
    ) -> io::Result<rail::Frame> {
        // Start known FIFO work alongside preflight and discovery. Join before
        // publication; never commit this read against unvalidated membership.
        let mut early = None;
        let (pulse, sid, pane) = if let Some((id, _)) = &self.reserved {
            let mut mux = source.clone();
            mux.anchor = Some(format!("{id}:"));
            std::thread::scope(|scope| {
                let probe = scope.spawn(discover);
                let at = (options.now)();
                let limit = at + SESSION;
                if limit <= options.end {
                    let panes = list(&mux, limit)
                        .ok()
                        .filter(|p| !p.is_empty() && (options.now)() <= limit);
                    early = Some(Turn { at, panes });
                }
                probe.join().expect("desk discovery panicked")
            })?
        } else {
            discover()?
        };
        self.update(source, groups, (&pulse, &sid, &pane), options, early, list)
    }

    fn update(
        &mut self,
        source: &Mux,
        groups: &Groups,
        (pulse, sid, pane): (&str, &str, &str),
        ScanOptions { end, force, now }: ScanOptions<'_>,
        early: Option<Turn>,
        mut list: impl FnMut(&Mux, Instant) -> io::Result<Vec<super::Pane>>,
    ) -> io::Result<rail::Frame> {
        let invalid = || io::Error::other("incomplete desk probe");
        let records = pulse.strip_suffix("\nEND").ok_or_else(invalid)?;
        let mut spaces = Vec::new();
        let mut signals = HashMap::<&str, Signal>::new();
        for line in records.lines() {
            let (tag, rest) = line.split_once('\x1f').unwrap_or((line, ""));
            if let Some(id) = tag.strip_prefix('P') {
                signals.get_mut(id).ok_or_else(invalid)?.record(rest);
                continue;
            }
            let id = tag
                .strip_prefix('S')
                .filter(|id| valid_id(id, '$'))
                .ok_or_else(invalid)?;
            let signal = Signal {
                index: spaces.len(),
                ..Signal::default()
            };
            if rest.is_empty() || rest.contains('\x1f') || signals.insert(id, signal).is_some() {
                return Err(invalid());
            }
            let mut mux = source.clone();
            mux.anchor = Some(format!("{id}:"));
            spaces.push(super::Space {
                session: rest.into(),
                name: rest.into(),
                sid: id.into(),
                socket: source.socket[1].clone(),
                mux,
                panes: Vec::new(),
                unavailable: false,
            });
        }
        if spaces.is_empty() {
            return Err(invalid());
        }

        self.sessions.retain(|id, _| signals.contains_key(id.as_str()));
        self.pending.retain(|id| signals.contains_key(id.as_str()));
        for s in &spaces {
            let obs = self.sessions.entry(s.sid.clone()).or_default();
            let signal = &signals[s.sid.as_str()];
            let due = force
                || !signal.usable()
                || signal.poll
                || obs.signal != signal.text
                || obs.observed.is_none_or(|at| now() >= at + REFRESH);
            if due && !obs.stale {
                obs.stale = true;
                self.pending.push_back(s.sid.clone());
            }
        }
        // Reconcile the overlapping turn only after validating the entire
        // probe. A changed signal cannot be certified by an earlier read.
        let mut remaining = self.pending.len();
        let mut attempted = early.is_some();
        if let Some(((id, previous), turn)) = self.reserved.take().zip(early) {
            self.pending.retain(|queued| queued != &id);
            if let Some(obs) = self.sessions.get_mut(&id) {
                remaining -= 1;
                let signal = &signals[id.as_str()];
                if let Some(panes) = turn.panes.filter(|_| signal.usable()) {
                    obs.panes = panes;
                    obs.observed = Some(turn.at);
                    obs.stale = previous != signal.text;
                    obs.signal = previous;
                }
                if obs.stale {
                    self.pending.push_back(id);
                }
            }
        }
        // Cold start or newly due work can use a short first attempt. It
        // never forfeits FIFO position on failure: the next frame overlaps
        // its full turn with discovery. Never spend a short tail on a second ID.
        for _ in 0..remaining {
            let start = now();
            let full = start + SESSION;
            if start >= end || (attempted && full > end) {
                break;
            }
            let id = self.pending.pop_front().unwrap();
            let signal = signals.get_mut(id.as_str()).unwrap();
            if !signal.usable() {
                self.pending.push_back(id);
                continue;
            }
            attempted = true;
            let limit = full.min(end);
            match list(&spaces[signal.index].mux, limit) {
                Ok(panes) if !panes.is_empty() && now() <= limit => {
                    let obs = self.sessions.get_mut(&id).unwrap();
                    obs.panes = panes;
                    obs.signal = std::mem::take(&mut signal.text);
                    obs.observed = Some(start);
                    obs.stale = false;
                }
                _ if full > end => {
                    self.pending.push_front(id);
                    break;
                }
                _ => self.pending.push_back(id),
            }
        }
        self.reserved = self.pending.iter().find_map(|id| {
            let signal = &signals[id.as_str()];
            signal.usable().then(|| (id.clone(), signal.text.clone()))
        });
        // Lend cached panes to the existing grouping code, then take them back.
        for s in &mut spaces {
            let obs = self.sessions.get_mut(&s.sid).unwrap();
            s.panes = std::mem::take(&mut obs.panes);
            s.unavailable = s.panes.is_empty();
        }
        let mut frame = rail::Frame::default();
        for mut s in groups.arrange(spaces) {
            let obs = self.sessions.get_mut(&s.sid).unwrap();
            // Absolute observation deadlines survive publication and queueing.
            let until = match obs.observed {
                Some(at) if !obs.stale => at + REFRESH,
                _ => now(),
            };
            for row in items(std::slice::from_ref(&s), sid, pane) {
                frame.deadlines.insert(row.key.clone(), until);
                frame.items.push(row);
            }
            obs.panes.append(&mut s.panes);
        }
        Ok(frame)
    }
}

pub(super) fn items(spaces: impl AsRef<[super::Space]>, sid: &str, pane: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for s in spaces.as_ref() {
        if s.unavailable && s.panes.is_empty() {
            out.push(Item {
                jobs: None,
                label: "Stale: unavailable".into(),
                active: false,
                state: "error".into(),
                key: String::new(),
                group: s.name.clone(),
            });
            continue;
        }
        for p in &s.panes {
            let label = pretty(p);
            let active = s.sid == sid && p.id == pane;
            let state = if p.agent.is_none() && p.state == "unknown" {
                "shell".into()
            } else {
                p.state.clone()
            };
            let mut item = Item {
                jobs: None,
                label,
                active,
                state,
                key: format!("{}/{}", s.sid, p.id),
                group: s.name.clone(),
            };
            item.jobs = p.activity.job_count;
            if p.agent.is_some() {
                if p.activity.activity_status == "unmapped" {
                    item.label = format!("◇ {}", item.label);
                } else if p.activity.activity_status == "unavailable" {
                    item.label = format!("? {}", item.label);
                } else if item.state == "unknown" && p.detail == "osc_title_idle" {
                    item.label = format!("{} ?", item.label);
                }
            }
            out.push(item);
        }
    }
    out
}
pub(crate) fn rail(mux: Mux, source: &str, file: &str) -> io::Result<()> {
    let anchor = mux
        .anchor
        .as_deref()
        .ok_or_else(|| io::Error::other("Run kovan desk"))?;
    let me = mux.query(&[
        "display-message",
        "-p",
        "-t",
        anchor,
        "#{socket_path} #{pane_pid}",
    ])?;
    if !me.contains("/kovan-desk-") || !me.ends_with(&format!(" {}", std::process::id())) {
        return Err(io::Error::other("Run kovan desk"));
    }
    let config = if file == "-" {
        Groups::default()
    } else {
        Groups::load(file)?
    };
    let inventory = mux.query(&["list-panes", "-F", "#{pane_id} #{pane_tty} #{pane_pid}"])?;
    let right = inventory
        .lines()
        .filter(|s| s.split_whitespace().next() != Some(anchor))
        .collect::<Vec<_>>();
    if right.is_empty() {
        return Ok(());
    }
    if right.len() != 1 {
        return Err(io::Error::other("Unexpected desk layout"));
    }
    let fields = right[0].split_whitespace().collect::<Vec<_>>();
    if fields.len() != 3
        || !valid_id(fields[0], '%')
        || !fields[1].starts_with("/dev/")
        || fields[2].parse::<u32>().is_err()
    {
        return Err(io::Error::other("Invalid terminal"));
    }
    let conn = Connection {
        inside: Mux {
            socket: vec!["-S".into(), source.to_owned()],
            anchor: None,
        },
        outside: mux,
        right: fields[0].into(),
        tty: fields[1].into(),
        pid: fields[2].into(),
    };
    let worker = conn.clone();
    let mut scan = Scan::default();
    // A newly maximized terminal can report the pre-maximize width at launch.
    // Resize only our own display pane, once per change of the outer window.
    let source = worker.inside.clone();
    let mut preflight = {
        let mut previous_width = 0;
        move |end: Instant| {
            let left = || end.saturating_duration_since(Instant::now());
            let pane = worker
                .outside
                .anchor
                .as_deref()
                .ok_or_else(|| io::Error::other("Missing rail"))?;
            let dimensions = worker.outside.query_with_timeout(&[
                "display-message",
                "-p",
                "-t",
                pane,
                "#{window_width} #{pane_width}",
            ], left())?;
            if let Some((full, current)) = dimensions.split_once(' ') {
                if let (Ok(full), Ok(current)) = (full.parse::<usize>(), current.parse::<usize>()) {
                    if full >= 60 && full != previous_width {
                        let target = (full / 3).clamp(21, 38);
                        if current != target {
                            worker.outside.query_with_timeout(&[
                                "resize-pane",
                                "-t",
                                pane,
                                "-x",
                                &target.to_string(),
                            ], left())?;
                        }
                        previous_width = full;
                    }
                }
            }
            worker.check_with(left)
        }
    };
    let result = rail::run_inner(
        move |end, force| scan.snapshot(&source, &config, end, force, || preflight(end)),
        |key| conn.activate(key),
        false,
        Some(FRAME),
    );
    if conn.check().is_ok() {
        let _ = conn.outside.query(&["detach-client", "-s", "desk"]);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::tests::space;
    use super::*;
    use std::cell::Cell;

    // Expand the production probe formats, not a separate test wire format.
    fn pulse(count: usize, generation: &str, title: &str) -> String {
        assert_eq!(&PROBE[..3], &["-N", "list-sessions", "-F"]);
        assert_eq!(&PROBE[4..8], &[";", "list-panes", "-a", "-F"]);
        assert_eq!(&PROBE[9..], &[";", "display-message", "-p", "END"]);
        let mut lines = Vec::new();
        for n in 1..=count {
            lines.push(
                PROBE[3]
                    .replace("#{session_id}", &format!("${n}"))
                    .replace("#{s/[\x01-\x1f\x7f]/ /:session_name}", &format!("team{n}")),
            );
        }
        for n in 1..=count {
            let (counter, name) = if n == 1 { (generation, title) } else { ("1", "b") };
            lines.push(
                PROBE[8]
                    .replace("#{session_id}", &format!("${n}"))
                    .replace("#{pane_id}", &format!("%{n}"))
                    .replace("#{pane_output_generation}", counter)
                    .replace("#{s/[\x01-\x1f\x7f]/ /:pane_title}", name),
            );
        }
        lines.push("END".into());
        lines.join("\n")
    }

    fn panes(mux: &Mux) -> Vec<crate::mux::Pane> {
        let sid = mux.anchor.as_deref().unwrap().trim_end_matches(':');
        let mut panes = space("test", sid, "team").panes;
        panes[0].id = sid.replace('$', "%");
        panes
    }

    fn tick(
        scan: &mut Scan,
        clock: &Cell<Instant>,
        pulse: &str,
        list: impl FnMut(&Mux, Instant) -> io::Result<Vec<crate::mux::Pane>>,
    ) -> io::Result<rail::Frame> {
        let source = Mux {
            socket: vec!["-L".into(), "test".into()],
            anchor: None,
        };
        let options = ScanOptions {
            end: clock.get() + FRAME,
            force: false,
            now: &|| clock.get(),
        };
        scan.update(
            &source,
            &Groups::default(),
            (pulse, "$1", "%1"),
            options,
            None,
            list,
        )
    }

    #[test]
    fn slow_preflight_and_discovery_still_refresh_a_session() {
        let start = Instant::now();
        let clock = std::sync::Mutex::new(start);
        let now = || *clock.lock().unwrap();
        let source = Mux {
            socket: vec!["-L".into(), "test".into()],
            anchor: None,
        };
        let mut scan = Scan::default();
        let options = ScanOptions {
            end: start + FRAME,
            force: false,
            now: &now,
        };
        let frame = scan
            .snapshot_with(
                &source,
                &Groups::default(),
                options,
                || {
                    *clock.lock().unwrap() += Duration::from_millis(200); // preflight
                    *clock.lock().unwrap() += Duration::from_millis(160); // probe
                    Ok((pulse(2, "1", "a"), "$1".into(), "%1".into()))
                },
                |mux, limit| {
                    assert_eq!(mux.anchor.as_deref(), Some("$1:"));
                    assert_eq!(limit, start + FRAME);
                    *clock.lock().unwrap() += Duration::from_millis(10);
                    Ok(panes(mux))
                },
            )
            .unwrap();
        assert_eq!(now(), start + Duration::from_millis(370));
        assert_eq!(frame.items[0].key, "$1/%1");
        assert_eq!(frame.deadlines["$1/%1"], start + Duration::from_millis(360) + REFRESH);
        assert!(frame.items[1].key.is_empty());
        assert!(frame.deadlines[""] <= now());
    }

    #[test]
    fn short_first_attempt_preserves_a_full_turn_before_the_next_probe_finishes() {
        let start = Instant::now();
        let clock = Cell::new(start + Duration::from_millis(360));
        let source = Mux {
            socket: vec!["-L".into(), "test".into()],
            anchor: None,
        };
        let mut scan = Scan::default();
        let now = || clock.get();
        let options = |end| ScanOptions {
            end,
            force: false,
            now: &now,
        };
        let probe = || Ok((pulse(1, "1", "a"), "$1".into(), "%1".into()));
        let first = scan
            .snapshot_with(
                &source,
                &Groups::default(),
                options(start + FRAME),
                probe,
                |_, limit| {
                    assert_eq!(limit, start + FRAME);
                    clock.set(limit);
                    Err(io::ErrorKind::TimedOut.into())
                },
            )
            .unwrap();
        assert!(first.items[0].key.is_empty());
        assert_eq!(scan.pending.front().unwrap(), "$1");

        let caller = std::thread::current().id();
        let second = scan
            .snapshot_with(
                &source,
                &Groups::default(),
                options(start + FRAME * 2),
                || {
                    assert_ne!(std::thread::current().id(), caller);
                    probe()
                },
                |mux, limit| {
                    assert_eq!(limit, start + FRAME + SESSION);
                    clock.set(limit);
                    Ok(panes(mux))
                },
            )
            .unwrap();
        assert_eq!(second.items[0].key, "$1/%1");
        assert_eq!(second.deadlines["$1/%1"], start + FRAME + REFRESH);
    }

    #[test]
    fn three_full_timeouts_cannot_starve_an_eighty_ms_session() {
        let start = Instant::now();
        let clock = Cell::new(start);
        let mut scan = Scan::default();
        let raw = pulse(4, "1", "a");
        let slow = |mux: &Mux, limit: Instant| {
            assert_eq!(limit, clock.get() + SESSION);
            if mux.anchor.as_deref() == Some("$4:") {
                clock.set(clock.get() + Duration::from_millis(80));
                Ok(panes(mux))
            } else {
                clock.set(limit);
                Err(io::ErrorKind::TimedOut.into())
            }
        };
        let first = tick(&mut scan, &clock, &raw, slow).unwrap();
        assert_eq!(clock.get(), start + SESSION * 3);
        assert_eq!(first.items.len(), 4);
        assert!(first.items.iter().all(|row| row.key.is_empty()));
        assert!(first.deadlines[""] <= clock.get());
        clock.set(start + FRAME);
        let second = tick(&mut scan, &clock, &raw, slow).unwrap();
        assert!(clock.get() <= start + FRAME * 2);
        assert_eq!(second.items[3].key, "$4/%4");
        assert_eq!(second.deadlines["$4/%4"], start + FRAME + REFRESH);
    }

    #[test]
    fn output_refresh_can_cross_another_observations_deadline() {
        let start = Instant::now();
        let clock = Cell::new(start);
        let mut scan = Scan::default();
        let raw = pulse(2, "1", "a");
        tick(&mut scan, &clock, &raw, |m, _| Ok(panes(m))).unwrap();
        clock.set(start + Duration::from_millis(1900));
        let changed = pulse(2, "2", "a");
        let frame = tick(&mut scan, &clock, &changed, |mux, limit| {
            assert_eq!(mux.anchor.as_deref(), Some("$1:"));
            clock.set(limit);
            Ok(panes(mux))
        })
        .unwrap();
        assert!(frame.deadlines["$2/%2"] < clock.get());
        assert!(frame.deadlines["$1/%1"] > clock.get());
        assert_eq!(frame.items[1].key, "$2/%2");
    }

    #[test]
    fn empty_missing_malformed_and_failed_reads_keep_rows_until_recovery() {
        let start = Instant::now();
        let clock = Cell::new(start);
        let mut scan = Scan::default();
        let raw = pulse(1, "1", "a");
        let empty = tick(&mut scan, &clock, &raw, |_, _| Ok(Vec::new())).unwrap();
        assert_eq!(empty.items.len(), 1);
        assert!(empty.items[0].key.is_empty());
        assert!(empty.deadlines[""] <= clock.get());
        clock.set(start + FRAME);
        tick(&mut scan, &clock, &raw, |m, _| Ok(panes(m))).unwrap();
        let changed = pulse(1, "1", "new title");
        clock.set(start + FRAME * 2);
        let failed = tick(&mut scan, &clock, &changed, |_, limit| {
            clock.set(limit);
            Err(io::ErrorKind::TimedOut.into())
        })
        .unwrap();
        assert_eq!(failed.items[0].key, "$1/%1");
        assert!(failed.items[0].active);
        assert!(failed.deadlines["$1/%1"] <= clock.get());
        let bad = "S$1\x1fteam1\nP$1\x1fmalformed\nEND";
        let missing = "S$1\x1fteam1\nEND";
        for broken in [bad, missing] {
            let frame = tick(&mut scan, &clock, broken, |_, _| panic!("bad probe")).unwrap();
            assert_eq!(frame.items[0].key, "$1/%1");
            assert!(frame.deadlines["$1/%1"] <= clock.get());
        }
        assert!(tick(&mut scan, &clock, "S$1\x1fteam1", |_, _| unreachable!()).is_err());
        let cached = tick(&mut scan, &clock, &changed, |_, _| Ok(Vec::new())).unwrap();
        assert_eq!(cached.items[0].key, "$1/%1");
        assert!(cached.deadlines["$1/%1"] <= clock.get());
        let recovered = tick(&mut scan, &clock, &changed, |m, _| Ok(panes(m))).unwrap();
        assert_eq!(recovered.items[0].key, "$1/%1");
        assert_eq!(recovered.deadlines["$1/%1"], clock.get() + REFRESH);
    }
}
