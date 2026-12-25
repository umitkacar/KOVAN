//! A private tmux layout keeps the rail stationary. The real source client
//! owns its own PTY. No agent is reparented and no keys are replayed.
use super::{pretty, read, valid_id, Groups, Mux};
use crate::i18n::{Lang, Msg};
use crate::mux::DirLock;
use crate::rail::{self, Item};
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

/// A launcher recognises an open desk by this window-title prefix. Keep it
/// stable: the pane shown on the right is only ever appended after it.
const TITLE: &str = "KOVAN • Desk";

/// Why the desk does not open, in the language of the person: Home shows it.
fn closed(why: Msg) -> io::Error {
    io::Error::other(why.text(Lang::from_env()))
}
const TITLE_PART: usize = 40;

/// A launcher that names its windows differently passes its own stable prefix.
fn title_prefix() -> String {
    let named = env::var("KOVAN_DESK_TITLE").unwrap_or_default();
    Some(title_part(&named))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| TITLE.into())
}

/// Printable text only, single spaced and bounded. A title is never allowed
/// to carry a pane's escape codes, direction overrides or a tmux separator.
fn title_part(text: &str) -> String {
    let printable: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !super::super::invisible_format(*c))
        .collect();
    let words = printable.split(' ').filter(|word| !word.is_empty());
    let mut part = words.collect::<Vec<_>>().join(" ");
    if part.chars().count() > TITLE_PART {
        part = part.chars().take(TITLE_PART - 1).collect();
        part = format!("{}…", part.trim_end());
    }
    // tmux reads a trailing semicolon in an argument as a command separator.
    part.trim_end_matches([';', ' ']).to_owned()
}

/// How long a title the server refused waits before it is tried again.
const TITLE_RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the desk should write `current` now: it differs from what is
/// shown, and it is not a title refused less than `TITLE_RETRY` ago (#139 review D4).
fn title_due(
    current: &str,
    shown: &str,
    refused: Option<&(String, std::time::Instant)>,
    now: std::time::Instant,
) -> bool {
    current != shown
        && !refused.is_some_and(|(title, at)| {
            title == current && now.saturating_duration_since(*at) < TITLE_RETRY
        })
}

/// The window title for the pane this desk shows: the row that carries the
/// active marker, which the rail derives from the validated source client.
fn title(prefix: &str, items: &[Item]) -> String {
    let Some(shown) = items
        .iter()
        .find(|item| item.active && !item.key.is_empty())
    else {
        return prefix.into();
    };
    let parts = [title_part(&shown.group), title_part(&shown.label)];
    let pane = parts
        .iter()
        .filter(|part| !part.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" / ");
    if pane.is_empty() {
        prefix.into()
    } else {
        format!("{prefix} — {pane}")
    }
}

fn path(mux: &Mux, sid: &str, id: &str) -> io::Result<String> {
    let raw = mux.session_rows()?;
    let p = super::super::parse_inventory(&raw)?
        .into_iter()
        .find(|p| p.session == sid && p.id == id)
        .ok_or_else(|| closed(Msg::DeskMoved))?;
    if p.dead {
        return Err(closed(Msg::DeskExited));
    }
    if p.in_mode {
        return Err(closed(Msg::DeskCopyMode));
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
    let meta =
        std::fs::symlink_metadata(&file).map_err(|e| crate::mux::machines::name_grant(e, &file))?;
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

fn desk_lock(mux: &Mux, target: &str) -> io::Result<DirLock> {
    let server = mux.query(&["-N", "display-message", "-p", "-t", target, "#{pid}"])?;
    lock_server(&server)
}

/// The same lock for a view that has no client or target (desk --monitor): the server pid is
/// read from list-sessions, which works without a client.
fn server_lock(mux: &Mux) -> io::Result<DirLock> {
    let rows = mux.query(&["-N", "list-sessions", "-F", "#{pid}"])?;
    lock_server(rows.lines().next().unwrap_or_default())
}

fn lock_server(server: &str) -> io::Result<DirLock> {
    let pid = server
        .trim()
        .parse::<u32>()
        .map_err(|_| io::Error::other("Missing server identity"))?;
    let root = env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .ok_or_else(|| io::Error::other("Missing runtime directory"))?;
    lock_desk_dir(&root, pid)
}

/// One desk or monitor per tmux server: a flock on <root>/kovan/desk-<pid>.
fn lock_desk_dir(root: &std::path::Path, pid: u32) -> io::Result<DirLock> {
    let dir = root.join("kovan").join(format!("desk-{pid}"));
    std::fs::create_dir_all(&dir)?;
    if !std::fs::symlink_metadata(&dir)?.is_dir() {
        return Err(io::Error::other("Invalid desk directory"));
    }
    let lock = std::fs::File::open(dir)?;
    lock.try_lock().map_err(|_| closed(Msg::DeskOpen))?;
    Ok(DirLock(lock))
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
        .ok_or_else(|| closed(Msg::DeskNoPane))?;
    // Without a name tmux means the session that was used last. That can be another one by the next question.
    let chosen = Mux {
        anchor: Some(format!("{}:", selected.session)),
        ..target.clone()
    };
    launch(&chosen, selected.session, selected.id, groups, mode)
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
        return rail::monitor(move || snapshot(&standalone, &config, &sid, &id));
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
        return Err(closed(Msg::DeskNarrow));
    }
    let width = usize::from(w / 3).clamp(21, 38).to_string();
    let prefix = title_prefix();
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
        "@kovan-title",
        &prefix,
        ";",
        // Never the pane's own title: only the sanitised text the rail writes.
        "set-option",
        "set-titles-string",
        "#{@kovan-title}",
        ";",
        "set-option",
        "set-titles",
        "on",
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
        // By number: the rail is 0 and the terminal 1. -L and -R wrap around at the edge, so a second F9 led to the
        // agent, and in a zoomed window {left} is the zoomed pane itself.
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
    ]);
    if mode == Mode::Operator {
        // Never put initial keystrokes into another person's existing draft.
        display.args([";", "select-pane", "-L"]);
    }
    // Save the terminal's own title and put it back when the desk closes, so a
    // finished desk is not mistaken for an open one. Unsupported terminals ignore both.
    let restore = |code: &[u8]| {
        let mut tty = io::stdout();
        let _ = tty.write_all(code).and_then(|()| tty.flush());
    };
    restore(b"\x1b[22;2t");
    let result = display.status();
    restore(b"\x1b[23;2t");
    let result = result?;
    if !result.success() {
        return Err(closed(Msg::DeskClosed));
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
    /// Whether the terminal beside the rail is the one that this desk opened. It asks the desk's own server alone.
    fn terminal(&self) -> io::Result<()> {
        let state =
            self.outside
                .query(&["list-panes", "-F", "#{pane_id} #{pane_tty} #{pane_pid}"])?;
        if !state
            .lines()
            .any(|row| row == format!("{} {} {}", self.right, self.tty, self.pid))
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
    fn check(&self) -> io::Result<(String, String)> {
        self.terminal()?;
        let clients = self.inside.query(&[
            "-N",
            "list-clients",
            "-F",
            "#{client_tty} #{client_pid} #{session_id} #{pane_id}",
        ])?;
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
    /// #37: start `agent` in a new pane beside the selected one, in that pane's folder, then show
    /// it on the terminal side. Only `launch::pane` creates anything.
    fn start(&self, key: &str, agent: &str) -> io::Result<()> {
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
        let folder = self.inside.query(&[
            "-N",
            "display-message",
            "-p",
            "-t",
            &dest,
            // As it is, also with a blank at its end. A line end would get lost on the way, so such a name is refused by its sign.
            "#{s/[\x01-\x1f]+/\x7f/:pane_current_path}",
        ])?;
        let created = super::super::launch::pane(&self.inside, &dest, agent, &folder)?;
        self.activate(&created)
    }
    /// `shown` is the pane that the terminal showed when its server last answered.
    fn snapshot(&self, groups: &Groups, shown: &mut (String, String)) -> io::Result<Vec<Item>> {
        match self.check() {
            Ok(active) => *shown = active,
            // The server stands still or is slow. The reading behind this keeps its rows and calls them stale.
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
            Err(e) => return Err(e),
        }
        snapshot(&self.inside, groups, &shown.0, &shown.1)
    }
}

pub(crate) fn monitor(mux: Mux, file: &str) -> io::Result<()> {
    // The same one-view-per-server lock as the ordinary desk (#34), held for the whole loop.
    let _lock = server_lock(&mux)?;
    let config = Groups::load(file)?;
    rail::monitor(move || snapshot(&mux, &config, "", ""))
}

fn snapshot(source: &Mux, groups: &Groups, sid: &str, pane: &str) -> io::Result<Vec<Item>> {
    Ok(items(groups.arrange(read(&source.socket)?.0), sid, pane))
}

pub(super) fn items(spaces: super::Snapshot, sid: &str, pane: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for s in spaces {
        if s.unavailable {
            out.push(Item {
                jobs: None,
                label: Msg::Unavailable.text(Lang::from_env()).trim_start().into(),
                active: false,
                state: "error".into(),
                permission: false,
                key: String::new(),
                group: s.name.clone(),
            });
            continue;
        }
        for p in s.panes {
            let label = pretty(&p);
            let active = s.sid == sid && p.id == pane;
            let state = if s.stale {
                // #11: the last good read of a session that missed this scan's budget.
                "stale".into()
            } else if p.agent.is_none() && p.state == "unknown" {
                "shell".into()
            } else {
                super::activity::label(&p.state, p.activity.work_mode).to_owned()
            };
            let mut item = Item {
                jobs: None,
                label,
                active,
                state,
                permission: crate::i18n::is_permission(&p.state, &p.detail),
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
    // #37: the agent picker follows the existing launch rule (launch::check_server): new panes
    // only on an unmanaged server. A monitor never reaches this function; an operator desk on a
    // managed socket gets an empty list, so the key does nothing there.
    let agents = if managed(source) || env::var_os("KOVAN_OBSERVER").is_some() {
        Vec::new()
    } else {
        super::super::launch::agents()
    };
    let worker = conn.clone();
    // A newly maximized terminal can report the pre-maximize width at launch.
    // Resize only our own display pane, once per change of the outer window.
    let mut previous_width = 0;
    let prefix = title_prefix();
    let mut shown = prefix.clone();
    // A title the server refused is tried again only after a pause, not on
    // every tick; a different title is tried at once (#139 review D4).
    let mut refused: Option<(String, std::time::Instant)> = None;
    let mut active = Default::default();
    let result = rail::run_with_agents(
        move || {
            let pane = worker
                .outside
                .anchor
                .as_deref()
                .ok_or_else(|| io::Error::other("Missing rail"))?;
            let dimensions = worker.outside.query(&[
                "display-message",
                "-p",
                "-t",
                pane,
                "#{window_width} #{pane_width}",
            ])?;
            if let Some((full, current)) = dimensions.split_once(' ') {
                if let (Ok(full), Ok(current)) = (full.parse::<usize>(), current.parse::<usize>()) {
                    if full >= 60 && full != previous_width {
                        let target = (full / 3).clamp(21, 38);
                        if current != target {
                            worker.outside.query(&[
                                "resize-pane",
                                "-t",
                                pane,
                                "-x",
                                &target.to_string(),
                            ])?;
                        }
                        previous_width = full;
                    }
                }
            }
            let items = worker.snapshot(&config, &mut active)?;
            // The title names the pane on the right, whoever switched it (#32).
            let current = title(&prefix, &items);
            if title_due(
                &current,
                &shown,
                refused.as_ref(),
                std::time::Instant::now(),
            ) {
                // `=desk:` is the exact session, never a prefix match (#139 review D5).
                let name = ["set-option", "-t", "=desk:", "@kovan-title", &current];
                if worker.outside.query(&name).is_ok() {
                    shown = current;
                    refused = None;
                } else {
                    refused = Some((current, std::time::Instant::now()));
                }
            }
            Ok(items)
        },
        |key| conn.activate(key),
        false,
        vec![],
        None,
        agents,
        |key, agent| conn.start(key, agent),
    );
    // Not a word to the other server: one that stands still would keep this desk open. The desk's own server may be
    // late. Only when another terminal has come beside the rail does the window belong to somebody else.
    let replaced = |e: io::Error| e.kind() == io::ErrorKind::Interrupted;
    if !conn.terminal().is_err_and(replaced) {
        let _ = conn.outside.query(&["detach-client", "-s", "=desk"]);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_refused_title_waits_before_it_is_tried_again() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        assert!(!super::title_due("a", "a", None, t0));
        assert!(super::title_due("b", "a", None, t0));
        let refused = ("b".to_owned(), t0);
        assert!(!super::title_due(
            "b",
            "a",
            Some(&refused),
            t0 + Duration::from_secs(1)
        ));
        assert!(super::title_due(
            "c",
            "a",
            Some(&refused),
            t0 + Duration::from_secs(1)
        ));
        assert!(super::title_due(
            "b",
            "a",
            Some(&refused),
            t0 + super::TITLE_RETRY
        ));
    }

    use super::*;

    fn item(group: &str, label: &str, active: bool) -> Item {
        Item {
            jobs: None,
            key: "$1/%1".into(),
            group: group.into(),
            label: label.into(),
            state: "idle".into(),
            permission: false,
            active,
        }
    }

    #[test]
    fn title_names_the_shown_pane_after_a_stable_prefix() {
        let mut items = vec![
            item("studio", "first", true),
            item("other", "second", false),
        ];
        assert_eq!(title(TITLE, &items), "KOVAN • Desk — studio / first");
        items[0].active = false;
        items[1].active = true;
        assert_eq!(title(TITLE, &items), "KOVAN • Desk — other / second");
        // Nothing validated to show: the stable identity alone.
        items[1].active = false;
        assert_eq!(title(TITLE, &items), TITLE);
        assert_eq!(title(TITLE, &[]), TITLE);
        // An unavailable workspace has no key and is never a shown pane.
        items[1].active = true;
        items[1].key.clear();
        assert_eq!(title(TITLE, &items), TITLE);
        assert_eq!(
            title(TITLE, &[item("", "solo", true)]),
            "KOVAN • Desk — solo"
        );
        assert_eq!(title(TITLE, &[item("\x1b\u{7}", "\u{202e}", true)]), TITLE);
        // A launcher's own prefix is kept in front in the same way.
        items[1].key = "$2/%2".into();
        assert_eq!(
            title("KOVAN • Operator", &items),
            "KOVAN • Operator — other / second"
        );
    }

    #[test]
    fn title_text_is_printable_single_spaced_and_bounded() {
        let hostile = "a\x1b]2;owned\u{7}\u{9b}31m\r\n\tb\u{202e}c\u{200b}d";
        assert_eq!(title_part(hostile), "a]2;owned31m bcd");
        assert_eq!(title_part("  wide \u{a0} gap  "), "wide gap");
        assert_eq!(title_part("kill-server;"), "kill-server");
        assert_eq!(
            title_part("#{pane_title} %H #[fg=red]"),
            "#{pane_title} %H #[fg=red]"
        );
        let long = title_part(&"é".repeat(200));
        assert_eq!(long.chars().count(), TITLE_PART);
        assert!(long.ends_with('…'));
        for label in [hostile, "x;", &"long ".repeat(60)] {
            let text = title(TITLE, &[item("team", label, true)]);
            assert!(text.starts_with("KOVAN • Desk — team / "), "{text}");
            assert!(text.chars().count() <= TITLE.chars().count() + 6 + 2 * TITLE_PART);
            assert!(!text.ends_with(';') && !text.chars().any(char::is_control));
        }
    }

    #[test]
    fn a_second_view_of_the_same_server_is_refused() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = env::temp_dir().join(format!("kovan-desk-lock-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        // #78: the root is removed when the test ends, also after a failed assert.
        struct Root(std::path::PathBuf);
        impl Drop for Root {
            fn drop(&mut self) {
                let removed = std::fs::remove_dir_all(&self.0);
                if !std::thread::panicking() {
                    assert!(
                        removed.is_ok() || !self.0.exists(),
                        "test root left: {removed:?}"
                    );
                }
            }
        }
        let _teardown = Root(root.clone());
        let first = lock_desk_dir(&root, 4242).unwrap();
        let err = lock_desk_dir(&root, 4242).unwrap_err();
        assert_eq!(err.to_string(), closed(Msg::DeskOpen).to_string());
        // Another server has its own lock; releasing the first frees it again.
        let _other = lock_desk_dir(&root, 4243).unwrap();
        // A child between fork and exec still has a descriptor for the same open file.
        let _inherited = first.try_clone().unwrap();
        drop(first);
        let _again = lock_desk_dir(&root, 4242).unwrap();
        assert!(lock_server("not-a-pid").is_err());
    }
}
