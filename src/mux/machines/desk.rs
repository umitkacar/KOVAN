//! Multi-machine presentation has a private view server. The right pane
//! only ever runs a welcome screen or a KOVAN/SSH attachment client.
use super::{load, Machine, Pin, Row};
use crate::{mux::Mux, rail::Item};
use std::{
    env, fs,
    io::{self, IsTerminal},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

pub(super) fn open(path: &str, mesh: bool) -> io::Result<()> {
    if env::var_os("TMUX").is_some() || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("start the machine desk outside tmux"));
    }
    let (width, _) = crossterm::terminal::size()?;
    if width < 60 {
        return Err(io::Error::other("machine desk needs 60 columns"));
    }
    let routes = load(path)?;
    if !routes.iter().any(|route| route.input) {
        let hosts: Vec<_> = routes.into_iter().map(Host::observe).collect();
        let roster = mesh.then(super::roster::Monitor::new);
        return crate::rail::monitor(move || {
            let mut items = vec![];
            for host in &hosts {
                host.append(&mut items, "");
            }
            if let Some(m) = &roster {
                m.append(&mut items);
            }
            Ok(items)
        });
    }
    let path = fs::canonicalize(path)?;
    let exe = env::current_exe()?;
    let text = |p: &std::path::Path| {
        p.to_str()
            .filter(|s| !s.contains(';') && !s.chars().any(char::is_control))
            .map(String::from)
            .ok_or_else(|| io::Error::other("unsupported path"))
    };
    let (file, bin) = (text(&path)?, text(&exe)?);
    let socket = format!(
        "kovan-machines-{}-{}",
        std::process::id(),
        super::lifecycle::now()
    );
    let size = (width / 3).clamp(24, 40).to_string();
    let status = Command::new(crate::core_path())
        .env_remove("TMUX_PANE")
        .args([
            "-L",
            &socket,
            "-f",
            "/dev/null",
            "new-session",
            "-s",
            "machines",
            "-n",
            "KOVAN",
            &bin,
            "machine-welcome",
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
            "mouse",
            "on",
            ";",
            "set-option",
            "-p",
            "remain-on-exit",
            "on",
            ";",
            "split-window",
            "-bh",
            "-l",
            &size,
            &bin,
            "internal-machines",
            &file,
            if mesh { "mesh" } else { "local" },
            ";",
            "bind-key",
            "-n",
            "F9",
            "select-pane",
            "-t",
            ":.{left}",
            ";",
            "bind-key",
            "-n",
            "F10",
            "select-pane",
            "-t",
            ":.{right}",
            ";",
            "set-hook",
            "-w",
            "pane-died",
            "select-pane -t :.{left}",
        ])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("machine desk exited unexpectedly"))
    }
}

type Latest = Arc<Mutex<Option<Vec<Row>>>>;
struct Host {
    route: Machine,
    latest: Latest,
}
impl Host {
    fn observe(route: Machine) -> Self {
        let latest = Latest::default();
        let data = Arc::downgrade(&latest);
        let source = route.clone();
        thread::spawn(move || {
            while data.strong_count() > 0 {
                let result = source.snapshot().ok();
                if let Some(shared) = data.upgrade() {
                    *shared.lock().unwrap() = result;
                } else {
                    break;
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
        Self { route, latest }
    }
    fn append(&self, out: &mut Vec<Item>, current: &str) {
        let machine = &self.route.name;
        let snapshot = self.latest.lock().unwrap();
        let rows = snapshot.as_deref().unwrap_or_default();
        if rows.is_empty() {
            let (label, state) = if snapshot.is_none() {
                ("No connection", "offline")
            } else {
                ("No panes", "empty")
            };
            out.push(Item {
                jobs: None,
                group: machine.clone(),
                label: label.into(),
                state: state.into(),
                key: format!("{machine}/-"),
                active: false,
            });
        }
        let context = current.split_once('/').and_then(|(name, raw)| {
            if name == machine {
                Pin::parse(raw).ok()
            } else {
                None
            }
        });
        for row in rows {
            let key = format!("{machine}/{}", row.pin.encode());
            out.push(Item {
                jobs: row.jobs,
                group: format!("{machine} · {}", row.team.as_ref().unwrap_or(&row.session)),
                label: row.name.clone(),
                state: row.state.clone(),
                active: row.active
                    && context.as_ref().is_some_and(|pin| {
                        pin.server == row.pin.server
                            && pin.started == row.pin.started
                            && pin.session == row.pin.session
                    }),
                key,
            });
        }
    }
}

pub(super) fn rail(view: &Mux, file: &str, mesh: bool) -> io::Result<()> {
    let anchor = view
        .anchor
        .as_deref()
        .ok_or_else(|| io::Error::other("expected private machine desk"))?;
    let me = view.query(&[
        "display-message",
        "-p",
        "-t",
        anchor,
        "#{socket_path} #{pane_pid} #{session_name}",
    ])?;
    if !me.contains("/kovan-machines-")
        || !me.ends_with(&format!(" {} machines", std::process::id()))
    {
        return Err(io::Error::other("run desk --machines"));
    }
    let get_right = || -> io::Result<(String, String, bool)> {
        let data = view.query(&["list-panes", "-F", "#{pane_id} #{pane_pid} #{pane_dead}"])?;
        let rows = data
            .lines()
            .filter(|line| line.split_whitespace().next() != Some(anchor))
            .collect::<Vec<_>>();
        if let [row] = rows.as_slice() {
            let fields = row.split_whitespace().collect::<Vec<_>>();
            if let [right, pid, dead] = fields.as_slice() {
                if super::super::valid_id(right, '%') && pid.parse::<u32>().is_ok() {
                    return Ok((right.to_string(), pid.to_string(), *dead == "1"));
                }
            }
        }
        Err(io::Error::other("unexpected desk layout"))
    };
    let (right, mut own_pid, _) = get_right()?;
    let result = (|| {
        let hosts = Arc::new(
            load(file)?
                .into_iter()
                .map(Host::observe)
                .collect::<Vec<_>>(),
        );
        let worker = hosts.clone();
        let roster = mesh.then(super::roster::Monitor::new);
        let selected = Arc::new(Mutex::new(String::new()));
        let active = selected.clone();
        let display = view.clone();
        let pane = right.clone();
        crate::rail::run(
            move || {
                let mut items = vec![];
                let mut current = active.lock().unwrap();
                if display.query(&["display-message", "-p", "-t", &pane, "#{pane_dead}"])? != "0" {
                    current.clear();
                }
                for host in worker.iter() {
                    host.append(&mut items, &current);
                }
                if let Some(m) = &roster {
                    m.append(&mut items);
                }
                Ok(items)
            },
            |key| {
                if key.starts_with("@roster/") {
                    return Err(io::Error::other("read-only roster"));
                }
                let (name, encoded) = key
                    .split_once('/')
                    .ok_or_else(|| io::Error::other("invalid selection"))?;
                let host = hosts
                    .iter()
                    .find(|h| h.route.name == name)
                    .ok_or_else(|| io::Error::other("unknown machine"))?;
                if encoded == "-" {
                    return Err(io::Error::other("no live panes"));
                }
                let pin = Pin::parse(encoded)?;
                if !host
                    .latest
                    .lock()
                    .unwrap()
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .any(|row| row.pin == pin && row.available)
                {
                    return Err(io::Error::other("pane unavailable"));
                }

                let (actual, pid, dead) = get_right()?;
                if actual != right || (!dead && pid != own_pid) {
                    return Err(io::Error::other("view changed"));
                }
                // A second source client may have changed the active pane.
                // Rebind even on a repeated selection. Network checks run in
                // the display client so the rail never waits for SSH.
                {
                    let cmd = host.route.command("machine-join", Some(&pin), true)?;
                    let mut args = vec![
                        "respawn-pane",
                        "-k",
                        "-t",
                        &right,
                        "/usr/bin/env",
                        "-u",
                        "TMUX",
                        "-u",
                        "TMUX_PANE",
                    ];
                    for a in std::iter::once(cmd.get_program()).chain(cmd.get_args()) {
                        args.push(
                            a.to_str()
                                .ok_or_else(|| io::Error::other("invalid machine command"))?,
                        );
                    }
                    view.query(&args)?;
                    own_pid = get_right()?.1;
                    *selected.lock().unwrap() = key.to_owned();
                }
                view.query(&["select-pane", "-t", &right])?;
                Ok(())
            },
        )
    })();
    let _ = view.query(&["detach-client", "-s", "machines"]);
    result
}
