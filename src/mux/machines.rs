//! Explicit endpoints only. All inventory and handoff traffic is bounded JSON.
//! Interactive terminals always own a separate PTY.
mod desk;
mod flow;
mod roster;
use super::{
    inbox::clean,
    journal, lifecycle,
    paint::{Frame, Screen},
    parse_rows,
    past::Past,
    session_name,
    typed::{Kind, Typed, FIRST, PASTE_END, PRESENT},
    Mux,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::HashSet,
    env, fs,
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

const LIMIT: u64 = 4 * 1024 * 1024;
/// Transfer protocol. A bump must keep older journal records reading: Proposal::check(Gate::Stored)
/// accepts 1..=PROTOCOL, but serde and the field rules still apply to old rows, so a bump that adds a
/// required field or tightens a rule needs a migration of stored records (#62 follow-up).
pub(super) const PROTOCOL: u8 = 1;
/// The document of `machines FILE --config --json`. It does not follow the transfer protocol.
const CONFIG_VERSION: u8 = 1;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    machine: Vec<Machine>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Aliases {
    Single(String),
    Ordered(Vec<String>),
}

#[derive(Clone, Deserialize)]
#[serde(from = "Aliases")]
struct Routes {
    aliases: Vec<String>,
    state: Arc<Mutex<Preference>>,
}

impl Serialize for Routes {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.aliases.serialize(serializer)
    }
}

impl From<Aliases> for Routes {
    fn from(aliases: Aliases) -> Self {
        Self {
            aliases: match aliases {
                Aliases::Single(alias) => vec![alias],
                Aliases::Ordered(list) => list,
            },
            state: Arc::default(),
        }
    }
}

#[cfg(test)]
impl From<&str> for Routes {
    fn from(alias: &str) -> Self {
        Self::from(Aliases::Single(alias.to_owned()))
    }
}

#[derive(Default)]
struct Preference {
    current: usize,
    retry: Option<Instant>,
}

impl Preference {
    fn start(&mut self, now: Instant) -> usize {
        if self.retry.is_some_and(|when| now >= when) {
            self.retry = Some(now + Duration::from_secs(60));
            return 0;
        }
        self.current
    }

    fn connected(&mut self, index: usize, now: Instant) {
        if index == 0 {
            self.retry = None;
        } else if index > self.current {
            self.retry = Some(now + Duration::from_secs(60));
        }
        self.current = index;
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Machine {
    name: String,
    // Display metadata only. SSH and keyboard permissions are independent.
    colony: Option<Colony>,
    #[serde(default)]
    ssh: Option<Routes>,
    #[serde(default)]
    program: Option<String>,
    #[serde(default)]
    socket: Option<String>,
    #[serde(default)]
    server: Option<String>,
    #[serde(default)]
    input: bool,
    #[serde(default)]
    operator: bool,
}

/// One checked entry of the file, with the values that KOVAN itself would use.
#[derive(Serialize)]
struct Configured<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    colony: Option<Colony>,
    /// The routes in their order. Absent for a machine on this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    ssh: Option<&'a [String]>,
    /// The program at the other end of the route.
    #[serde(skip_serializing_if = "Option::is_none")]
    program: Option<&'a str>,
    /// Either a socket or a server name says which tmux server it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    socket: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    server: Option<&'a str>,
    input: bool,
    operator: bool,
}

impl<'a> From<&'a Machine> for Configured<'a> {
    fn from(m: &'a Machine) -> Self {
        Self {
            name: &m.name,
            colony: m.colony,
            ssh: m.ssh.as_ref().map(|routes| routes.aliases.as_slice()),
            program: m.ssh.as_ref().map(|_| m.program()),
            socket: m.socket.as_deref(),
            server: m.socket.is_none().then(|| m.server()),
            input: m.input,
            operator: m.operator,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Colony {
    Ours,
    Outside,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Operator {
    socket: String,
    keyboard: bool,
    sessions: Vec<String>,
    #[serde(default)]
    group: Vec<Team>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Team {
    session: String,
    name: String,
    #[serde(default)]
    windows: Vec<String>,
}

/// Which grant file is not there, for whoever runs KOVAN on this computer. A view that is opened from
/// another one does not come here: its screen stands at the other end, and the path is none of its business.
pub(in crate::mux) fn name_grant(e: io::Error, file: &Path) -> io::Error {
    if e.kind() != io::ErrorKind::NotFound {
        return e;
    }
    io::Error::other(format!(
        "no grant file at {}; each installation has its own",
        clean(&file.to_string_lossy())
    ))
}

impl Operator {
    /// Input authorization (`machine-join --operator`): requires `keyboard = true`.
    fn load() -> io::Result<Self> {
        Self::read()?.checked(true)
    }
    /// Inventory only: a `keyboard = false` grant may still name sessions and teams.
    pub(super) fn load_labels() -> io::Result<Self> {
        let file = Self::file()?;
        Self::read()
            .map_err(|e| name_grant(e, &file))?
            .checked(false)
    }
    /// An endpoint of this computer is this very program, so its grant file is ours. The words go into a
    /// list that may be passed on, so they name the file and not the folder.
    fn missing_here() -> Option<io::Error> {
        let gone = fs::symlink_metadata(Self::file().ok()?).err()?;
        (gone.kind() == io::ErrorKind::NotFound)
            .then(|| io::Error::other("no machine-operator.toml in lib/kovan of this installation"))
    }
    fn file() -> io::Result<PathBuf> {
        let exe = env::current_exe()?;
        let prefix = exe
            .parent()
            .filter(|d| d.ends_with("bin"))
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("Install the operator endpoint first"))?;
        Ok(prefix.join("lib/kovan/machine-operator.toml"))
    }
    fn read() -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let file = Self::file()?;
        let m = fs::symlink_metadata(&file)?;
        if !m.is_file()
            || m.mode() & 0o077 != 0
            || m.uid() != rustix::process::geteuid().as_raw()
            || m.len() > 65536
        {
            return Err(io::Error::other("Expected a private operator file"));
        }
        let grant: Self = toml::from_str(&fs::read_to_string(file)?)
            .map_err(|_| io::Error::other("Invalid machine operator configuration"))?;
        super::validate_socket(&grant.socket)?;
        Ok(grant)
    }
    fn checked(self, keyboard: bool) -> io::Result<Self> {
        if (keyboard && !self.keyboard) || self.sessions.is_empty() {
            return Err(io::Error::other("Machine keyboard disabled"));
        }
        for session in &self.sessions {
            session_name(session)?;
        }
        Ok(self)
    }
    pub(super) fn is_for(&self, socket: &str) -> bool {
        self.socket == socket
    }
    /// Inventory scope only: which rows a grant names. Input stays behind `permits`.
    pub(super) fn lists(&self, socket: &str, session: &str) -> bool {
        self.socket == socket && self.sessions.iter().any(|s| s == session)
    }
    fn permits(&self, socket: &str, session: &str) -> bool {
        self.keyboard && self.socket == socket && self.sessions.iter().any(|s| s == session)
    }
    /// Position of the first `[[group]]` table of the grant that claims this window.
    fn slot(&self, session: &str, window: &str) -> Option<usize> {
        self.group.iter().position(|g| {
            g.session == session && (g.windows.is_empty() || g.windows.iter().any(|s| s == window))
        })
    }
    fn team(&self, session: &str, window: &str) -> Option<String> {
        self.slot(session, window)
            .map(|i| clean(&self.group[i].name))
    }
    /// tmux reports sessions by name; the desk reads in grant order (#145).
    /// Stable: panes keep their tmux order inside a group, ungrouped panes go last.
    fn arrange(&self, rows: &mut [Row]) {
        rows.sort_by_key(|r| self.slot(&r.session, &r.window).unwrap_or(usize::MAX));
    }
}

fn load(file: &str) -> io::Result<Vec<Machine>> {
    let meta = fs::symlink_metadata(file)?;
    if !meta.is_file() || meta.len() > 65536 {
        return Err(io::Error::other(
            "expected a regular machines file under 64 KiB",
        ));
    }
    let config: Config = toml::from_str(&fs::read_to_string(file)?)
        .map_err(|_| io::Error::other("invalid machines TOML"))?;
    validate(&config.machine)?;
    Ok(config.machine)
}
fn validate(hosts: &[Machine]) -> io::Result<()> {
    if !(1..=16).contains(&hosts.len()) {
        return Err(io::Error::other("configure 1–16 machines"));
    }
    let mut names = HashSet::new();
    let mut routes = HashSet::new();
    for m in hosts {
        session_name(&m.name)?;
        session_name(m.server())?;
        if let Some(ssh) = &m.ssh {
            if ssh.aliases.is_empty() {
                return Err(io::Error::other("SSH route list must not be empty"));
            }
            for alias in &ssh.aliases {
                if !crate::extras::host_name(alias) {
                    return Err(io::Error::other("empty or invalid SSH route"));
                }
                if !routes.insert((Some(alias), &m.socket, m.server())) {
                    return Err(io::Error::other("duplicate SSH route for this server"));
                }
            }
        }
        if !names.insert(m.name.to_ascii_lowercase())
            || (m.ssh.is_none() && !routes.insert((None, &m.socket, m.server())))
            || m.program.as_deref().is_some_and(|p| {
                m.ssh.is_none()
                    || !p.starts_with('/')
                    || !p.ends_with("/kovan")
                    || p.split('/').any(|s| s == ".." || s == ".")
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
            })
            || m.socket.as_ref().is_some_and(|p| {
                m.ssh.is_some()
                    || m.server.is_some()
                    || !Path::new(p).is_absolute()
                    || p.contains(';')
                    || p.chars().any(char::is_control)
            })
        {
            return Err(io::Error::other(
                "duplicate or invalid machine name, endpoint or socket",
            ));
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Pin {
    server: u32,
    started: u64,
    session: u32,
    window: u32,
    pane: u32,
    pub(super) pid: u32,
}
impl Pin {
    pub(super) fn encode(&self) -> String {
        format!(
            "{}.{}.{}.{}.{}.{}",
            self.server, self.started, self.session, self.window, self.pane, self.pid
        )
    }
    pub(super) fn parse(raw: &str) -> io::Result<Self> {
        let fields: Vec<_> = raw.split('.').collect();
        let bad = || io::Error::other("invalid pane identity");
        let [a, b, c, d, e, f] = fields.as_slice() else {
            return Err(bad());
        };
        let p = Self {
            server: a.parse().map_err(|_| bad())?,
            started: b.parse().map_err(|_| bad())?,
            session: c.parse().map_err(|_| bad())?,
            window: d.parse().map_err(|_| bad())?,
            pane: e.parse().map_err(|_| bad())?,
            pid: f.parse().map_err(|_| bad())?,
        };
        if p.encode() != raw || p.server == 0 || p.started == 0 {
            return Err(bad());
        }
        Ok(p)
    }
    fn id(&self) -> String {
        format!("%{}", self.pane)
    }
    fn reserve_view(&self, word: &str, job: Option<(u32, u64)>) -> io::Result<()> {
        let identity = format!(
            "{} {} ${} @{} %{} {}",
            self.server, self.started, self.session, self.window, self.pane, self.pid
        );
        super::snapshot::views::reserve(word, &identity, job)
    }
    pub(super) fn dest(&self) -> String {
        format!("${}:@{}.%{}", self.session, self.window, self.pane)
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_mode: Option<super::home::activity::WorkMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    viewport: Option<(u16, u16)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jobs: Option<usize>,
    session: String,
    name: String,
    state: String,
    /// The open question is a permission. Absent from an older far side, which then reads as unknown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    permission: bool,
    task: String,
    pin: Pin,
    #[serde(default)]
    active: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    target: String,
    available: bool,
    #[serde(skip)]
    source: String,
    #[serde(skip)]
    safe_idle: bool,
    #[serde(skip)]
    window: String,
}
#[derive(Serialize, Deserialize)]
struct Inventory {
    version: u8,
    panes: Vec<Row>,
}

fn inventory(mux: &Mux) -> io::Result<Inventory> {
    scan_inventory(mux, None)
}

fn scan_inventory(mux: &Mux, selected: Option<&[&Pin]>) -> io::Result<Inventory> {
    read_rows(mux, selected, None)
}

fn remote_state(kind: super::Kind, state: String) -> String {
    if kind == super::Kind::Terminal && state == "unknown" {
        "shell".to_owned()
    } else {
        state
    }
}

fn read_rows(
    mux: &Mux,
    selected: Option<&[&Pin]>,
    operator: Option<&Operator>,
) -> io::Result<Inventory> {
    let format = format!(
        "#{{pid}} #{{start_time}} #{{window_width}} #{{window_height}} #{{status}} #{{s/[\x01-\x1f\x7f]/ /:session_name}}\t{}",
        super::PANE_FORMAT
    );
    let raw = mux.query(&["-N", "list-panes", "-a", "-F", &format])?;
    let mut panes = vec![];
    let feed = super::home::activity::Feed::load();
    let bad = || io::Error::other("invalid pane inventory");
    let now = lifecycle::now();
    for (prefix, e) in parse_rows(&raw, true)? {
        let mut head = prefix.splitn(6, ' ');
        let mut number = || head.next().ok_or_else(bad);
        let server = number()?.parse().map_err(|_| bad())?;
        let started = number()?.parse().map_err(|_| bad())?;
        let width: u16 = number()?.parse().map_err(|_| bad())?;
        let height: u16 = number()?.parse().map_err(|_| bad())?;
        let status = match number()? {
            "off" => 0,
            "on" => 1,
            n => n.parse::<u16>().unwrap_or(1).min(5),
        };
        let session = clean(number()?);
        if operator.is_some_and(|o| !o.lists(e.socket_path, e.session_name)) {
            continue;
        }
        let pin = Pin {
            server,
            started,
            session: e.session[1..].parse().map_err(|_| bad())?,
            window: e.window[1..].parse().map_err(|_| bad())?,
            pane: e.id[1..].parse().map_err(|_| bad())?,
            pid: e.pid,
        };
        if selected.is_some_and(|pins| !pins.contains(&&pin)) {
            continue;
        }
        let p = mux.classify_entry(&e, now, Duration::from_secs(2), &feed);
        let display_label = if operator.is_some() && e.label.is_empty() {
            super::home::pretty(&p)
        } else {
            p.name.clone()
        };
        let permission = crate::i18n::is_permission(&p.state, &p.detail);
        let state = remote_state(p.kind, p.state);
        // Dispatch requires an independently observed empty composer.
        // A report or title may update the UI, but cannot establish availability.
        let safe_idle = selected.is_some()
            && state == "idle"
            && p.activity.permits_idle()
            && !e.sample
            && !e.in_mode
            && p.task.is_empty()
            && p.agent.as_deref().is_some_and(|kind| {
                mux.query(&["capture-pane", "-p", "-J", "-t", &pin.dest()])
                    .is_ok_and(|screen| flow::empty_composer(kind, &screen))
            });
        panes.push(Row {
            work_mode: p.activity.work_mode,
            viewport: Some((width, height.saturating_add(status))),
            team: operator.and_then(|o| o.team(e.session_name, e.window_name)),
            jobs: operator.and(p.activity.job_count),
            source: p.activity.state_source.to_owned(),
            safe_idle,
            window: e.window_name.to_owned(),
            session,
            name: clean(&display_label),
            state,
            permission,
            task: p.task,
            pin,
            active: e.active,
            target: String::new(),
            available: !e.dead && !e.in_mode && e.pid > 0,
        });
    }
    if let Some(grant) = operator {
        grant.arrange(&mut panes);
    }
    Ok(Inventory {
        version: PROTOCOL,
        panes,
    })
}

/// Only a number that is known to be older counts. A build of another name is tried.
fn before_3_6(version: &str) -> bool {
    let Some((major, rest)) = version.split_once('.') else {
        return false;
    };
    let minor = rest.trim_end_matches(|c: char| !c.is_ascii_digit());
    match (major.parse::<u32>(), minor.parse::<u32>()) {
        (Ok(major), Ok(minor)) => (major, minor) < (3, 6),
        _ => false,
    }
}
fn too_old(version: &str, needed: &str) -> io::Error {
    let version: String = clean(version).chars().take(20).collect();
    io::Error::other(format!(
        "this tmux is {version}. KOVAN shows what runs there, and opens it only on tmux {needed} or newer or on its own server: kovan start"
    ))
}

fn check_target(mux: &Mux, pin: &Pin) -> io::Result<()> {
    let target = pin.dest();
    let identity=mux.query(&["-N","display-message","-p","-t",&target,
        "#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid} #{pane_dead} #{pane_in_mode} #{?@kovan-sidebar,1,0}"])?;
    let expected = format!(
        "{}.{}.${}.@{}.%{}.{} 0 0 0",
        pin.server, pin.started, pin.session, pin.window, pin.pane, pin.pid
    );
    if identity != expected || pin.pid == 0 {
        return Err(io::Error::other("target moved, closed or unavailable"));
    }
    Ok(())
}

/// The SSH configuration that the person has named, from outside of the work.
pub(super) fn ssh_config() -> io::Result<Option<std::ffi::OsString>> {
    let Some(config) = env::var_os("KOVAN_SSH_CONFIG") else {
        return Ok(None);
    };
    let path = Path::new(&config);
    if !path.is_absolute() || !path.is_file() || config.to_string_lossy().contains(';') {
        return Err(io::Error::other("expected an absolute SSH config path"));
    }
    // Such a file can start programs: ProxyCommand, Match exec.
    if crate::tools::of_the_work(path)? {
        return Err(io::Error::other(
            "KOVAN_SSH_CONFIG names a file of this repository or the folder here; keep it elsewhere",
        ));
    }
    Ok(Some(config))
}

impl Machine {
    fn program(&self) -> &str {
        self.program.as_deref().unwrap_or("kovan")
    }
    fn server(&self) -> &str {
        self.server.as_deref().unwrap_or("kovan")
    }
    fn command(&self, verb: &str, pin: Option<&Pin>, tty: bool) -> io::Result<Command> {
        if let Some(routes) = &self.ssh {
            if routes.aliases.len() > 1 && tty && self.input && verb == "machine-join" {
                // Keep connection attempts in the attachment client, off the rail thread.
                let pin = pin.ok_or_else(|| io::Error::other("missing join pin"))?;
                let mut client = Command::new(env::current_exe()?);
                client.env_remove("TMUX").env_remove("TMUX_PANE");
                client.args([
                    "internal-machines",
                    "join-routes",
                    &serde_json::to_string(self)?,
                    &pin.encode(),
                    &routes
                        .state
                        .lock()
                        .unwrap()
                        .start(Instant::now())
                        .to_string(),
                ]);
                return Ok(client);
            }
        }
        self.command_at(verb, pin, tty, 0)
    }

    fn command_at(
        &self,
        verb: &str,
        pin: Option<&Pin>,
        tty: bool,
        index: usize,
    ) -> io::Result<Command> {
        let mut cmd = if let Some(routes) = &self.ssh {
            let host = &routes.aliases[index];
            let mut c = crate::tools::command("ssh")?;
            c.env_remove("TMUX").env_remove("TMUX_PANE");
            if let Some(config) = ssh_config()? {
                c.arg("-F").arg(config);
            }
            // Authenticated connections emit SSH's own login diagnostic. A
            // remote stderr line alone must never masquerade as a dial error.
            if routes.aliases.len() > 1 && !tty {
                c.args(["-o", "LogLevel=VERBOSE"]);
            }
            // Only fixed words, validated server names and numeric pins go
            // through the remote command line. Operator text travels on stdin.
            c.args([
                if tty { "-tt" } else { "-T" },
                "-o",
                "BatchMode=yes",
                "-o",
                if index + 1 == routes.aliases.len() {
                    "ConnectTimeout=4"
                } else {
                    "ConnectTimeout=2"
                },
                "-o",
                "ServerAliveInterval=5",
                "-o",
                "ServerAliveCountMax=2",
                "--",
                host,
            ]);
            if verb == "true" {
                c.arg("true");
                return Ok(c);
            }
            c.arg(self.program());
            c
        } else {
            Command::new(env::current_exe()?)
        };
        cmd.env_remove("TMUX").env_remove("TMUX_PANE");
        if let Some(socket) = &self.socket {
            cmd.args(["-S", socket]);
        } else {
            cmd.args(["-L", self.server()]);
        }
        cmd.arg(verb);
        if let Some(p) = pin {
            cmd.arg(p.encode());
        }
        if verb == "machine-join" {
            if !self.input || !tty || pin.is_none() {
                return Err(io::Error::other(
                    "monitor only: explicit input required for this machine",
                ));
            }
            cmd.arg(if self.operator {
                "--operator"
            } else {
                "--interactive"
            });
        }
        Ok(cmd)
    }
    fn request(
        &self,
        verb: &str,
        pin: Option<&Pin>,
        input: Option<Vec<u8>>,
    ) -> io::Result<Vec<u8>> {
        let command = if let Some(routes) = &self.ssh {
            let start = routes.state.lock().unwrap().start(Instant::now());
            let index = self.input_route(routes, start)?;
            self.command_at(verb, pin, false, index)?
        } else {
            self.command(verb, pin, false)?
        };
        if verb == "machine-receive" {
            // Allow the destination's bounded journal wait before giving
            // up on a definite receipt. No retries of the request body.
            exchange_with_timeout(command, input, EXCHANGE_TIMEOUT + journal::LOCK_TIMEOUT)
        } else {
            exchange(command, input)
        }
    }

    fn current_route(&self) -> Option<&str> {
        let routes = self.ssh.as_ref()?;
        Some(&routes.aliases[routes.state.lock().unwrap().current])
    }

    // Never place a request body or an interactive terminal on a retryable
    // command. After a successful probe, a dropped connection is final.
    fn input_route(&self, routes: &Routes, start: usize) -> io::Result<usize> {
        if routes.aliases.len() == 1 {
            return Ok(0);
        }
        self.try_routes(routes, start, "true", |index, _| Ok(index))
    }

    fn try_routes<T>(
        &self,
        routes: &Routes,
        start: usize,
        verb: &str,
        decode: impl FnOnce(usize, &[u8]) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut failures = Vec::new();
        for (index, alias) in routes.aliases.iter().enumerate().skip(start) {
            let attempt = self
                .command_at(verb, None, false, index)
                .and_then(|command| exchange(command, None));
            match attempt {
                Ok(bytes) => {
                    routes
                        .state
                        .lock()
                        .unwrap()
                        .connected(index, Instant::now());
                    return decode(index, &bytes).map_err(|error| {
                        failures.push(format!("{alias}: {error}"));
                        io::Error::new(error.kind(), failures.join(", "))
                    });
                }
                Err(error) => {
                    let retry = error
                        .get_ref()
                        .is_some_and(|cause| cause.is::<DialFailure>());
                    failures.push(format!("{alias}: {error}"));
                    if !retry || index + 1 == routes.aliases.len() {
                        return Err(io::Error::new(error.kind(), failures.join(", ")));
                    }
                }
            }
        }
        Err(io::Error::other("invalid SSH route index"))
    }
    fn snapshot(&self) -> io::Result<Vec<Row>> {
        let verb = if self.operator {
            "operator-inventory"
        } else {
            "machine-inventory"
        };
        if let Some(routes) = &self.ssh {
            let start = routes.state.lock().unwrap().start(Instant::now());
            return self.try_routes(routes, start, verb, |_, bytes| self.decode_inventory(bytes));
        }
        let data = exchange(self.command(verb, None, false)?, None).map_err(|e| {
            let missing = self.operator.then(Operator::missing_here).flatten();
            missing.unwrap_or(e)
        })?;
        self.decode_inventory(&data)
    }

    fn decode_inventory(&self, data: &[u8]) -> io::Result<Vec<Row>> {
        let mut snap: Inventory =
            serde_json::from_slice(data).map_err(|_| io::Error::other("invalid inventory"))?;
        let mut seen = HashSet::new();
        if snap.version != PROTOCOL {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "incompatible endpoint",
            ));
        }
        for row in &mut snap.panes {
            if !seen.insert((row.pin.session, row.pin.pane))
                || row.pin.server == 0
                || row.pin.started == 0
                || !matches!(
                    row.state.as_str(),
                    "idle" | "working" | "blocked" | "down" | "done" | "unknown" | "shell"
                )
            {
                return Err(io::Error::other("malformed inventory"));
            }
            row.target = format!("{}/{}", self.name, row.pin.encode());
            row.session = clean(&row.session);
            row.name = clean(&row.name);
            row.team = row.team.as_deref().map(clean);
            row.task = clean(&row.task);
        }
        Ok(snap.panes)
    }
}
#[derive(Serialize)]
struct Status {
    machine: String,
    mode: &'static str,
    online: bool,
    route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    panes: Vec<Row>,
}
/// The file as it is, after the same checks as before a contact.
fn configured(file: &str) -> io::Result<()> {
    let machines = load(file)?;
    let machines: Vec<Configured<'_>> = machines.iter().map(Configured::from).collect();
    println!(
        "{}",
        serde_json::json!({"version": CONFIG_VERSION, "machines": machines})
    );
    Ok(())
}

fn list(file: &str, json: bool) -> io::Result<()> {
    let machines = load(file)?;
    let rows = thread::scope(|s| {
        let workers: Vec<_> = machines
            .iter()
            .map(|m| s.spawn(move || m.snapshot()))
            .collect();
        workers
            .into_iter()
            .zip(&machines)
            .map(|(h, m)| {
                let result = h.join().map_err(|_| io::Error::other("worker stopped"))?;
                Ok(Status {
                    machine: m.name.clone(),
                    mode: if m.input { "interactive" } else { "monitor" },
                    online: result.is_ok(),
                    route: result
                        .as_ref()
                        .ok()
                        .and_then(|_| m.current_route().map(str::to_owned)),
                    error: result.as_ref().err().map(ToString::to_string),
                    panes: result.unwrap_or_default(),
                })
            })
            .collect::<io::Result<Vec<_>>>()
    })?;
    let complete = rows.iter().all(|h| h.online);
    if json {
        println!(
            "{}",
            serde_json::json!({"version":PROTOCOL,"complete":complete,"machines":rows})
        );
    } else {
        for host in rows {
            match (host.route, host.error) {
                (Some(route), _) => println!("{} · online via {route}", host.machine),
                (_, Some(error)) => println!("{} · unavailable: {error}", host.machine),
                _ => println!("{} · online", host.machine),
            }
            for p in host.panes {
                println!(
                    "  {}/{}  {}  {}  {}",
                    host.machine,
                    p.pin.encode(),
                    p.session,
                    p.name,
                    super::home::activity::label(&p.state, p.work_mode)
                );
            }
        }
    }
    if !complete {
        return Err(io::Error::other("one or more machines unavailable"));
    }
    Ok(())
}
/// The own view looks again this soon after a key, and this soon after a change. While nothing changes
/// each wait is twice the last one, up to the longest. Behind a key it waits as long as the last look took, between these two:
/// a look that starts no program takes less than a millisecond.
const AT_ONCE: Duration = Duration::from_millis(1);
const SOON: Duration = Duration::from_millis(5);
const FLOWING: Duration = Duration::from_millis(40);
const LONGEST: Duration = Duration::from_millis(400);
/// While only the program writes, twelve pictures in a second are enough for text. Behind a key it is FLOWING.
const HANDS: Duration = Duration::from_secs(1);
const WRITING: Duration = Duration::from_millis(80);
/// Nobody sees our terminal. Each look starts a program, and many views stay open for hours behind the one in front. The
/// first look when somebody sees it again comes at once.
const UNSEEN: Duration = Duration::from_secs(5);
/// KOVAN makes its sidebar and marks it a moment later. Until then it looks like a neighbour, and no key passes.
const MARKED: Duration = Duration::from_millis(100);

/// A size of our terminal counts when it has stood still this long. A window that opens or is pulled has many, and the
/// program in the pane draws itself anew for each.
const SETTLED: Duration = Duration::from_millis(120);
/// While the size of the pane is somebody else's, we ask for ours at most this often.
const THEIRS: Duration = Duration::from_secs(1);

/// When a pane gets the size of our terminal: once for each size that our terminal has, and again when somebody types here
/// and another view has changed it since. So the size follows the hands, as tmux does it with its clients.
struct Fit {
    size: (u16, u16),
    since: Instant,
    asked: Option<Instant>,
}

impl Fit {
    fn new(now: Instant) -> Self {
        Self {
            size: (0, 0),
            since: now,
            asked: None,
        }
    }

    /// `typed`: keys have just gone to the program. `looked`: when the pane had the size that is given here.
    fn due(
        &mut self,
        size: (u16, u16),
        pane: (usize, usize),
        typed: bool,
        now: Instant,
        looked: Instant,
    ) -> bool {
        if self.size != size {
            *self = Self {
                size,
                ..Self::new(now)
            };
        }
        // Nobody works in a terminal like that. It is one that has not got its size yet, or a corner of a window, and the pane
        // would keep the size when it is closed.
        let small = size.0 < 40 || size.1 < 10;
        if small || pane == (size.0.into(), size.1.into()) {
            // There is nothing to ask for this size any more. If somebody changes the pane later, only typing asks again.
            // An older picture is no proof: the pane may have got the size before this one meanwhile, by our own wish.
            if small || looked >= self.since {
                self.asked.get_or_insert(now);
            }
            return false;
        }
        let due = match self.asked {
            None => now.duration_since(self.since) >= SETTLED,
            Some(asked) => typed && now.duration_since(asked) >= THEIRS,
        };
        if due {
            self.asked = Some(now);
        }
        due
    }

    /// Whether our terminal has a size that nobody has asked for yet.
    fn waits(&self) -> bool {
        self.asked.is_none()
    }
}

/// What one request asks of tmux.
#[derive(Clone, Copy)]
enum Ask<'a> {
    /// The screen, or these lines of the pane.
    Picture(Option<(isize, isize)>),
    /// Keys, and whether the program has to want paste marks for them.
    Keys(&'a [u8], bool),
    /// Columns for the pane, the size that its window needs for that, and how many panes are in it.
    Fit(u16, (usize, usize), usize),
}

// A grouped session still shares the window's active pane. Keep the view
// entirely local instead. Never attach an input-capable client to the source.
/// What `machine-join` takes for an own view on this system, for a program that opens one. It is named by `snapshot --views`.
pub(super) const OWN_VIEW: &[&str] = if cfg!(any(target_os = "linux", target_os = "macos")) {
    &[
        "--own-window",
        "--follow-pane",
        "--fit",
        "--sight",
        "--present",
        "--last",
    ]
} else {
    &[]
};

struct OwnWindow<'a> {
    mux: &'a Mux,
    pin: &'a Pin,
    /// The program that gets the keys. None: whatever runs in the pane, as in a terminal.
    subject: Option<(u32, u64)>,
    /// Whether the pane gets the size of our terminal while nobody else looks at it.
    fit: bool,
    /// Whether our terminal says who sees it, and whether it wants to know when the picture of now is there.
    sight: bool,
    present: bool,
    /// Who started this view says that nothing reads the terminal after it.
    last: bool,
    stopping: Arc<AtomicBool>,
    /// The end mark of a paste is on its way. No wish to stop comes before it, however often it is said.
    closing: Cell<bool>,
    socket: &'a str,
    operator_session: Option<String>,
}

impl OwnWindow<'_> {
    fn check_subject(&self) -> io::Result<()> {
        if self.stopping.load(Ordering::Relaxed) && !self.closing.get() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if self.subject.is_some() && crate::detect::launcher::subject(self.pin.pid) != self.subject
        {
            return Err(io::Error::other(
                "own-window foreground process changed or unavailable",
            ));
        }
        Ok(())
    }

    fn check(&self) -> io::Result<()> {
        check_target(self.mux, self.pin)?;
        self.check_window()?;
        if let Some(name) = &self.operator_session {
            if !Operator::load()?.permits(self.socket, name) {
                return Err(io::Error::other("Operator session not authorized"));
            }
        } else if super::home::desk::managed(self.socket) {
            return Err(io::Error::other("managed machine is monitor only"));
        }
        Ok(())
    }

    fn check_window(&self) -> io::Result<()> {
        let state = self.window_state()?;
        let state = if state.contains("\nxx") {
            thread::sleep(MARKED);
            self.window_state()?
        } else {
            state
        };
        let Some((window, pane)) = state.split_once('\n') else {
            return Err(io::Error::other("could not verify synchronize-panes"));
        };
        let Some((pane, version)) = pane.split_once(" paste=") else {
            return Err(io::Error::other("could not verify the paste mode"));
        };
        // Before 3.7 tmux does not tell whether the program marks a paste. Without that the line
        // ends of a paste would act as Enter.
        if let Some(version) = version.strip_prefix(' ') {
            return Err(too_old(version, "3.7"));
        }
        if !pane.starts_with("x ") {
            return Err(io::Error::other(
                "--own-window requires a single-pane window",
            ));
        }
        if window != "off" || pane != "x 0" {
            return Err(Self::synchronized());
        }
        Ok(())
    }
    /// The window's own value of `synchronize-panes`, then one x for each pane but KOVAN's sidebar, and the pane's value.
    fn window_state(&self) -> io::Result<String> {
        // A pane override can mask the window option in a pane format.
        // Inspect the inherited window value and the effective pane value.
        let dest = self.pin.dest();
        self.mux.query(&[
            "-N",
            "show-options",
            "-Awv",
            "-t",
            &dest,
            "synchronize-panes",
            ";",
            "display-message",
            "-p",
            "-t",
            &dest,
            "#{P:#{?@kovan-sidebar,,x}} #{?synchronize-panes,1,0} paste=#{bracket_paste_flag} #{version}",
        ])
    }

    fn synchronized() -> io::Error {
        io::Error::other("--own-window requires synchronize-panes off on both window and pane")
    }

    /// Why tmux refused. The picture and the keys share one condition, so its parts are asked for one by one.
    fn refused(&self) -> io::Error {
        self.check().err().unwrap_or_else(|| {
            io::Error::other(
                "--own-window needs the original live, single-pane, unsynchronized target",
            )
        })
    }

    /// The end of the program in the pane says more than the condition that failed by it.
    fn ended(&self, why: io::Error) -> io::Error {
        use rustix::process::{test_kill_process, Pid};
        let pid = i32::try_from(self.pin.pid).ok().and_then(Pid::from_raw);
        let gone = pid.is_none_or(|pid| test_kill_process(pid) == Err(rustix::io::Errno::SRCH));
        if gone && why.kind() != io::ErrorKind::Interrupted {
            io::Error::other("the program in this pane has ended")
        } else {
            why
        }
    }

    fn too_late(kind: Kind) -> io::Error {
        io::Error::other(match kind {
            Kind::Marked => "the program changed its paste mode under a paste; paste it again",
            _ => "the program changed its paste mode while text was on its way; send it again",
        })
    }

    // Run the condition and its immediate branch on the same server queue.
    // Only numeric pin fields, a validated operator session name and hex
    // bytes enter the command. No key material goes in the process arguments.
    // None: tmux refused, and nothing was sent.
    fn guarded(&self, ask: Ask) -> io::Result<Option<String>> {
        use super::whole;
        let p = self.pin;
        let dest = p.dest();
        let mut fields = concat!(
            "#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}",
            ".#{pane_dead}.#{pane_in_mode}.#{?@kovan-sidebar,1,0}.#{P:#{?@kovan-sidebar,,x}}",
            ".#{pane_input_off}.#{?synchronize-panes,1,0}"
        )
        .to_string();
        let mut expected = format!(
            "{}.{}.${}.@{}.%{}.{}.0.0.0.x.0.0",
            p.server, p.started, p.session, p.window, p.pane, p.pid
        );
        if let Some(name) = &self.operator_session {
            session_name(name)?;
            fields.push_str(".#{session_name}");
            expected.push('.');
            expected.push_str(name);
        }
        let action = match ask {
            Ask::Keys(bytes, bracketed) => {
                // Never forward an input batch under a different paste mode
                // from the one advertised to the local terminal.
                fields.push_str(".#{bracket_paste_flag}");
                expected.push_str(if bracketed { ".1" } else { ".0" });
                use std::fmt::Write;
                let mut keys = format!("send-keys -t '{dest}' -H");
                for byte in bytes {
                    write!(keys, " {byte:02x}").unwrap();
                }
                format!("{keys} ; display-message -p ok")
            }
            // Only while no client of tmux has this window, in its session, one of the same group or another one: it would
            // draw what they see anew. The option goes back at once, so that the next client decides on the size, as always.
            Ask::Fit(columns, (width, height), panes) => {
                fields.push_str(".#{window_panes}.#{window_zoomed_flag}.#{window_linked_sessions}.#{session_attached}.#{?session_group_attached,1,0}.#{==:#{window-size},manual}");
                expected.push_str(&format!(".{panes}.0.1.0.0.0"));
                // Beside the own sidebar of KOVAN tmux shares the new columns out between the two. They are all for the pane.
                let all = if panes > 1 {
                    format!(" ; resize-pane -t '{dest}' -x {columns}")
                } else {
                    String::new()
                };
                format!(
                    "resize-window -t '{dest}' -x {width} -y {height}{all} ; set-option -wu -t '{dest}' window-size ; display-message -p ok"
                )
            }
            // The window's own value of synchronize-panes is no part of the
            // condition above, so it is the first line of the answer.
            Ask::Picture(lines) => {
                let lines = lines
                    .map(|(first, last)| format!(" -S {first} -E {last}"))
                    .unwrap_or_default();
                format!(
                    "show-options -Awv -t '{dest}' synchronize-panes ; display-message -p -t '{dest}' '{}{}' ; capture-pane -e -N -p -t '{dest}'{lines}",
                    Frame::format(),
                    whole::MARK
                )
            }
        };
        // tmux can leave the condition unfinished, too, and that is no refusal. So the other branch says 'refused' only when
        // it has worked out to the end that something differs. Until then neither branch has done anything, and the same is
        // asked again.
        let request = format!(
            "if-shell -F -t '{dest}' '#{{==:{fields},{expected}}}' {{ {action} }} {{ \
             if-shell -F -t '{dest}' '#{{&&:#{{!=:{fields},{expected}}},#{{?pid,1,}}}}' \
             {{ display-message -p refused }} {{ display-message -p cut }} }}\n"
        );
        for _ in 0..whole::TRIES {
            self.check_subject()?;
            let reply = self.tell(&request)?;
            let reply = String::from_utf8_lossy(&reply);
            match (&*reply, ask) {
                ("refused\n", _) => return Ok(None),
                ("cut\n", _) => {}
                (_, Ask::Picture(_)) => {
                    // The second line is the one of `Frame::format`. What a pane shows is copied, and not worked out.
                    let line = reply.split('\n').nth(1);
                    if line.is_none_or(whole::line_is_whole) {
                        return Ok(Some(reply.replacen(whole::SHOWN, "", 1)));
                    }
                }
                ("ok\n", _) => return Ok(Some(reply.into_owned())),
                _ => return Err(io::Error::other("unexpected answer from tmux")),
            }
            thread::sleep(whole::PAUSE);
        }
        Err(whole::unanswered())
    }

    /// Commands as `tmux source-file -` takes them. What somebody types stands in no list of processes. It goes out once.
    fn tell(&self, request: &str) -> io::Result<Vec<u8>> {
        const WORDS: [&str; 3] = ["-N", "source-file", "-"];
        let (text, limit) = (request.as_bytes(), Duration::from_secs(3));
        match super::wire::ask(&self.mux.socket, &WORDS, Some(text), limit)? {
            Some(reply) if reply.code == 0 => Ok(reply.out),
            Some(_) => Err(io::Error::other("tmux refused the request")),
            None => exchange_with_timeout(self.mux.client(&WORDS), Some(text.to_vec()), limit),
        }
    }

    fn look(&self, lines: Option<(isize, isize)>) -> io::Result<Frame> {
        let picture = Ask::Picture(lines);
        let reply = match self.guarded(picture)? {
            Some(reply) => reply,
            None => {
                thread::sleep(MARKED);
                self.guarded(picture)?.ok_or_else(|| self.refused())?
            }
        };
        self.check_subject()?;
        match reply.split_once('\n') {
            Some(("off", frame)) => Frame::parse(frame),
            _ => Err(Self::synchronized()),
        }
    }

    fn run(&self, view: Option<&str>) -> io::Result<()> {
        use crossterm::{cursor, execute, terminal};
        use std::io::IsTerminal;
        use std::sync::mpsc::sync_channel;
        self.check()?;
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("--own-window requires a terminal"));
        }
        // Before the first byte: a window that opened this view asks for its name as soon as something comes. When it is not
        // there yet, the window waits for its next reading, and takes no key until then.
        let frame = self.look(None)?;
        if let Some(word) = view {
            let job = self.subject.unwrap_or(super::snapshot::views::ANY);
            self.pin.reserve_view(word, Some(job))?;
        }
        use rustix::termios::{self, OptionalActions};
        struct Reset {
            saved: termios::Termios,
            /// Whether our terminal made arrow keys of the wheel before.
            arrows: bool,
        }
        impl Drop for Reset {
            fn drop(&mut self) {
                let _ = Screen::reset(&mut io::stdout(), self.arrows);
                let _ = execute!(io::stdout(), cursor::Show, terminal::LeaveAlternateScreen);
                // Restore and discard unread input in the same tty operation.
                if termios::tcsetattr(io::stdin(), OptionalActions::Flush, &self.saved).is_err() {
                    let _ = termios::tcflush(io::stdin(), termios::QueueSelector::IFlush);
                    let _ = termios::tcsetattr(io::stdin(), OptionalActions::Now, &self.saved);
                }
            }
        }
        // This command owns the process until exit. Leave tty cleanup to
        // Reset on the main thread, never to the signal handler.
        use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
        for sig in [SIGTERM, SIGHUP, SIGINT, SIGQUIT] {
            signal_hook::flag::register(sig, Arc::clone(&self.stopping))?;
        }
        let saved = termios::tcgetattr(io::stdin())?;
        let mut raw = saved.clone();
        raw.make_raw();
        let mut reset = Reset {
            saved,
            arrows: false,
        };
        termios::tcsetattr(io::stdin(), OptionalActions::Now, &raw)?;
        // Read ahead while tmux checks a batch. SIGKILL discards bytes
        // already in this process, but cannot flush the tty for the caller.
        const CHUNK: usize = 256;
        let (tx, rx) = sync_channel(16 * 1024 / CHUNK);
        // Another size of our terminal is an empty read, and so is the wish to stop: the view may rest for seconds. When the
        // terminal is gone both threads end, and the channel with them.
        let wakes = [
            signal_hook::consts::SIGWINCH,
            SIGTERM,
            SIGHUP,
            SIGINT,
            SIGQUIT,
        ];
        let mut signals = signal_hook::iterator::Signals::new(wakes)?;
        let (gone, woken) = (signals.handle(), tx.clone());
        thread::spawn(move || {
            for _ in signals.forever() {
                if woken.send(Vec::new()).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            let mut buf = [0; CHUNK];
            let mut stdin = io::stdin().lock();
            while let Ok(n) = stdin.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
            gone.close();
        });
        let mut typed = Typed::new(rx);
        if self.sight {
            typed.sight();
        }
        let mut out = io::stdout();
        let mut pasting = false;
        let ended = self
            .watch(frame, &mut out, &mut typed, &mut pasting)
            .map_err(|why| self.ended(why));
        if pasting {
            // The program waits for the end mark, and would take the next keys of somebody else as text. The same
            // conditions hold as for a key, but for the wish to stop.
            self.closing.set(true);
            if self.check().is_ok() {
                let _ = self.guarded(Ask::Keys(PASTE_END, true));
            }
        }
        // Our terminal may be in the middle of a paste too. What it still sends belongs to nobody, and must not
        // reach the shell behind us, also when our display is gone.
        reset.arrows = typed.arrows();
        let _ = Screen::reset(&mut out, reset.arrows);
        let lang = crate::i18n::Lang::from_env();
        // Nobody is behind us when whoever started this view says so, or when a program has opened it for itself: the view is the
        // first in it, and nothing passes the keys of another terminal on, where a shell may wait or a pane beside this one.
        let passed_on = ["SSH_CONNECTION", "SSH_TTY", "TMUX", "STY", "ZELLIJ"]
            .iter()
            .any(|name| std::env::var_os(name).is_some());
        let first =
            || rustix::process::getsid(None).is_ok_and(|first| first == rustix::process::getpid());
        let alone = self.last || (view.is_some() && !passed_on && first());
        let sure = alone || typed.drain(&mut out, lang);
        drop(reset);
        if !sure {
            // The terminal may be gone, so this must not fail.
            let _ = writeln!(
                io::stderr(),
                "kovan: nothing came for 30 seconds; what is left of a paste reaches the next program"
            );
        }
        ended
    }

    /// The present, or the lines of the past that somebody looks at. The pane may write on meanwhile, and the same
    /// lines have other numbers then.
    fn look_at(&self, past: &mut Past, rows: usize) -> io::Result<Frame> {
        for _ in 0..3 {
            let Some(lines) = past.lines(rows) else { break };
            let frame = self.look(Some(lines))?;
            if frame.other_screen {
                past.gone();
                break;
            }
            if !past.moved(frame.lengths, rows) {
                return Ok(frame);
            }
        }
        // It writes more quickly than anybody reads: one more try would not be better than the last one.
        self.look(past.lines(rows))
    }

    /// Whether somebody has decided on the size of this window, by a value of its own for `window-size`. Then it is not
    /// ours to change, and the value is not ours to take away. Asked each time, because they can do it at any time.
    fn fixed(&self) -> bool {
        let dest = self.pin.dest();
        let own = ["-N", "show-options", "-wqv", "-t", &dest, "window-size"];
        self.mux.query(&own).map_or(true, |value| !value.is_empty())
    }

    /// Shows the pane and sends the keys, until somebody leaves or a condition fails.
    fn watch(
        &self,
        mut frame: Frame,
        out: &mut io::Stdout,
        typed: &mut Typed,
        pasting: &mut bool,
    ) -> io::Result<()> {
        use crossterm::{cursor, execute, terminal};
        use std::sync::mpsc::RecvTimeoutError;
        execute!(
            out,
            terminal::EnterAlternateScreen,
            terminal::DisableLineWrap,
            cursor::Hide
        )?;
        write!(out, "{}{FIRST}", Screen::NO_ARROWS)?;
        out.flush()?;
        typed.asked(false);
        let mut screen = Screen::default();
        let mut wait = FLOWING;
        let mut looked = Instant::now();
        let mut took = SOON;
        // When somebody typed last.
        let mut hands = looked;
        let mut tries = 0;
        let mut past = Past::default();
        let mut typing = false;
        let mut unseen = false;
        let mut answer = false;
        let mut fit = self.fit.then(|| Fit::new(Instant::now()));
        let lang = crate::i18n::Lang::from_env();
        loop {
            let size = terminal::size()?;
            let typed_now = std::mem::take(&mut typing);
            if let Some(fit) = fit.as_mut().filter(|_| past.below().is_none()) {
                if fit.due(size, frame.size(), typed_now, Instant::now(), looked) {
                    // Refused: somebody looks at it. It may also fail, for example by a hook of the user. The view is good
                    // without it, and the next look says what is really wrong.
                    if let Some(window) = frame.window_for(size).filter(|_| !self.fixed()) {
                        let _ = self.guarded(Ask::Fit(size.0, window, frame.panes));
                    }
                    wait = FLOWING;
                } else if fit.waits() {
                    wait = wait.min(FLOWING);
                }
            }
            // The last row says that this is the past.
            let rows = usize::from(size.1).saturating_sub(1);
            screen.arrows(out, self.subject.is_none() && frame.other_screen)?;
            let marks = if let Some(below) = past.below() {
                let note = crate::i18n::Msg::LookingBack.text(lang);
                screen.show_past(out, &frame, (below, note), size)?
            } else {
                screen.show(out, &frame, size)?
            };
            if let Some(marks) = marks {
                typed.asked(marks);
            }
            if std::mem::take(&mut answer) {
                write!(out, "{PRESENT}")?;
                out.flush()?;
            }
            match typed.next(wait) {
                Ok(batch) if batch.kind == Kind::Unseen => {
                    unseen = true;
                    wait = UNSEEN;
                    continue;
                }
                // Somebody who pulls at the edge of a window makes many sizes in a moment.
                Ok(batch) if batch.kind == Kind::Woken => {
                    self.check_subject()?;
                    wait = wait.min(FLOWING.saturating_sub(looked.elapsed()).max(SOON));
                    continue;
                }
                Ok(batch) if batch.kind == Kind::Seen => {
                    unseen = false;
                    answer = self.present;
                }
                Ok(mut batch) => {
                    hands = Instant::now();
                    self.check_subject()?;
                    if batch.bytes.contains(&0x1d) {
                        return Ok(());
                    }
                    // Who types is there, also when our terminal forgets to say so. What came meanwhile is not on the screen.
                    let old = std::mem::take(&mut unseen) && {
                        let next = self.look_at(&mut past, rows)?;
                        looked = Instant::now();
                        std::mem::replace(&mut frame, next) != frame
                    };
                    let pane = (!frame.other_screen).then_some(frame.lengths);
                    let looking = past.below().is_some();
                    if batch.kind == Kind::Marked {
                        past.leave();
                    } else {
                        let (first, view) =
                            past.takes(&batch.bytes, pane, rows, screen.mouse(), old);
                        typed.split(&mut batch, first);
                        if view {
                            // For the view alone. The picture of it is the next one.
                            frame = self.look_at(&mut past, rows)?;
                            looked = Instant::now();
                            wait = FLOWING;
                            continue;
                        }
                    }
                    self.check()?;
                    if batch.outdated(frame.bracketed()) {
                        return Err(Self::too_late(batch.kind));
                    }
                    wait = took.clamp(AT_ONCE, SOON);
                    if self
                        .guarded(Ask::Keys(&batch.bytes, frame.bracketed()))?
                        .is_none()
                    {
                        // The look has every condition but the paste mode, so it ends the view when one of
                        // them fails. Otherwise the program changed that mode since our last look, as a prompt
                        // does at each line. Keys mean the same under both, so they go out again.
                        frame = self.look(None)?;
                        // Text without marks is what it was, where the program has just left them. The program may have the
                        // first part of a paste with marks already.
                        if batch.kind == Kind::Marked || batch.outdated(frame.bracketed()) {
                            return Err(Self::too_late(batch.kind));
                        }
                        tries += 1;
                        if tries > 5 {
                            return Err(self.refused());
                        }
                        if let Some(marks) = screen.show(out, &frame, terminal::size()?)? {
                            typed.asked(marks);
                        }
                        typed.again(batch);
                        continue;
                    }
                    tries = 0;
                    typing = true;
                    *pasting = batch.open;
                    // The last picture of somebody who has just come back is one of the past.
                    if looked.elapsed() < LONGEST && !looking {
                        continue;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => (),
            }
            let begun = Instant::now();
            let next = self.look_at(&mut past, rows)?;
            looked = Instant::now();
            took = looked - begun;
            wait = if unseen {
                UNSEEN
            } else if next != frame {
                if hands.elapsed() < HANDS {
                    FLOWING
                } else {
                    WRITING
                }
            } else {
                LONGEST.min(wait * 2)
            };
            frame = next;
        }
    }
}

pub(super) fn run(mux: &Mux, op: &str, args: &[&str]) -> io::Result<()> {
    match (op, args) {
        ("flow", args) => flow::run(mux, args),
        ("machine-flow", []) => flow::receive(mux),
        ("machines", ["--help" | "-h"]) => {
            println!(
                "kovan machines FILE [--json]   Show configured endpoints and pane identities\n\
                 kovan machines FILE --config --json   Print the checked file, contact nobody"
            );
            Ok(())
        }
        ("machines", [file]) => list(file, false),
        ("machines", [file, "--json"]) => list(file, true),
        ("machines", [file, "--config", "--json"] | [file, "--json", "--config"]) => {
            configured(file)
        }
        ("roster", ["--local"]) => roster::list_with_local(mux, false),
        ("roster", ["--local", "--json"] | ["--json", "--local"]) => {
            roster::list_with_local(mux, true)
        }
        ("roster", []) => roster::list(false),
        ("roster", ["--json"]) => roster::list(true),
        ("desk", [file]) => desk::open(file, false),
        ("desk", [file, "--mesh"]) => desk::open(file, true),
        ("internal-machines", [file, "local"]) => desk::rail(mux, file, false),
        ("internal-machines", [file, "mesh"]) => desk::rail(mux, file, true),
        ("internal-machines", ["join-routes", raw, encoded, start]) => {
            let machine: Machine = serde_json::from_str(raw)?;
            validate(std::slice::from_ref(&machine))?;
            let pin = Pin::parse(encoded)?;
            let routes = machine
                .ssh
                .as_ref()
                .filter(|_| machine.input)
                .ok_or_else(|| io::Error::other("explicit SSH input required"))?;
            let index = machine.input_route(routes, start.parse().map_err(io::Error::other)?)?;
            Err(machine
                .command_at("machine-join", Some(&pin), true, index)?
                .exec())
        }
        ("machine-inventory", []) => {
            serde_json::to_writer(io::stdout().lock(), &inventory(mux)?)?;
            Ok(())
        }
        ("operator-inventory", []) => {
            let grant = Operator::load_labels()?;
            serde_json::to_writer(io::stdout().lock(), &read_rows(mux, None, Some(&grant))?)?;
            Ok(())
        }

        ("machine-join", [_]) => Err(io::Error::other("explicit input required for machine-join")),
        ("machine-join", [encoded, mode @ ("--interactive" | "--operator"), extra @ ..]) => {
            let (mut own, mut follow, mut fit, mut sight, mut present, mut last) =
                (false, false, false, false, false, false);
            let mut view = None;
            let mut rest = extra;
            while !rest.is_empty() {
                rest = match rest {
                    ["--own-window", rest @ ..] if !own => {
                        own = true;
                        rest
                    }
                    ["--follow-pane", rest @ ..] if !follow => {
                        follow = true;
                        rest
                    }
                    ["--fit", rest @ ..] if !fit => {
                        fit = true;
                        rest
                    }
                    ["--sight", rest @ ..] if !sight => {
                        sight = true;
                        rest
                    }
                    ["--present", rest @ ..] if !present => {
                        present = true;
                        rest
                    }
                    ["--last", rest @ ..] if !last => {
                        last = true;
                        rest
                    }
                    ["--view", word, rest @ ..] if view.is_none() => {
                        view = Some(*word);
                        rest
                    }
                    _ => return Err(io::Error::other("invalid machine-join flags")),
                };
            }
            if (follow || fit || sight || last) && !own {
                return Err(io::Error::other(
                    "--follow-pane, --fit, --sight and --last need --own-window",
                ));
            }
            if present && !sight {
                return Err(io::Error::other("--present needs --sight"));
            }
            let p = Pin::parse(encoded)?;
            check_target(mux, &p)?;
            let mut operator_session = None;
            let socket =
                mux.query(&["display-message", "-p", "-t", &p.dest(), "#{socket_path}"])?;
            if *mode == "--operator" {
                let grant = Operator::load()?;
                let session = mux.query(&[
                    "-N",
                    "display-message",
                    "-p",
                    "-t",
                    &p.dest(),
                    "#{session_name}",
                ])?;
                if !grant.permits(&socket, &session) {
                    return Err(io::Error::other("Operator session not authorized"));
                }
                operator_session = Some(session);
                check_target(mux, &p)?;
            } else if super::home::desk::managed(&socket) {
                return Err(io::Error::other("managed machine is monitor only"));
            }
            if own {
                let subject = crate::detect::launcher::subject(p.pid);
                if subject.is_none() && !follow {
                    return Err(io::Error::other(
                        "own-window foreground identity unavailable",
                    ));
                }
                return OwnWindow {
                    mux,
                    pin: &p,
                    stopping: Arc::new(AtomicBool::new(false)),
                    closing: Cell::new(false),
                    subject: subject.filter(|_| !follow),
                    fit,
                    sight,
                    present,
                    last,
                    socket: &socket,
                    operator_session,
                }
                .run(view);
            }
            // The client of our core cannot attach to a server before 3.6, and it ends without a word.
            let version = mux.query(&["-N", "display-message", "-p", "#{version}"])?;
            if before_3_6(&version) {
                return Err(too_old(&version, "3.6"));
            }
            // The word on this is the user's and holds for the whole session. tmux has none for one client.
            let dest = p.dest();
            let word = [
                "-N",
                "show-options",
                "-Av",
                "-t",
                &dest,
                "detach-on-destroy",
            ];
            let word = mux.query(&word)?;
            if word != "on" {
                return Err(io::Error::other(format!(
                    "when this session ends tmux would move the terminal to another one, and the keys with it \
                     (detach-on-destroy {word}); use --own-window, for a shell with --follow-pane"
                )));
            }
            if let Some(word) = view {
                p.reserve_view(word, None)?;
            }
            Err(Command::new(crate::core_path())
                .args(&mux.socket)
                .args([
                    "-N",
                    "attach-session",
                    "-E",
                    "-f",
                    "ignore-size",
                    "-t",
                    &p.dest(),
                ])
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .exec())
        }
        ("transfer", rest) => transfer(rest),
        ("machine-receive", [encoded]) => receive(mux, &Pin::parse(encoded)?),
        _ => Err(io::Error::other("see kovan --help for machine commands")),
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Proposal {
    pub version: u8,
    pub request: String,
    pub origin: String,
    pub from: String,
    pub destination: String,
    pub to: String,
    pub title: String,
    pub note: String,
    pub stage: String,
}
fn endpoint<'a>(hosts: &'a [Machine], arg: &str) -> io::Result<(&'a Machine, Pin)> {
    let (name, raw) = arg
        .split_once('/')
        .ok_or_else(|| io::Error::other("use the machine/pin value from machines FILE"))?;
    let host = hosts
        .iter()
        .find(|m| m.name == name)
        .ok_or_else(|| io::Error::other("unknown machine"))?;
    Ok((host, Pin::parse(raw)?))
}
fn transfer(args: &[&str]) -> io::Result<()> {
    let [file, from, to, "--id", request, "--note", note, options @ ..] = args else {
        return Err(io::Error::other(
            "transfer FILE FROM TO --id REQUEST --note TEXT [--stage STAGE]",
        ));
    };
    let stage = match options {
        [] => "build",
        ["--stage", label] => label,
        _ => return Err(io::Error::other("invalid stage flag")),
    };
    session_name(request)?;
    let hosts = load(file)?;
    let (src, a) = endpoint(&hosts, from)?;
    let (dst, b) = endpoint(&hosts, to)?;
    if src.name == dst.name {
        return Err(io::Error::other("choose distinct machines"));
    }
    let row = src
        .snapshot()?
        .into_iter()
        .find(|row| row.pin == a && row.available)
        .ok_or_else(|| io::Error::other("source changed or unavailable"))?;
    let proposal = Proposal {
        version: PROTOCOL,
        request: request.to_string(),
        origin: src.name.clone(),
        from: a.encode(),
        destination: dst.name.clone(),
        to: b.encode(),
        title: row.task,
        note: note.to_string(),
        stage: stage.to_string(),
    };
    proposal.validate()?;
    let output = dst
        .request(
            "machine-receive",
            Some(&b),
            Some(serde_json::to_vec(&proposal)?),
        )
        .map_err(|_| {
            io::Error::other(
                "no confirmed receipt; check destination history before retrying with the same ID",
            )
        })?;
    if let Some(code) = refusal(&output) {
        let hint = match code {
            "conflict" => "conflict: this request ID is taken by another proposal; use a new ID",
            "busy" => "busy: the target holds a task or handoff; retry later with the same ID",
            "unavailable" => "unavailable: the target cannot be confirmed; refresh its pin",
            _ => "recheck the target, task and request ID",
        };
        return Err(io::Error::other(format!(
            "destination refused the proposal; {hint}"
        )));
    }
    let receipt: Receipt = serde_json::from_slice(&output)?;
    if receipt.request != *request
        || receipt.to != b.encode()
        || !super::valid_id(&receipt.id, 'h')
        || !matches!(
            receipt.state.as_str(),
            "pending" | "assigning" | "accepted" | "cancelled" | "restored" | "expired"
        )
    {
        return Err(io::Error::other("invalid destination receipt"));
    }
    println!("{}", serde_json::to_string(&receipt)?);
    Ok(())
}
/// Where a proposal comes from: the wire must speak the current protocol; a record already in the
/// handoff journal was written under its own version and must still read after a bump (#62).
#[derive(Clone, Copy)]
enum Gate {
    Wire,
    Stored,
}
impl Proposal {
    pub(super) fn validate(&self) -> io::Result<()> {
        self.check(PROTOCOL, Gate::Wire)
    }
    /// For a transfer read back from the handoff journal by a build whose protocol is `current`
    /// (PROTOCOL in production): any version that build knows (1..=current), with every
    /// field still checked. A record from a newer build is refused with a message that says so.
    pub(super) fn validate_stored_at(&self, current: u8) -> io::Result<()> {
        self.check(current, Gate::Stored)
    }
    fn check(&self, current: u8, gate: Gate) -> io::Result<()> {
        if matches!(gate, Gate::Stored) && self.version > current {
            return Err(io::Error::other(format!(
                "a handoff record was written by a newer KOVAN (transfer protocol {}, this build {}); \
                 run that version or newer",
                self.version, current
            )));
        }
        session_name(&self.origin)?;
        session_name(&self.destination)?;
        session_name(&self.request)?;
        Pin::parse(&self.from)?;
        Pin::parse(&self.to)?;
        let known = match gate {
            Gate::Wire => self.version == current,
            Gate::Stored => (1..=current).contains(&self.version),
        };
        if !known
            || self.origin == self.destination
            || !journal::stage(&self.stage)
            || !journal::printable(&self.note, 1000)
            || !journal::printable(&self.title, 120)
            || self.title.ends_with(';')
        {
            return Err(io::Error::other(
                "check task title, stage, destination and note",
            ));
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub request: String,
    pub id: String,
    pub to: String,
    pub state: String,
}
/// A refusal with a stable reason code (#59): "conflict", "busy", "unavailable" or, for a flow, "repeated". The code
/// lives in the error itself, so an operating system error is never mistaken for one.
#[derive(Debug)]
struct Refusal(&'static str, String);
impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for Refusal {}
/// Tag `e` with a reason code. Its kind and message stay as they were.
pub(super) fn refuse(code: &'static str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), Refusal(code, e.to_string()))
}
/// The code of a tagged refusal. `None` is an unknown reason; it is never guessed.
fn reason(e: &io::Error) -> Option<&'static str> {
    e.get_ref()
        .and_then(|inner| inner.downcast_ref::<Refusal>())
        .map(|r| r.0)
}
/// The reason in a destination's refusal line. An older destination sends no code and a
/// newer one may send another: both read as "refused", reason unknown.
fn refusal(output: &[u8]) -> Option<&'static str> {
    let code = output.strip_prefix(b"refused")?.strip_suffix(b"\n")?;
    match code {
        b" conflict" => Some("conflict"),
        b" busy" => Some("busy"),
        b" unavailable" => Some("unavailable"),
        _ if code.is_empty() || code[0] == b' ' => Some("refused"),
        _ => None,
    }
}
fn receive(mux: &Mux, pin: &Pin) -> io::Result<()> {
    let mut body = vec![];
    io::stdin().take(32769).read_to_end(&mut body)?;
    if body.len() > 32768 {
        return Err(io::Error::other("proposal too large"));
    }
    let p: Proposal = serde_json::from_slice(&body)?;
    p.validate()?;
    if pin.encode() != p.to {
        return Err(io::Error::other("unexpected target"));
    }
    let from = Pin::parse(&p.from)?;
    let mut session = mux.clone();
    session.anchor = Some(format!("${}:", pin.session));
    let receipt = match journal::propose(&session, p, &from.id(), &pin.id(), || {
        check_target(&session, pin).map_err(|_| {
            let e = io::Error::new(io::ErrorKind::InvalidInput, "target unavailable");
            refuse("unavailable", e)
        })
    }) {
        Ok(row) => row,
        Err(e) if e.kind() == io::ErrorKind::InvalidInput || reason(&e) == Some("busy") => {
            match reason(&e) {
                Some(code) => println!("refused {code}"),
                None => println!("refused"),
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    println!("{}", serde_json::to_string(&receipt)?);
    Ok(())
}

/// Reason class of a failed endpoint call, carried as the error kind so a
/// caller can name it (#148). SSH reports its own failures as 255, after
/// ConnectTimeout=4 when the host never answered, and the remote shell reports
/// a missing or non-executable program as 127 or 126.
fn fault(ssh: bool, code: Option<i32>, elapsed: Duration) -> io::ErrorKind {
    match code {
        Some(255) if ssh && elapsed >= Duration::from_secs(4) => io::ErrorKind::TimedOut,
        Some(255) if ssh => io::ErrorKind::ConnectionRefused,
        Some(126 | 127) if ssh => io::ErrorKind::NotFound,
        _ => io::ErrorKind::Other,
    }
}

#[derive(Debug)]
struct DialFailure(&'static str);

impl std::fmt::Display for DialFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for DialFailure {}

fn jump_forwarding_failed(message: &str) -> bool {
    // One authenticated hop can precede a failed stdio channel. A second
    // login, target refusal or unrelated diagnostic makes the result ambiguous.
    let mut lines = message.lines().peekable();
    lines.next_if(|line| line.starts_with("Authenticated to "));
    let Some(reason) = lines
        .next()
        .and_then(|line| line.strip_prefix("channel 0: open failed: "))
    else {
        return false;
    };
    if !(reason.starts_with("connect failed: ")
        || reason == "administratively prohibited"
        || reason.starts_with("administratively prohibited: "))
        || lines.next() != Some("stdio forwarding failed")
    {
        return false;
    }
    // The outer SSH client can also report its interrupted key exchange.
    lines.next_if_eq(&"kex_exchange_identification: Connection closed by remote host");
    lines.next_if_eq(&"Connection closed by UNKNOWN port 65535");
    lines.next().is_none()
}

fn banner_exchange_timed_out(message: &str) -> bool {
    let mut lines = message.lines().peekable();
    // A jump login can precede the target banner, but never a second login.
    lines.next_if(|line| {
        line.strip_prefix("Authenticated to ")
            .is_some_and(|hop| !hop.trim().is_empty() && !hop.contains('\r'))
    });
    if lines.next() != Some("Connection timed out during banner exchange") {
        return false;
    }
    let Some(detail) = lines.next() else {
        return true;
    };
    let Some((host, port)) = detail
        .strip_prefix("Connection to ")
        .and_then(|s| s.strip_suffix(" timed out"))
        .and_then(|s| s.rsplit_once(" port "))
    else {
        return false;
    };
    !host.trim().is_empty()
        && !host.contains('\r')
        && !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && lines.next().is_none()
}

fn connection_failure(stderr: &[u8]) -> Option<&'static str> {
    // Ambiguous exits, authentication failures and disconnects after login
    // must stop. Never publish raw SSH diagnostics (hosts, paths, banners).
    if stderr.len() > 4096 {
        return None;
    }
    let message = std::str::from_utf8(stderr).ok()?;
    if banner_exchange_timed_out(message) {
        return Some("connection timed out");
    }
    let message = message.trim_end();
    if message.contains(['\r', '\n']) {
        return jump_forwarding_failed(message).then_some("jump forwarding failed");
    }
    if message.starts_with("ssh: Could not resolve hostname ") {
        return Some("name resolution failed");
    }
    let (_, reason) = message
        .strip_prefix("ssh: connect to host ")?
        .rsplit_once(": ")?;
    match reason {
        "Connection refused" => Some("connection refused"),
        "Connection timed out" | "Operation timed out" => Some("connection timed out"),
        "No route to host" | "Network is unreachable" | "Host is down" => Some("unreachable"),
        _ => None,
    }
}

const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(7);

fn exchange(command: Command, input: Option<Vec<u8>>) -> io::Result<Vec<u8>> {
    exchange_with_timeout(command, input, EXCHANGE_TIMEOUT)
}

fn exchange_with_timeout(
    mut command: Command,
    input: Option<Vec<u8>>,
    timeout: Duration,
) -> io::Result<Vec<u8>> {
    let ssh = Path::new(command.get_program()).ends_with("ssh");
    let retryable = ssh && input.is_none();
    let started = std::time::Instant::now();
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(if retryable {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    let diagnostics = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.by_ref().take(4097).read_to_end(&mut bytes)?;
            io::copy(&mut pipe, &mut io::sink())?;
            Ok::<_, io::Error>(bytes)
        })
    });
    let mut stdout = child.stdout.take().unwrap();
    let drain = thread::spawn(move || {
        let mut bytes = vec![];
        stdout.by_ref().take(LIMIT + 1).read_to_end(&mut bytes)?;
        Ok::<_, io::Error>(bytes)
    });
    let writer = input.map(|bytes| {
        let mut pipe = child.stdin.take().unwrap();
        thread::spawn(move || pipe.write_all(&bytes))
    });
    let status = match child.wait_timeout(timeout) {
        Ok(Some(s)) => s,
        other => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(other
                .err()
                .unwrap_or_else(|| io::ErrorKind::TimedOut.into()));
        }
    };
    let bytes = drain
        .join()
        .map_err(|_| io::Error::other("response reader stopped"))??;
    if !status.success() {
        if status.code() == Some(255) && bytes.is_empty() {
            if let Some(pipe) = diagnostics {
                let stderr = pipe
                    .join()
                    .map_err(|_| io::Error::other("SSH reader stopped"))??;
                if let Some(reason) = connection_failure(&stderr) {
                    let kind = if reason == "connection timed out" {
                        io::ErrorKind::TimedOut
                    } else {
                        io::ErrorKind::ConnectionRefused
                    };
                    return Err(io::Error::new(kind, DialFailure(reason)));
                }
            }
        }
        return Err(io::Error::new(
            fault(ssh, status.code(), started.elapsed()),
            format!("endpoint unavailable or request refused ({status})"),
        ));
    }
    if let Some(handle) = writer {
        handle
            .join()
            .map_err(|_| io::Error::other("request writer stopped"))??;
    }
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other("oversized machine response"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_is_asked_to_fit_once_for_a_size_and_again_for_whoever_types() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let (small, large) = ((80, 24), (200, 50));
        let pane = (80usize, 24usize);
        let mut fit = Fit::new(start);
        // A window that is pulled: only the size at which it stops.
        for (ms, width) in [(0, 90), (50, 120), (100, 160), (150, 200)] {
            assert!(!fit.due((width, 50), pane, false, at(ms), at(ms)) && fit.waits());
        }
        assert!(!fit.due(large, pane, false, at(200), at(200)) && fit.waits());
        assert!(fit.due(large, pane, false, at(271), at(271)) && !fit.waits());
        // Somebody else has the pane: once, and then at most once in a second, for keys alone.
        assert!(!fit.due(large, pane, false, at(5000), at(5000)));
        assert!(fit.due(large, pane, true, at(5001), at(5001)));
        assert!(!fit.due(large, pane, true, at(5900), at(5900)));
        assert!(fit.due(large, pane, true, at(6002), at(6002)));
        // It fits, or our terminal is no place to work in. Then there is nothing to wait for, and the view may rest.
        assert!(!fit.due(large, (200, 50), true, at(9000), at(9000)));
        for size in [(0, 0), (39, 50), (200, 9)] {
            assert!(!fit.due(size, pane, true, at(9001), at(9001)) && !fit.waits());
            assert!(!fit.due(size, pane, true, at(19_000), at(19_000)));
        }
        assert!(!fit.due(small, pane, true, at(20_000), at(20_000)) && !fit.waits());
        // A pane that has the size from the beginning, for example because an agent is opened again. When another view gives
        // it another size later, that one keeps it until somebody types here.
        let mut fit = Fit::new(start);
        assert!(!fit.due(small, pane, false, at(0), at(0)) && !fit.waits());
        assert!(!fit.due(small, (100, 30), false, at(5000), at(5000)) && !fit.waits());
        assert!(fit.due(small, (100, 30), true, at(5001), at(5001)));
        // Back to the first size as soon as the pane has got the other one. The picture is from before that.
        let mut fit = Fit::new(start);
        assert!(
            !fit.due(large, pane, false, at(0), at(0))
                && fit.due(large, pane, false, at(120), at(100))
        );
        assert!(!fit.due(small, pane, false, at(130), at(100)) && fit.waits());
        assert!(!fit.due(small, (200, 50), false, at(170), at(170)) && fit.waits());
        assert!(fit.due(small, (200, 50), false, at(250), at(210)));
        // Another size, and back to the one that the pane has.
        assert!(!fit.due(large, pane, false, at(9000), at(9000)) && fit.waits());
        assert!(!fit.due(small, pane, false, at(9050), at(9050)) && !fit.waits());
    }

    #[test]
    fn only_a_number_known_to_be_older_is_refused() {
        for old in ["3.5a", "3.5", "3.4", "3.2a", "2.9", "1.8"] {
            assert!(before_3_6(old), "{old}");
        }
        for tried in [
            "3.6",
            "3.6b",
            "3.10",
            "3.8a",
            "4.0",
            "next-3.7",
            "openbsd-7.8",
            "master",
            "",
        ] {
            assert!(!before_3_6(tried), "{tried}");
        }
    }
    #[test]
    fn ssh_routes_share_preference_and_rate_limit_failback() {
        let host: Machine = toml::from_str("name='desk'\nssh=['wired','wifi','tail']").unwrap();
        let worker = host.clone();
        let now = Instant::now();
        let routes = worker.ssh.as_ref().unwrap();
        let mut state = routes.state.lock().unwrap();
        assert_eq!(state.start(now), 0);
        state.connected(2, now);
        state.connected(2, now + Duration::from_secs(45));
        assert_eq!(state.start(now + Duration::from_secs(59)), 2);
        assert_eq!(state.start(now + Duration::from_secs(60)), 0);
        assert_eq!(state.start(now + Duration::from_secs(61)), 2);
        state.connected(1, now + Duration::from_secs(62));
        drop(state);
        assert_eq!(host.current_route(), Some("wifi"));
        let mut state = routes.state.lock().unwrap();
        assert_eq!(state.start(now + Duration::from_secs(119)), 1);
        assert_eq!(state.start(now + Duration::from_secs(120)), 0);
        state.connected(0, now + Duration::from_secs(120));
        drop(state);
        assert_eq!(host.current_route(), Some("wired"));
    }

    #[test]
    fn ssh_routes_join_carries_the_pinned_target_and_selected_alias() {
        let mut host: Machine = toml::from_str(
            "name='desk'\nssh=['wired','wifi','tail']\noperator=true\nprogram='/opt/bin/kovan'",
        )
        .unwrap();
        let pin = Pin::parse("2.3.4.5.6.7").unwrap();
        assert!(host.command("machine-join", Some(&pin), true).is_err());
        host.input = true;
        host.ssh
            .as_ref()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .connected(1, Instant::now());
        let join = host.command("machine-join", Some(&pin), true).unwrap();
        let args: Vec<_> = join.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(&args[..2], ["internal-machines", "join-routes"]);
        assert_eq!(&args[3..], ["2.3.4.5.6.7", "1"]);
        let copy: Machine = serde_json::from_str(args[2]).unwrap();
        validate(std::slice::from_ref(&copy)).unwrap();
        let selected = copy
            .command_at("machine-join", Some(&pin), true, 1)
            .unwrap();
        let words: Vec<_> = selected.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(words.contains(&"-tt"));
        assert!(words.ends_with(&[
            "--",
            "wifi",
            "/opt/bin/kovan",
            "-L",
            "kovan",
            "machine-join",
            "2.3.4.5.6.7",
            "--operator"
        ]));
    }

    #[test]
    fn ssh_routes_require_banner_evidence_for_a_proxy_timeout() {
        let banner = "Connection timed out during banner exchange";
        let end = "Connection to UNKNOWN port 65535 timed out";
        let jump = "Authenticated to jump ([127.0.0.1]:22) using publickey.";
        for text in [
            banner.to_owned(),
            format!("{banner}\n{end}\n"),
            format!("{jump}\r\n{banner}\r\n{end}\r\n"),
            format!("{jump}\n{banner}"),
            format!("{banner}\nConnection to example port 22 timed out"),
        ] {
            assert_eq!(
                connection_failure(text.as_bytes()),
                Some("connection timed out")
            );
        }
        for text in [
            end.to_owned(),
            "Connection closed by example".into(),
            format!("{jump}\nAuthenticated to target\n{banner}\n{end}"),
            format!("{banner}\nAuthenticated to target"),
            format!("{banner}\n{end}\nextra"),
            format!("{banner}\n\n"),
            format!("{banner}\nConnection to example port invalid timed out"),
            format!("{banner}\nConnection to example port  timed out"),
            format!("{banner}\nConnection to  port 22 timed out"),
        ] {
            assert_eq!(connection_failure(text.as_bytes()), None, "{text:?}");
        }
    }

    #[test]
    fn ssh_routes_distinguish_jump_login_from_target_login() {
        let jump = "Authenticated to jump ([127.0.0.1]:22) using publickey.\r\n";
        let failure = "channel 0: open failed: connect failed: Connection refused\r\nstdio forwarding failed\r\n";
        let closed = "kex_exchange_identification: Connection closed by remote host\r\nConnection closed by UNKNOWN port 65535\r\n";
        for text in [
            failure.to_owned(),
            format!("{jump}{failure}"),
            format!("{jump}{failure}{closed}"),
            "channel 0: open failed: administratively prohibited: open failed\nstdio forwarding failed".into(),
        ] {
            assert_eq!(connection_failure(text.as_bytes()), Some("jump forwarding failed"));
        }
        for text in [
            format!("{jump}Authenticated to target\n{failure}"),
            format!("{jump}target: Permission denied (publickey).\n{failure}"),
            format!("{jump}{failure}remote program exited"),
            format!("{jump}stdio forwarding failed"),
            "channel 0: open failed: connect failed: Connection refused".into(),
        ] {
            assert_eq!(connection_failure(text.as_bytes()), None);
        }
    }

    #[test]
    fn ssh_routes_only_retry_unambiguous_dial_errors() {
        assert_eq!(
            connection_failure(b"ssh: connect to host example port 22: Connection refused\r\n"),
            Some("connection refused")
        );
        for diagnostic in [
            "",
            "Permission denied",
            "Connection reset by peer",
            "Authenticated to example\nssh: connect to host example port 22: Connection refused",
            "ssh: connect to host example port 22: unexpected error",
        ] {
            assert_eq!(connection_failure(diagnostic.as_bytes()), None);
        }
    }

    #[test]
    fn ssh_routes_accept_legacy_and_ordered_endpoints() {
        for value in ["'wired'", "['wired', 'wifi', 'tail']"] {
            let machine: Machine = toml::from_str(&format!("name='desk'\nssh={value}")).unwrap();
            validate(&[machine]).unwrap();
        }
    }

    #[test]
    fn ssh_routes_reject_empty_and_duplicate_endpoints() {
        for value in ["''", "[]", "['a', '']", "['a', 'a']"] {
            let machine: Machine = toml::from_str(&format!("name='desk'\nssh={value}")).unwrap();
            let error = validate(&[machine]).unwrap_err();
            assert!(error.to_string().contains("SSH route"), "{value}: {error}");
        }
    }

    #[test]
    fn ssh_routes_reject_overlapping_machine_aliases() {
        let config: Config = toml::from_str(
            "[[machine]]\nname='one'\nssh=['wired','wifi']\n[[machine]]\nname='two'\nssh='wifi'",
        )
        .unwrap();
        assert!(validate(&config.machine).is_err());
    }

    fn proposal(version: u8) -> Proposal {
        Proposal {
            version,
            request: "req-1".into(),
            origin: "east".into(),
            from: "2.3.4.5.6.7".into(),
            destination: "west".into(),
            to: "2.3.4.5.6.8".into(),
            title: "build the parser".into(),
            note: "handed over".into(),
            stage: "build".into(),
        }
    }
    #[test]
    fn a_stored_transfer_is_checked_against_its_own_version() {
        // #62: after a PROTOCOL bump a record written under an older version must still read,
        // or every journal command fails; the wire still takes the current version only.
        let next = PROTOCOL.checked_add(1).expect("room for a bump");
        let old = proposal(PROTOCOL);
        assert!(old.check(next, Gate::Stored).is_ok());
        assert!(old.check(next, Gate::Wire).is_err());
        assert!(old.check(PROTOCOL, Gate::Wire).is_ok());
        assert!(
            proposal(next).check(PROTOCOL, Gate::Wire).is_err(),
            "no newer version on the wire"
        );
        assert!(proposal(0).check(next, Gate::Stored).is_err());
        let newer = proposal(next)
            .check(PROTOCOL, Gate::Stored)
            .unwrap_err()
            .to_string();
        assert!(newer.contains("newer KOVAN"), "{newer}");
        let mut bad = proposal(PROTOCOL);
        bad.stage = "ship".into();
        assert!(
            bad.check(next, Gate::Stored).is_err(),
            "fields are still checked"
        );
        assert!(proposal(PROTOCOL).validate_stored_at(PROTOCOL).is_ok());
        assert!(proposal(PROTOCOL).validate().is_ok());
    }
    #[test]
    fn only_recognised_terminals_are_published_as_shell() {
        use super::super::Kind;
        assert_eq!(remote_state(Kind::Terminal, "unknown".into()), "shell");
        assert_eq!(remote_state(Kind::Unknown, "unknown".into()), "unknown");
        assert_eq!(remote_state(Kind::Agent, "unknown".into()), "unknown");
        assert_eq!(remote_state(Kind::Terminal, "down".into()), "down");
    }
    #[test]
    fn endpoints_and_pins_are_explicit() {
        let mut host = Machine {
            colony: None,
            name: "east".into(),
            ssh: Some("build-box".into()),
            program: None,
            socket: None,
            server: None,
            input: false,
            operator: false,
        };
        assert!(validate(std::slice::from_ref(&host)).is_ok());
        assert!(validate(&[host.clone(), host.clone()]).is_err());
        for raw in [
            "0.1.2.3.4.5",
            "12.2.1.1.1.3;",
            "1.1.1.1.1.-4",
            "01.1.1.2.3.4",
            "1.2.3",
        ] {
            assert!(Pin::parse(raw).is_err());
        }
        assert!(host
            .command(
                "machine-join",
                Some(&Pin::parse("2.3.4.5.6.7").unwrap()),
                true
            )
            .is_err());
        host.input = true;
        let cmd = host
            .command(
                "machine-join",
                Some(&Pin::parse("2.3.4.5.6.7").unwrap()),
                true,
            )
            .unwrap();
        let args = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(args.ends_with(&[
            "--",
            "build-box",
            "kovan",
            "-L",
            "kovan",
            "machine-join",
            "2.3.4.5.6.7",
            "--interactive"
        ]));
    }

    #[test]
    fn a_failed_exchange_keeps_its_reason_class() {
        // #148: every non-zero exit was the same opaque error.
        let quick = Duration::from_secs(1);
        let slow = Duration::from_secs(4);
        assert_eq!(
            fault(true, Some(255), quick),
            io::ErrorKind::ConnectionRefused
        );
        assert_eq!(fault(true, Some(255), slow), io::ErrorKind::TimedOut);
        assert_eq!(fault(true, Some(127), quick), io::ErrorKind::NotFound);
        assert_eq!(fault(true, Some(1), quick), io::ErrorKind::Other);
        assert_eq!(fault(true, None, slow), io::ErrorKind::Other);
        assert_eq!(fault(false, Some(255), slow), io::ErrorKind::Other);
    }
    #[test]
    fn a_label_only_grant_names_rows_and_never_grants_input() {
        // #147: `keyboard = false` may label inventory; joining stays refused.
        let socket = "/tmp/kovan-desk/default";
        let text = format!(
            "socket = \"{socket}\"\nkeyboard = false\nsessions = [\"kovan\"]\n\
             [[group]]\nsession = \"kovan\"\nname = \"Design\"\n"
        );
        let grant = || toml::from_str::<Operator>(&text).unwrap();
        // `operator-inventory` path.
        let labels = grant().checked(false).unwrap();
        assert!(labels.lists(socket, "kovan"));
        assert!(!labels.lists(socket, "other"));
        assert_eq!(labels.team("kovan", "any"), Some(clean("Design")));
        // `machine-join --operator` path: `load()` then `permits()`.
        assert!(grant().checked(true).is_err());
        assert!(!labels.permits(socket, "kovan"));
        // A monitor-only route may ask for the labelled inventory, never for a join.
        let host = Machine {
            name: "east".into(),
            ssh: Some("build-box".into()),
            program: None,
            socket: None,
            server: None,
            input: false,
            operator: true,
            colony: None,
        };
        assert!(validate(std::slice::from_ref(&host)).is_ok());
        let pin = Pin::parse("2.3.4.5.6.7").unwrap();
        assert!(host.command("machine-join", Some(&pin), true).is_err());
    }
    #[test]
    fn a_refusal_keeps_its_reason_code() {
        // #59: every transfer refusal was the bare line "refused".
        let plain = io::Error::new(io::ErrorKind::InvalidInput, "destination already assigned");
        assert_eq!(reason(&plain), None);
        let busy = refuse("busy", plain);
        assert_eq!(reason(&busy), Some("busy"));
        assert_eq!(busy.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(busy.to_string(), "destination already assigned");
        // An operating system error of a similar kind carries no code.
        let os = io::Error::from(io::ErrorKind::AlreadyExists);
        assert_eq!(reason(&os), None);
        assert_eq!(refusal(b"refused conflict\n"), Some("conflict"));
        assert_eq!(refusal(b"refused busy\n"), Some("busy"));
        assert_eq!(refusal(b"refused unavailable\n"), Some("unavailable"));
        // An older destination sends no code, a newer one may send another: unknown.
        assert_eq!(refusal(b"refused\n"), Some("refused"));
        assert_eq!(refusal(b"refused later\n"), Some("refused"));
        assert_eq!(refusal(b"refusedX\n"), None);
        assert_eq!(refusal(b"{\"request\":\"r\"}\n"), None);
    }
    #[test]
    fn operator_rows_follow_the_grant_group_order() {
        // #145: tmux reports sessions by name; the grant lists beta before alpha.
        let grant: Operator = toml::from_str(concat!(
            "socket = \"/tmp/kovan-test.sock\"\n",
            "keyboard = true\n",
            "sessions = [\"alpha\", \"beta\", \"gamma\"]\n",
            "[[group]]\nsession = \"beta\"\nname = \"Beta\"\n",
            "[[group]]\nsession = \"alpha\"\nname = \"Alpha\"\n",
        ))
        .unwrap();
        let row = |session: &str, pane: u32| Row {
            work_mode: None,
            team: None,
            jobs: None,
            session: session.into(),
            name: String::new(),
            state: "idle".into(),
            permission: false,
            task: String::new(),
            pin: Pin {
                server: 2,
                started: 3,
                session: 4,
                window: 5,
                pane,
                pid: 7,
            },
            active: false,
            target: String::new(),
            available: true,
            source: String::new(),
            safe_idle: false,
            window: "main".into(),
            viewport: None,
        };
        let mut rows = vec![
            row("alpha", 1),
            row("beta", 2),
            row("beta", 3),
            row("gamma", 4),
        ];
        grant.arrange(&mut rows);
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.session.as_str(), r.pin.pane))
            .collect();
        assert_eq!(seen, [("beta", 2), ("beta", 3), ("alpha", 1), ("gamma", 4)]);
    }
}
