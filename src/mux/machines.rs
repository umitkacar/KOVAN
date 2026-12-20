//! Explicit endpoints only. All inventory and handoff traffic is bounded JSON.
//! Interactive terminals always own a separate PTY.
mod desk;
mod flow;
mod roster;
use super::{inbox::clean, journal, lifecycle, parse_rows, session_name, Mux};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

const LIMIT: u64 = 4 * 1024 * 1024;
/// Transfer protocol. A bump must keep older journal records reading: Proposal::check(Gate::Stored)
/// accepts 1..=PROTOCOL, but serde and the field rules still apply to old rows, so a bump that adds a
/// required field or tightens a rule needs a migration of stored records (#62 follow-up).
pub(super) const PROTOCOL: u8 = 1;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    machine: Vec<Machine>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Machine {
    name: String,
    // Display metadata only. SSH and keyboard permissions are independent.
    colony: Option<Colony>,
    #[serde(default)]
    ssh: Option<String>,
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

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Colony {
    Ours,
    Outside,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Operator {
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

impl Operator {
    /// Input authorization (`machine-join --operator`): requires `keyboard = true`.
    fn load() -> io::Result<Self> {
        Self::read()?.checked(true)
    }
    /// Inventory only: a `keyboard = false` grant may still name sessions and teams.
    fn load_labels() -> io::Result<Self> {
        Self::read()?.checked(false)
    }
    fn read() -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let exe = env::current_exe()?;
        let prefix = exe
            .parent()
            .filter(|d| d.ends_with("bin"))
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("Install the operator endpoint first"))?;
        let file = prefix.join("lib/kovan/machine-operator.toml");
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
    /// Inventory scope only: which rows a grant names. Input stays behind `permits`.
    fn lists(&self, socket: &str, session: &str) -> bool {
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
        if !names.insert(m.name.to_ascii_lowercase())
            || !routes.insert((&m.ssh, &m.socket, m.server()))
            || m.ssh
                .as_ref()
                .is_some_and(|host| !crate::extras::host_name(host))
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
struct Pin {
    server: u32,
    started: u64,
    session: u32,
    window: u32,
    pane: u32,
    pid: u32,
}
impl Pin {
    fn encode(&self) -> String {
        format!(
            "{}.{}.{}.{}.{}.{}",
            self.server, self.started, self.session, self.window, self.pane, self.pid
        )
    }
    fn parse(raw: &str) -> io::Result<Self> {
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
    fn dest(&self) -> String {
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
        "#{{pid}} #{{start_time}} #{{window_width}} #{{window_height}} #{{status}} #{{s/[\x01-\x1f\x7f]/ /:session_name}}\x1f{}",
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

impl Machine {
    fn server(&self) -> &str {
        self.server.as_deref().unwrap_or("kovan")
    }
    fn command(&self, verb: &str, pin: Option<&Pin>, tty: bool) -> io::Result<Command> {
        let mut cmd = if let Some(host) = &self.ssh {
            let mut c = Command::new("ssh");
            if let Some(config) = env::var_os("KOVAN_SSH_CONFIG") {
                let path = Path::new(&config);
                if !path.is_absolute() || !path.is_file() || config.to_string_lossy().contains(';')
                {
                    return Err(io::Error::other("expected an absolute SSH config path"));
                }
                c.arg("-F").arg(config);
            }
            // Only fixed words, validated server names and numeric pins go
            // through the remote command line. Operator text travels on stdin.
            c.args([
                if tty { "-tt" } else { "-T" },
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=4",
                "-o",
                "ServerAliveInterval=5",
                "-o",
                "ServerAliveCountMax=2",
                "--",
                host,
                self.program.as_deref().unwrap_or("kovan"),
            ]);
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
        exchange(self.command(verb, pin, false)?, input)
    }
    fn snapshot(&self) -> io::Result<Vec<Row>> {
        let data = self.request(
            if self.operator {
                "operator-inventory"
            } else {
                "machine-inventory"
            },
            None,
            None,
        )?;
        let mut snap: Inventory =
            serde_json::from_slice(&data).map_err(|_| io::Error::other("invalid inventory"))?;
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
    online: bool,
    panes: Vec<Row>,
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
                    online: result.is_ok(),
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
            println!(
                "{} · {}",
                host.machine,
                if host.online { "online" } else { "unavailable" }
            );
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
pub(super) fn run(mux: &Mux, op: &str, args: &[&str]) -> io::Result<()> {
    match (op, args) {
        ("flow", args) => flow::run(mux, args),
        ("machine-flow", []) => flow::receive(mux),
        ("machines", ["--help" | "-h"]) => {
            println!(
                "kovan machines FILE [--json]   Show configured endpoints and pane identities"
            );
            Ok(())
        }
        ("machines", [file]) => list(file, false),
        ("machines", [file, "--json"]) => list(file, true),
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
        ("machine-join", [encoded, mode @ ("--interactive" | "--operator")]) => {
            let p = Pin::parse(encoded)?;
            check_target(mux, &p)?;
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
                check_target(mux, &p)?;
            } else if super::home::desk::managed(&socket) {
                return Err(io::Error::other("managed machine is monitor only"));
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
            "pending" | "assigning" | "accepted" | "cancelled" | "restored"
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
/// A refusal with a stable reason code (#59): "conflict", "busy" or "unavailable". The code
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
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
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
/// caller can name it (#148). Stderr is discarded, so only the exit status and
/// the elapsed time are known: ssh reports its own failures as 255, after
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

fn exchange(mut command: Command, input: Option<Vec<u8>>) -> io::Result<Vec<u8>> {
    let ssh = command.get_program() == "ssh";
    let started = std::time::Instant::now();
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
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
    let status = match child.wait_timeout(Duration::from_secs(7)) {
        Ok(Some(s)) => s,
        other => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(other
                .err()
                .unwrap_or_else(|| io::ErrorKind::TimedOut.into()));
        }
    };
    if !status.success() {
        return Err(io::Error::new(
            fault(ssh, status.code(), started.elapsed()),
            "endpoint unavailable or request refused",
        ));
    }
    if let Some(handle) = writer {
        handle
            .join()
            .map_err(|_| io::Error::other("request writer stopped"))??;
    }
    let bytes = drain
        .join()
        .map_err(|_| io::Error::other("response reader stopped"))??;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other("oversized machine response"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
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
             [[group]]\nsession = \"kovan\"\nname = \"Deneb\"\n"
        );
        let grant = || toml::from_str::<Operator>(&text).unwrap();
        // `operator-inventory` path.
        let labels = grant().checked(false).unwrap();
        assert!(labels.lists(socket, "kovan"));
        assert!(!labels.lists(socket, "other"));
        assert_eq!(labels.team("kovan", "any"), Some(clean("Deneb")));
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
        // #145: tmux reports sessions by name; the grant lists hpz before a2cc.
        let grant: Operator = toml::from_str(concat!(
            "socket = \"/tmp/kovan-test.sock\"\n",
            "keyboard = true\n",
            "sessions = [\"a2cc\", \"hpz\", \"mt\"]\n",
            "[[group]]\nsession = \"hpz\"\nname = \"Vega\"\n",
            "[[group]]\nsession = \"a2cc\"\nname = \"A2CC\"\n",
        ))
        .unwrap();
        let row = |session: &str, pane: u32| Row {
            work_mode: None,
            team: None,
            jobs: None,
            session: session.into(),
            name: String::new(),
            state: "idle".into(),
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
        let mut rows = vec![row("a2cc", 1), row("hpz", 2), row("hpz", 3), row("mt", 4)];
        grant.arrange(&mut rows);
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.session.as_str(), r.pin.pane))
            .collect();
        assert_eq!(seen, [("hpz", 2), ("hpz", 3), ("a2cc", 1), ("mt", 4)]);
    }
}
