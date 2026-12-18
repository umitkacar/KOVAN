//! A private tmux layout keeps the rail stationary. The real source client
//! owns its own PTY. No agent is reparented and no keys are replayed.
use super::{pretty, valid_id, Groups, Mux};
use crate::rail::{self, Item};
use std::{
    collections::HashMap,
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
        move |end, force| scan.snapshot(&source, &groups, &sid, &pane, end, force),
        |_| Ok(()),
        true,
        Some(FRAME),
    )
}

#[derive(Default)]
struct Observation {
    signal: String,
    observed: Option<Instant>,
    attempted: Option<Instant>,
    panes: Vec<super::Pane>,
    stale: bool,
}

// A desk is bound to one socket; session IDs are unique within it.
#[derive(Default)]
struct Scan {
    sessions: HashMap<String, Observation>,
}

struct ScanOptions {
    end: Instant,
    force: bool,
}

impl Scan {
    fn snapshot(
        &mut self,
        source: &Mux,
        groups: &Groups,
        sid: &str,
        pane: &str,
        end: Instant,
        force: bool,
    ) -> io::Result<Vec<Item>> {
        // One cheap, read-only change probe also discovers sessions.
        let pulse = source.query_with_timeout(
            &[
                "-N",
                "list-panes",
                "-a",
                "-F",
                concat!(
                    "#{session_id}\x1f#{s/[\x01-\x1f\x7f]/ /:session_name}\x1f",
                    "#{pane_id} #{pane_output_generation} #{s/[\x01-\x1f\x7f]/ /:pane_title}"
                ),
            ],
            end.saturating_duration_since(Instant::now()),
        )?;
        let options = ScanOptions { end, force };
        Ok(self.update(source, groups, &pulse, (sid, pane), options, |mux, limit| {
            mux.list_before(Some(limit))
        }))
    }

    fn update(
        &mut self,
        source: &Mux,
        groups: &Groups,
        pulse: &str,
        (sid, pane): (&str, &str),
        ScanOptions { end, force }: ScanOptions,
        mut list: impl FnMut(&Mux, Instant) -> io::Result<Vec<super::Pane>>,
    ) -> Vec<Item> {
        let mut spaces = Vec::new();
        let mut signals = HashMap::<&str, String>::new();
        for line in pulse.lines() {
            let Some((id, rest)) = line.split_once('\x1f') else {
                continue;
            };
            let Some((name, _)) = rest.split_once('\x1f').filter(|_| valid_id(id, '$')) else {
                continue;
            };
            let signal = signals.entry(id).or_insert_with(|| {
                let mut mux = source.clone();
                mux.anchor = Some(format!("{id}:"));
                spaces.push(super::Space {
                    session: name.into(),
                    name: name.into(),
                    sid: id.into(),
                    socket: source.socket[1].clone(),
                    mux,
                    panes: Vec::new(),
                    unavailable: false,
                });
                String::new()
            });
            signal.push_str(rest);
            signal.push('\n');
        }
        self.sessions.retain(|id, _| signals.contains_key(id.as_str()));
        let mut pending = Vec::new();
        for s in &spaces {
            let obs = self.sessions.entry(s.sid.clone()).or_default();
            if force
                || obs.stale
                || obs.signal != signals[s.sid.as_str()]
                || obs.observed.is_none_or(|at| at.elapsed() >= REFRESH)
            {
                obs.stale = true;
                pending.push((obs.attempted, s));
            }
        }
        // Rotate past slow sessions without changing display order.
        pending.sort_by_key(|(attempted, _)| *attempted);
        for (_, s) in pending {
            let start = Instant::now();
            if start >= end {
                break;
            }
            let obs = self.sessions.get_mut(&s.sid).unwrap();
            obs.attempted = Some(start);
            let limit = end.min(start + SESSION);
            if let Ok(panes) = list(&s.mux, limit) {
                if Instant::now() <= limit {
                    obs.panes = panes;
                    obs.signal = signals.remove(s.sid.as_str()).unwrap();
                    obs.observed = Some(start);
                    obs.stale = false;
                }
            }
        }
        // Lend cached panes to the existing grouping code, then take them back.
        for s in &mut spaces {
            let obs = self.sessions.get_mut(&s.sid).unwrap();
            s.panes = std::mem::take(&mut obs.panes);
            s.unavailable = obs.observed.is_none();
        }
        let mut ordered = groups.arrange(spaces);
        for s in &mut ordered {
            s.unavailable = self.sessions[&s.sid].stale;
        }
        let rows = items(&ordered, sid, pane);
        for mut s in ordered {
            let obs = self.sessions.get_mut(&s.sid).unwrap();
            obs.panes.append(&mut s.panes);
        }
        rows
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
            if s.unavailable {
                item.mark_stale();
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
    let mut previous_width = 0;
    let result = rail::run_inner(
        move |end, force| {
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
            let (sid, active) = worker.check_with(left)?;
            scan.snapshot(&worker.inside, &config, &sid, &active, end, force)
        },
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
#[test]
fn scan_budget_and_changes_are_per_session() {
    let source = Mux {
        socket: vec!["-L".into(), "test".into()],
        anchor: None,
    };
    let groups = Groups::default();
    let mut scan = Scan::default();
    let pulse = "$1\x1fslow\x1f%1 1 a\n$2\x1ffast\x1f%2 1 b";
    let mut fail_first = true;
    let mut tick = |raw: &str, end: Instant| {
        let mut calls = Vec::new();
        let options = ScanOptions { end, force: false };
        scan.update(&source, &groups, raw, ("", ""), options, |mux, limit| {
            assert!(limit <= end);
            calls.push(mux.anchor.clone().unwrap());
            if mux.anchor.as_deref() == Some("$1:") && std::mem::take(&mut fail_first) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Ok(Vec::new())
        });
        calls
    };
    assert!(tick(pulse, Instant::now()).is_empty());
    let live = || Instant::now() + FRAME;
    assert_eq!(tick(pulse, live()), ["$1:", "$2:"]);
    assert_eq!(tick(pulse, live()), ["$1:"]);
    assert!(tick(pulse, live()).is_empty());
    let title = pulse.replace("1 b", "1 c");
    assert_eq!(tick(&title, live()), ["$2:"]);
    let output = title.replace("1 a", "2 a");
    assert_eq!(tick(&output, live()), ["$1:"]);
}
