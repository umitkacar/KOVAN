//! Multi-machine presentation has a private view server. The right pane
//! only ever runs a welcome screen or a KOVAN/SSH attachment client.
use super::{load, Machine, Pin, Row};
use crate::i18n::{Lang, Msg};
use crate::{mux::Mux, rail::Item};
use std::{
    env, fs,
    io::{self, IsTerminal},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn links(routes: &[Machine]) -> Vec<crate::rail::MachineLink> {
    let lang = Lang::from_env();
    routes
        .iter()
        .map(|m| crate::rail::MachineLink {
            name: m.name.clone(),
            section: m.colony.map(|c| match c {
                super::Colony::Ours => Msg::OurColonies.text(lang),
                super::Colony::Outside => Msg::OutsideColonies.text(lang),
            }),
            external: m.ssh.is_some(),
            input: m.input,
        })
        .collect()
}

fn rail_width(cols: u16) -> u16 {
    (cols / 3).clamp(25, 44).min(cols.saturating_sub(3).max(1))
}

fn adaptive_width(cols: u16, remote: Option<u16>) -> u16 {
    let usual = rail_width(cols);
    let Some(needed) = remote else {
        return usual;
    };
    // Never resize the shared source. Leave one column for the separator.
    usual.min(cols.saturating_sub(needed).saturating_sub(1).max(25))
}

fn remote_size(hosts: &[Host], key: &str) -> Option<(u16, u16)> {
    let (name, raw) = key.split_once('/')?;
    let pin = Pin::parse(raw).ok()?;
    let host = hosts
        .iter()
        .find(|h| h.route.name == name && h.route.ssh.is_some())?;
    let snapshot = host.latest.lock().unwrap();
    // Copy mode refuses a new join, but an already attached client still
    // displays the same grid. Keep the exact pin and all join checks.
    snapshot
        .rows()
        .iter()
        .find(|r| r.pin == pin)?
        .viewport
        .filter(|&(w, h)| w > 0 && h > 0)
}

// Retain only a column count while the very same attachment survives a
// missing probe. Neither a stale pane nor its input permission is cached.
#[derive(Default)]
struct AttachedWidth {
    key: String,
    width: Option<u16>,
}

impl AttachedWidth {
    fn update(&mut self, key: &str, observed: Option<(u16, u16)>) -> Option<u16> {
        if self.key != key || key.is_empty() {
            self.key = key.into();
            self.width = None;
        }
        if let Some((width, _)) = observed {
            self.width = Some(width);
        }
        self.width
    }
}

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
        let shortcuts = links(&routes);
        let hosts: Vec<_> = routes.into_iter().map(Host::observe).collect();
        let roster = mesh.then(super::roster::Monitor::new);
        return crate::rail::run_inner(
            move || {
                let mut items = vec![];
                for host in &hosts {
                    host.append(&mut items, "");
                }
                if let Some(m) = &roster {
                    m.append(&mut items);
                }
                Ok(items)
            },
            |_| Ok(()),
            true,
            shortcuts,
            None,
        );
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
    let size = rail_width(width).to_string();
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
            ":.0",
            ";",
            "bind-key",
            "-n",
            "F10",
            "select-pane",
            "-t",
            ":.1",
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

/// One host's last probe. Before the first probe returns the host is still
/// connecting, which is not the same as a failed connection (#66). A failed
/// probe keeps its reason class and the time of the last good probe (#148).
#[derive(Default)]
enum Probe {
    #[default]
    Connecting,
    Failed(io::Error, Option<SystemTime>),
    Ready(Vec<Row>),
}
impl Probe {
    /// Fold one snapshot into a probe. `seen` remembers the last success.
    fn record(result: io::Result<Vec<Row>>, seen: &mut Option<SystemTime>) -> Self {
        match result {
            Ok(rows) => {
                *seen = Some(SystemTime::now());
                Probe::Ready(rows)
            }
            Err(e) => Probe::Failed(e, *seen),
        }
    }
    fn rows(&self) -> &[Row] {
        match self {
            Probe::Ready(rows) => rows,
            _ => &[],
        }
    }
    /// The machine heading. An offline host names why it is offline.
    fn heading(&self, machine: &str) -> String {
        match self {
            Probe::Failed(error, _) => {
                format!(
                    "{machine} · {}",
                    reason_in(error.kind(), crate::i18n::Lang::from_env())
                )
            }
            _ => machine.to_owned(),
        }
    }
    /// The placeholder row for a host without panes to list.
    fn placeholder(&self) -> Option<(String, &'static str)> {
        self.placeholder_in(crate::i18n::Lang::from_env())
    }
    /// The placeholder in a given language (#175): the words come from the catalog.
    fn placeholder_in(&self, lang: crate::i18n::Lang) -> Option<(String, &'static str)> {
        match self {
            Probe::Connecting => Some((Msg::Connecting.text(lang).into(), "unknown")),
            Probe::Failed(_, None) => Some((Msg::NoConnection.text(lang).into(), "offline")),
            Probe::Failed(_, Some(seen)) => Some((
                format!(
                    "{} · {} {}",
                    Msg::NoConnection.text(lang),
                    Msg::LastSeen.text(lang),
                    clock(*seen)
                ),
                "offline",
            )),
            Probe::Ready(rows) if rows.is_empty() => {
                Some((Msg::NoPanes.text(lang).into(), "empty"))
            }
            Probe::Ready(_) => None,
        }
    }
}
/// Reason class of a failed probe. `exchange` and `snapshot` in the parent
/// module carry it as the error kind.
/// The English reason, as the tests read it.
#[cfg(test)]
fn reason(kind: io::ErrorKind) -> &'static str {
    reason_in(kind, crate::i18n::Lang::En)
}
/// Why a host is offline, in a given language (#175).
fn reason_in(kind: io::ErrorKind, lang: crate::i18n::Lang) -> &'static str {
    match kind {
        io::ErrorKind::ConnectionRefused => Msg::SshRefused,
        io::ErrorKind::TimedOut => Msg::Timeout,
        io::ErrorKind::Unsupported => Msg::VersionMismatch,
        io::ErrorKind::NotFound => Msg::ProgramMissing,
        _ => Msg::EndpointError,
    }
    .text(lang)
}
/// A command that ran out of time was still done, or will be as soon as the server goes on: no failure, and no answer.
fn in_time<T>(answer: io::Result<T>) -> io::Result<Option<T>> {
    match answer {
        Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(None),
        answer => answer.map(Some),
    }
}
/// UTC wall clock as hh:mmZ. std has no time zone data, so the zone is named
/// rather than guessed and every terminal shows the same text.
fn clock(at: SystemTime) -> String {
    let secs = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!("{:02}:{:02}Z", secs / 3600 % 24, secs / 60 % 60)
}
type Latest = Arc<Mutex<Probe>>;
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
            let mut seen = None;
            while data.strong_count() > 0 {
                let result = Probe::record(source.snapshot(), &mut seen);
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
        let heading = match (&*snapshot, self.route.current_route()) {
            (Probe::Ready(_), Some(alias)) => {
                let via = Msg::ViaRoute.text(Lang::from_env());
                format!("{machine} · {}", crate::i18n::fill(via, &[alias]))
            }
            (Probe::Failed(error, _), Some(_)) => format!("{machine} · {error}"),
            _ => snapshot.heading(machine),
        };
        let rows = snapshot.rows();
        if let Some((label, state)) = snapshot.placeholder() {
            out.push(Item {
                jobs: None,
                group: heading.clone(),
                label,
                state: state.into(),
                permission: false,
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
                group: format!("{heading} · {}", row.team.as_ref().unwrap_or(&row.session)),
                label: row.name.clone(),
                state: crate::mux::home::activity::label(&row.state, row.work_mode).to_owned(),
                permission: row.permission,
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
        let data = view.query(&["list-panes", "-F", "#{pane_id} #{pane_dead} #{pane_pid}"])?;
        let rows = data
            .lines()
            .filter(|line| line.split_whitespace().next() != Some(anchor))
            .collect::<Vec<_>>();
        if let [row] = rows.as_slice() {
            let fields = row.split_whitespace().collect::<Vec<_>>();
            // A terminal that has ended has no process any more, and tmux leaves its number out.
            let (right, pid, dead) = match fields.as_slice() {
                [right, "0", pid] if pid.parse::<u32>().is_ok() => (right, *pid, false),
                [right, "1", ..] => (right, "", true),
                _ => return Err(io::Error::other("unexpected desk layout")),
            };
            if super::super::valid_id(right, '%') {
                return Ok((right.to_string(), pid.to_string(), dead));
            }
        }
        Err(io::Error::other("unexpected desk layout"))
    };
    let (right, mut own_pid, _) = get_right()?;
    let result = (|| {
        let routes = load(file)?;
        let shortcuts = links(&routes);
        let hosts = Arc::new(routes.into_iter().map(Host::observe).collect::<Vec<_>>());
        let worker = hosts.clone();
        let roster = mesh.then(super::roster::Monitor::new);
        let selected = Arc::new(Mutex::new(String::new()));
        let active = selected.clone();
        let display = view.clone();
        let pane = right.clone();
        let left = anchor.to_owned();
        let mut previous_width = None;
        let mut attached = AttachedWidth::default();
        let fit = || {
            let key = selected.lock().unwrap().clone();
            if key.is_empty() {
                return Err(io::Error::other("Open a remote pane first"));
            }
            let Some((width, height)) = remote_size(&hosts, &key) else {
                return Err(io::Error::other("No remote dimensions"));
            };
            let dimensions = || -> io::Result<(u16, u16)> {
                let raw = view.query(&[
                    "display-message",
                    "-p",
                    "-t",
                    &right,
                    "#{window_width} #{window_height}",
                ])?;
                let (w, h) = raw
                    .split_once(' ')
                    .ok_or_else(|| io::Error::other("Invalid desk size"))?;
                Ok((
                    w.parse().map_err(io::Error::other)?,
                    h.parse().map_err(io::Error::other)?,
                ))
            };
            let cols = crate::zoom::fit(width.saturating_add(26), height, dimensions)?;
            view.query(&[
                "resize-pane",
                "-t",
                anchor,
                "-x",
                &adaptive_width(cols, Some(width)).to_string(),
            ])?;
            let actual = view.query(&[
                "display-message",
                "-p",
                "-t",
                &right,
                "#{pane_width}×#{pane_height}",
            ])?;
            Ok(format!("{width}×{height} in {actual}"))
        };
        crate::rail::run_inner(
            move || {
                let mut items = vec![];
                // A refresh started before a reconnect must never clear the
                // selection committed by that reconnect.
                let mut selection = active.lock().unwrap();
                let geometry = display.query(&[
                    "display-message",
                    "-p",
                    "-t",
                    &pane,
                    "#{pane_dead} #{window_width}",
                ])?;
                let (dead, cols) = geometry
                    .split_once(' ')
                    .ok_or_else(|| io::Error::other("invalid desk geometry"))?;
                let cols = cols.parse::<u16>().map_err(io::Error::other)?;
                if dead != "0" {
                    selection.clear();
                }
                let current = selection.clone();
                drop(selection);
                // Fit the private view on font or window changes. Respect a manual
                // divider drag until the total number of columns changes again.
                let width = attached.update(&current, remote_size(&worker, &current));
                let sizing = (cols, width);
                if previous_width != Some(sizing) && cols >= 6 {
                    display.query(&[
                        "resize-pane",
                        "-t",
                        &left,
                        "-x",
                        &adaptive_width(cols, width).to_string(),
                    ])?;
                    previous_width = Some(sizing);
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
                    .rows()
                    .iter()
                    .any(|row| row.pin == pin && row.available)
                {
                    return Err(io::Error::other("pane unavailable"));
                }

                let (actual, pid, dead) = get_right()?;
                if actual != right || !(dead || own_pid.is_empty() || pid == own_pid) {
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
                    // The server of the desk has a PATH of its own, and what ssh starts would look there.
                    let path = cmd.get_envs().find(|(name, _)| *name == "PATH");
                    let path =
                        path.and_then(|(_, value)| Some(format!("PATH={}", value?.to_str()?)));
                    args.extend(path.as_deref());
                    for a in std::iter::once(cmd.get_program()).chain(cmd.get_args()) {
                        args.push(
                            a.to_str()
                                .ok_or_else(|| io::Error::other("invalid machine command"))?,
                        );
                    }
                    // The process that we put there is ours, also when the answers come too late to
                    // say which one it is. Else the next one would be refused as "view changed".
                    own_pid.clear();
                    if in_time(view.query(&args))?.is_none() && get_right()?.1 == pid {
                        // Not even begun: the old terminal still stands there.
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    own_pid = in_time(get_right())?.map(|now| now.1).unwrap_or_default();
                    *selected.lock().unwrap() = key.to_owned();
                }
                in_time(view.query(&["select-pane", "-t", &right]))?;
                Ok(())
            },
            false,
            shortcuts,
            Some(&fit),
        )
    })();
    let _ = view.query(&["detach-client", "-s", "machines"]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_probe_keeps_only_current_attachment_width() {
        let mut live = AttachedWidth::default();
        assert_eq!(live.update("mac/one", Some((121, 34))), Some(121));
        assert_eq!(live.update("mac/one", None), Some(121));
        assert_eq!(live.update("mac/two", None), None);
        assert_eq!(live.update("mac/two", Some((88, 34))), Some(88));
        assert_eq!(live.update("", None), None);
        assert_eq!(live.update("mac/two", None), None);
    }

    #[test]
    fn remote_content_can_reclaim_columns_without_hiding_zoom() {
        assert_eq!(adaptive_width(154, None), 44);
        assert_eq!(adaptive_width(154, Some(114)), 39);
        assert_eq!(adaptive_width(132, Some(114)), 25);
        assert_eq!(adaptive_width(190, Some(114)), 44);
        assert_eq!(adaptive_width(18, Some(114)), 15);
    }

    #[test]
    fn copy_mode_preserves_geometry_only_for_the_existing_pin() {
        let row: Row = serde_json::from_value(serde_json::json!({
            "session":"studio","name":"work","state":"unknown","task":"",
            "pin":{"server":7,"started":1,"session":0,"window":2,"pane":3,"pid":8},
            "viewport":[114,34],"available":false
        }))
        .unwrap();
        let mut endpoint = host(Probe::Ready(vec![row]));
        endpoint.route.ssh = Some("studio".into());
        let hosts = [endpoint];
        assert_eq!(remote_size(&hosts, "east/7.1.0.2.3.8"), Some((114, 34)));
        assert_eq!(remote_size(&hosts, "east/7.1.0.2.3.9"), None);
        assert!(!hosts[0].latest.lock().unwrap().rows()[0].available);
    }

    #[test]
    fn ssh_does_not_decide_affiliation_or_keyboard_access() {
        let own: Machine = toml::from_str("name='desk'\nssh='studio'\ncolony='ours'").unwrap();
        let outside: Machine = toml::from_str("name='partner'\ncolony='outside'").unwrap();
        let links = links(&[own, outside]);
        assert!(links[0].external && !links[0].input);
        let lang = Lang::from_env();
        assert_eq!(links[0].section, Some(Msg::OurColonies.text(lang)));
        assert!(!links[1].external && !links[1].input);
        assert_eq!(links[1].section, Some(Msg::OutsideColonies.text(lang)));
    }

    fn host(probe: Probe) -> Host {
        let route: Machine = toml::from_str("name = \"east\"").unwrap();
        Host {
            route,
            latest: Arc::new(Mutex::new(probe)),
        }
    }

    #[test]
    fn ssh_route_is_visible_without_changing_the_selection_key() {
        let mut endpoint = host(Probe::Ready(Vec::new()));
        endpoint.route = toml::from_str("name='east'\nssh=['wired','wifi']").unwrap();
        endpoint
            .route
            .ssh
            .as_ref()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .connected(1, std::time::Instant::now());
        let mut out = Vec::new();
        endpoint.append(&mut out, "");
        let via = |lang| crate::i18n::fill(Msg::ViaRoute.text(lang), &["wifi"]);
        assert_eq!(out[0].group, format!("east · {}", via(Lang::from_env())));
        assert_eq!(
            [via(Lang::En), via(Lang::Tr)],
            ["via wifi", "wifi üzerinden"]
        );
        assert_eq!(out[0].key, "east/-");
    }

    #[test]
    fn a_host_still_probing_is_not_reported_offline() {
        // #66: before the first probe returns, the rail said "No connection".
        let mut out = Vec::new();
        host(Probe::default()).append(&mut out, "");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].label, Msg::Connecting.text(Lang::from_env()));
        assert_ne!(out[0].state, "offline");

        let mut out = Vec::new();
        host(Probe::Failed(io::ErrorKind::Other.into(), None)).append(&mut out, "");
        assert_eq!(
            (out[0].label.as_str(), out[0].state.as_str()),
            (Msg::NoConnection.text(Lang::from_env()), "offline")
        );

        let mut out = Vec::new();
        host(Probe::Ready(Vec::new())).append(&mut out, "");
        assert_eq!(
            (out[0].label.as_str(), out[0].state.as_str()),
            (Msg::NoPanes.text(Lang::from_env()), "empty")
        );
    }

    #[test]
    fn an_offline_host_names_the_reason_and_the_last_good_probe() {
        // #148: every failure was the same bare "No connection" row.
        let mut seen = None;
        let never = Probe::record(Err(io::ErrorKind::TimedOut.into()), &mut seen);
        let mut out = Vec::new();
        host(never).append(&mut out, "");
        let lang = Lang::from_env();
        assert_eq!(out[0].group, format!("east · {}", Msg::Timeout.text(lang)));
        assert_eq!(
            (
                out[0].label.as_str(),
                out[0].state.as_str(),
                out[0].key.as_str()
            ),
            (Msg::NoConnection.text(lang), "offline", "east/-")
        );

        assert!(matches!(
            Probe::record(Ok(Vec::new()), &mut seen),
            Probe::Ready(_)
        ));
        assert!(seen.is_some());
        seen = Some(UNIX_EPOCH + Duration::from_secs(86_400 + 3 * 3600 + 41 * 60 + 59));
        let lost = Probe::record(Err(io::ErrorKind::ConnectionRefused.into()), &mut seen);
        let mut out = Vec::new();
        host(lost).append(&mut out, "");
        assert_eq!(
            out[0].group,
            format!("east · {}", Msg::SshRefused.text(lang))
        );
        let gone = Msg::NoConnection.text(lang);
        let seen = Msg::LastSeen.text(lang);
        assert_eq!(
            (
                out[0].label.as_str(),
                out[0].state.as_str(),
                out[0].key.as_str()
            ),
            (
                format!("{gone} · {seen} 03:41Z").as_str(),
                "offline",
                "east/-"
            )
        );
        // #175: the same rows in Turkish.
        let tr = crate::i18n::Lang::Tr;
        assert_eq!(
            Probe::Failed(io::ErrorKind::Other.into(), None).placeholder_in(tr),
            Some(("Bağlantı yok".into(), "offline"))
        );
        assert_eq!(
            Probe::Connecting.placeholder_in(tr).unwrap().0,
            "Bağlanıyor…"
        );
        assert_eq!(reason_in(io::ErrorKind::TimedOut, tr), "zaman aşımı");
        assert_eq!(reason(io::ErrorKind::Unsupported), "version mismatch");
        assert_eq!(reason(io::ErrorKind::NotFound), "program missing");
        assert_eq!(reason(io::ErrorKind::Other), "endpoint error");
    }
}
