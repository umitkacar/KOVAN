//! A private tmux layout keeps the rail stationary. The real source client
//! owns its own PTY. No agent is reparented and no keys are replayed.
use super::{pretty, read, valid_id, Groups, Mux};
use crate::rail::{self, Item};
use std::{
    env,
    io::{self, IsTerminal},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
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
    lock_server(&server)
}

/// The same lock for a view that has no client or target (desk --monitor): the server pid is
/// read from list-sessions, which works without a client.
fn server_lock(mux: &Mux) -> io::Result<std::fs::File> {
    let rows = mux.query(&["-N", "list-sessions", "-F", "#{pid}"])?;
    lock_server(rows.lines().next().unwrap_or_default())
}

fn lock_server(server: &str) -> io::Result<std::fs::File> {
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
fn lock_desk_dir(root: &std::path::Path, pid: u32) -> io::Result<std::fs::File> {
    let dir = root.join("kovan").join(format!("desk-{pid}"));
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
        let state =
            self.outside
                .query(&["list-panes", "-F", "#{pane_id} #{pane_tty} #{pane_pid}"])?;
        if !state
            .lines()
            .any(|row| row == format!("{} {} {}", self.right, self.tty, self.pid))
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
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
            "#{pane_current_path}",
        ])?;
        let created = super::super::launch::pane(&self.inside, &dest, agent, folder.trim())?;
        self.activate(&created)
    }
    fn snapshot(&self, groups: &Groups) -> io::Result<Vec<Item>> {
        let (sid, pane) = self.check()?;
        snapshot(&self.inside, groups, &sid, &pane)
    }
}

pub(crate) fn monitor(mux: Mux, file: &str) -> io::Result<()> {
    // The same one-view-per-server lock as the ordinary desk (#34), held for the whole loop.
    let _lock = server_lock(&mux)?;
    let config = Groups::load(file)?;
    rail::monitor(move || snapshot(&mux, &config, "", ""))
}

fn snapshot(source: &Mux, groups: &Groups, sid: &str, pane: &str) -> io::Result<Vec<Item>> {
    Ok(items(groups.arrange(read(&source.socket)?), sid, pane))
}

pub(super) fn items(spaces: super::Snapshot, sid: &str, pane: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for s in spaces {
        if s.unavailable {
            out.push(Item {
                jobs: None,
                label: "Unavailable".into(),
                active: false,
                state: "error".into(),
                key: String::new(),
                group: s.name.clone(),
            });
            continue;
        }
        for p in s.panes {
            let label = pretty(&p);
            let active = s.sid == sid && p.id == pane;
            let state = if p.agent.is_none() && p.state == "unknown" {
                "shell".into()
            } else {
                super::activity::label(&p.state, p.activity.work_mode).to_owned()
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
            worker.snapshot(&config)
        },
        |key| conn.activate(key),
        false,
        vec![],
        None,
        agents,
        |key, agent| conn.start(key, agent),
    );
    if conn.check().is_ok() {
        let _ = conn.outside.query(&["detach-client", "-s", "desk"]);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            err.to_string(),
            "A KOVAN desk is already open for this server"
        );
        // Another server has its own lock; releasing the first frees it again.
        let _other = lock_desk_dir(&root, 4243).unwrap();
        drop(first);
        let _again = lock_desk_dir(&root, 4242).unwrap();
        assert!(lock_server("not-a-pid").is_err());
    }
}
