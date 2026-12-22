//! One-shot reports stay in the caller's pane; the offline demo uses its own socket.
use super::{valid_id, Mux};
use std::{
    env, io,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const EXAMPLES: [(&str, &str); 3] = [
    ("design-system", "claude"),
    ("api-tests", "codex"),
    ("release-notes", "gemini"),
];

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// When report itself is the foreground job of an interactive shell, bind
// to the pane shell that regains the terminal as the short-lived CLI exits.
#[cfg(target_os = "linux")]
fn subject(pane: u32) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let (pid, started) = crate::detect::launcher::subject(pane)?;
    let (pid, started) = if pid == std::process::id() && pid != pane {
        (pane, super::wait::start_ticks(pane)?)
    } else {
        (pid, started)
    };
    // An exec can change the program without changing its PID or start time.
    let image = std::fs::metadata(format!("/proc/{pid}/exe")).ok()?;
    Some(format!(
        "{pane}:{pid}:{started}:{}:{}",
        image.dev(),
        image.ino()
    ))
}

#[cfg(not(target_os = "linux"))]
fn subject(pane: u32) -> Option<String> {
    // No Linux start ticks here. Use the foreground process group in
    // addition to the pane PID so a shell's next job cannot inherit it.
    let output = std::process::Command::new("/bin/ps")
        .args(["-p", &pane.to_string(), "-o", "tpgid="])
        .output()
        .ok()?;
    let group = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    if !output.status.success() || group == 0 {
        return None;
    }
    let group = if group == std::process::id() {
        pane
    } else {
        group
    };
    Some(format!("{pane}:{group}"))
}

pub(super) fn current_report<'a>(record: &'a str, binding: &str, pane: u32) -> &'a str {
    // Older writers stored only the three-field report.
    if binding.is_empty() || record.is_empty() {
        return record;
    }
    match binding.split_once('/') {
        Some((owner, value)) if value == record && subject(pane).as_deref() == Some(owner) => {
            record
        }
        _ => "",
    }
}

pub(super) fn fresh(value: &str, at: u64) -> Option<(&str, &str)> {
    let mut parts = value.split('/');
    let time = parts.next()?.parse::<u64>().ok()?;
    let kind = crate::detect::canonical_agent(parts.next()?)?;
    let state = parts.next()?;
    if parts.next().is_some()
        || at.checked_sub(time)? > 30_000
        || !matches!(
            state,
            "working" | "blocked" | "idle" | "done" | "waiting" | "paused"
        )
    {
        return None;
    }
    Some((kind, state))
}

impl Mux {
    pub(super) fn check_demo(&self, session: &str) -> io::Result<()> {
        for _ in 0..40 {
            let names = self.query(&[
                "list-panes",
                "-s",
                "-t",
                &format!("{session}:"),
                "-F",
                "#{window_id} #{@kovan-sample} #{pane_dead} #{@kovan-name}",
            ])?;
            let mut windows = std::collections::HashSet::new();
            if EXAMPLES.iter().all(|(name, _)| {
                names.lines().any(|row| {
                    row.split_once(' ').is_some_and(|(id, rest)| {
                        rest == format!("1 0 {name}") && windows.insert(id)
                    })
                })
            }) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        Err(io::Error::other(
            "demo is incomplete; press q in a remaining example before reopening",
        ))
    }

    fn caller(&self) -> io::Result<&str> {
        self.anchor
            .as_deref()
            .filter(|a| valid_id(a, '%') && self.socket.is_empty() && env::var_os("TMUX").is_some())
            .ok_or_else(|| io::Error::other("run this command in the relevant tmux pane"))
    }
    pub(super) fn report(&self, kind: &str, state: &str) -> io::Result<()> {
        let id = self.caller()?;
        if state == "clear" && kind.is_empty() {
            self.query(&[
                "set-option",
                "-pu",
                "-t",
                id,
                "@kovan-report",
                ";",
                "set-option",
                "-pu",
                "-t",
                id,
                "@kovan-report-owner",
            ])?;
            return Ok(());
        }
        let kind = crate::detect::canonical_agent(kind)
            .ok_or_else(|| io::Error::other("unrecognized agent"))?;
        let time = now();
        let record = format!("{time}/{kind}/{state}");
        if fresh(&record, time).is_none() {
            return Err(io::Error::other(
                "expected working, blocked, done, idle, waiting or paused",
            ));
        }
        let pid = self.query(&["display-message", "-p", "-t", id, "#{pane_pid}"])?;
        let owner = pid
            .parse()
            .ok()
            .and_then(subject)
            .ok_or_else(|| io::Error::other("cannot identify the pane process"))?;
        let binding = format!("{owner}/{record}");
        self.query(&[
            "set-option",
            "-p",
            "-t",
            id,
            "@kovan-report-owner",
            &binding,
            ";",
            "set-option",
            "-p",
            "-t",
            id,
            "@kovan-report",
            &record,
        ])?;
        Ok(())
    }

    fn panel(&self, id: &str) -> io::Result<Option<String>> {
        Ok(self
            .query(&[
                "list-panes",
                "-t",
                id,
                "-F",
                "#{pane_id} #{@kovan-sidebar} #{pane_dead}",
            ])?
            .lines()
            .find_map(|line| {
                let value = line.strip_suffix(" 1 0")?;
                valid_id(value, '%').then(|| value.to_string())
            }))
    }

    pub(super) fn sample(&self, index: usize) -> io::Result<()> {
        let id = self.caller()?;
        let &(label, kind) = EXAMPLES
            .get(index)
            .ok_or_else(|| io::Error::other("invalid example"))?;
        let pid = self.query(&["display-message", "-p", "-t", id, "#{pane_pid}"])?;
        if pid != std::process::id().to_string() {
            return Err(io::Error::other("use kovan demo"));
        }
        self.query(&[
            "set-option",
            "-pt",
            id,
            "@kovan-sample",
            "1",
            ";",
            "set-option",
            "-pt",
            id,
            "@kovan-name",
            label,
            ";",
            "set-option",
            "-pt",
            id,
            "@kovan-agent",
            kind,
        ])?;
        let mut previous = String::new();
        let mut last = 0;
        crate::sample::run(
            index,
            |state| {
                let gate = self.query(&[
                    "display-message",
                    "-p",
                    "-t",
                    id,
                    "#{session_id} #{@kovan-session} #{@kovan-ending}",
                ])?;
                let mut fields = gate.split_whitespace();
                let Some(session) = fields.next().filter(|v| valid_id(v, '$')) else {
                    return Err(io::ErrorKind::Interrupted.into());
                };
                let tag = fields.next();
                if fields.next() == Some("1") {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                if state == "exit-demo" {
                    if tag == Some("demo") {
                        self.query(&["set-option", "-t", session, "@kovan-ending", "1"])?;
                    }
                    return Ok(());
                }
                let time = now();
                if previous != state || time.abs_diff(last) > 15_000 {
                    self.report(kind, state)?;
                    previous = state.to_owned();
                    last = time;
                }
                Ok(())
            },
            || {
                if self.panel(id)?.is_none() {
                    self.open()?;
                }
                if let Some(side) = self.panel(id)? {
                    self.query(&["select-pane", "-t", &side])?;
                }
                Ok(())
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waiting_and_paused_expire_like_other_reports() {
        for state in ["waiting", "paused"] {
            let record = format!("1/codex/{state}");
            assert_eq!(fresh(&record, 30001), Some(("codex", state)));
            assert_eq!(fresh(&record, 30002), None);
        }
    }

    #[test]
    fn expiration_is_explicit() {
        assert_eq!(fresh("1/codex/idle", 30001), Some(("codex", "idle")));
        for bad in [
            "2/unknown/done",
            "1/claude/idle",
            "50000/codex/blocked",
            "123/codex/invalid",
            "12/codex/idle/x",
        ] {
            assert!(fresh(bad, 30002).is_none());
        }
    }
}
