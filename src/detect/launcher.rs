//! Process hints for native Claude and foreground launchers. This is a display hint, never
//! proof of identity. Never read argv, environ, file descriptors or terminals.

fn native_claude(pid: u32, name: &str) -> Option<&'static str> {
    // An arbitrary program named like a version is not sufficient.
    let mut parts = name.split('.');
    for _ in 0..3 {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    if parts.next().is_some() || pid == 0 {
        return None;
    }
    let exe = executable(pid)?;
    (exe.is_absolute() && exe.ends_with(std::path::Path::new("claude/versions").join(name)))
        .then_some("claude")
}

#[cfg(target_os = "linux")]
fn executable(pid: u32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(target_os = "macos")]
fn executable(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the writable buffer lives across this call and its byte length
    // is passed exactly. Use only the returned, bounds-checked path bytes.
    let n = unsafe {
        libc::proc_pidpath(
            pid.try_into().ok()?,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
        )
    };
    let bytes = buf.get(..usize::try_from(n).ok()?)?;
    Some(std::ffi::OsStr::from_bytes(bytes).into())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn executable(_: u32) -> Option<std::path::PathBuf> {
    None
}

pub fn identify(pane_pid: u32, command: &str) -> Option<&'static str> {
    let name = command.rsplit('/').next()?;
    #[cfg(target_os = "linux")]
    if pane_pid != 0 && (linux::supported(name) || linux::shell_executable(pane_pid)) {
        return linux::lookup(pane_pid);
    }
    native_claude(pane_pid, name)
}

/// The process a reading of this pane is about: its number and its start in clock ticks since boot.
/// A shell outlives the agents started from it, so the pane process alone cannot tell two agents
/// apart. This is the agent when it is found, otherwise the leader of the foreground job.
/// None where the system does not say (macOS for now) or the answer is not certain.
pub fn subject(pane_pid: u32) -> Option<(u32, u64)> {
    #[cfg(target_os = "linux")]
    return linux::subject(pane_pid);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pane_pid;
        None
    }
}

/// Whether this process is an agent itself, by its name. Unlike the reading of a pane it needs no
/// terminal: an agent starts the programs of its tools without one.
#[cfg(target_os = "linux")]
pub fn is_agent(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|name| {
        let name = name.trim_end_matches('\n');
        linux::agent(name).is_some() || native_claude(pid, name).is_some()
    })
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{fs, io::Read};

    const MAX_TASKS: usize = 32;
    const MAX_CHILDREN: usize = 32;
    const MAX_BYTES: usize = 4096;
    const MAX_HOPS: usize = 4;
    // Login shells can precede the launcher in separate jobs or in one
    // foreground group. Bound the shell prefix without extending timeout chains.
    const MAX_SHELLS: usize = 12;

    fn node(name: &str) -> bool {
        matches!(name, "node" | "nodejs")
    }

    fn shell(name: &str) -> bool {
        matches!(
            name.strip_prefix('-').unwrap_or(name),
            "bash" | "sh" | "dash" | "zsh"
        )
    }

    // A shebang script can have a script name in comm. Only accept the
    // interpreter behind it when the executable is a known shell.
    pub(super) fn shell_executable(pid: u32) -> bool {
        super::executable(pid)
            .is_some_and(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(shell))
    }

    pub(super) fn supported(name: &str) -> bool {
        node(name) || shell(name) || name == "timeout"
    }

    fn wrapper(p: &Process) -> bool {
        supported(&p.name) || shell_executable(p.pid)
    }

    pub(super) fn agent(name: &str) -> Option<&'static str> {
        // The kernel truncates comm to 15 bytes. Match only exact known
        // names, never a broad prefix such as codex-* or claude-*.
        match name {
            "codex-x86_64-un" | "codex-aarch64-u" => Some("codex"),
            "codex" | "codex-cli" | "claude" | "claude-code" => super::super::canonical_agent(name),
            _ => None,
        }
    }

    #[derive(Debug, Eq, PartialEq)]
    struct Process {
        pid: u32,
        name: String,
        parent: u32,
        group: u32,
        session: u32,
        tty: i32,
        foreground: u32,
        started: u64,
    }

    fn read(path: String, budget: usize) -> Option<String> {
        let mut data = String::new();
        fs::File::open(path)
            .ok()?
            .take((budget + 1) as u64)
            .read_to_string(&mut data)
            .ok()?;
        (data.len() <= budget).then_some(data)
    }

    fn process(pid: u32) -> Option<Process> {
        parse(pid, &read(format!("/proc/{pid}/stat"), MAX_BYTES)?)
    }

    fn parse(pid: u32, stat: &str) -> Option<Process> {
        // comm may contain spaces and parentheses. Fields 4–8 are job
        // control metadata, and field 22 distinguishes reused process IDs.
        let (number, rest) = stat.split_once(" (")?;
        let (name, tail) = rest.rsplit_once(") ")?;
        let mut fields = tail.split_ascii_whitespace();
        if number.parse::<u32>().ok()? != pid || !matches!(fields.next()?, "R" | "S" | "D" | "I") {
            return None;
        }
        let p = Process {
            pid,
            name: name.to_owned(),
            parent: fields.next()?.parse().ok()?,
            group: fields.next()?.parse().ok()?,
            session: fields.next()?.parse().ok()?,
            tty: fields.next()?.parse().ok()?,
            foreground: fields.next()?.parse().ok()?,
            started: fields.nth(13)?.parse().ok()?,
        };
        (p.tty != 0 && p.foreground > 0 && p.session > 0).then_some(p)
    }

    fn same_terminal(a: &Process, b: &Process) -> bool {
        a.tty == b.tty && a.session == b.session && a.foreground == b.foreground
    }

    fn launcher(pane: &Process, leader: &Process) -> bool {
        same_terminal(pane, leader)
            && leader.pid == pane.foreground
            && leader.group == pane.foreground
            && (leader.pid == pane.pid || leader.parent == pane.pid)
            && wrapper(leader)
    }

    // Linux tracks direct children per spawning thread. A missing file
    // or exhausted budget makes the result inconclusive, never partial.
    fn children(pid: u32) -> Option<Vec<u32>> {
        let mut ids = Vec::new();
        let mut remaining = MAX_BYTES;
        let tasks = fs::read_dir(format!("/proc/{pid}/task")).ok()?;
        for (i, entry) in tasks.enumerate() {
            if i >= MAX_TASKS {
                return None;
            }
            let tid: u32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
            let data = read(format!("/proc/{pid}/task/{tid}/children"), remaining)?;
            remaining -= data.len();
            for token in data.split_ascii_whitespace() {
                if ids.len() >= MAX_CHILDREN {
                    return None;
                }
                ids.push(token.parse().ok()?);
            }
        }
        Some(ids)
    }

    fn candidate<'a>(leader: &Process, children: &'a [Process]) -> Option<&'a Process> {
        let mut matched = None;
        for child in children {
            if child.parent != leader.pid {
                return None;
            }
            if child.group != leader.group {
                continue;
            }
            if !same_terminal(leader, child) || matched.is_some() {
                return None;
            }
            matched = Some(child);
        }
        matched
    }

    fn only_child(parent: &Process) -> Option<Process> {
        let processes = children(parent.pid)?
            .into_iter()
            .map(process)
            .collect::<Option<Vec<_>>>()?;
        let child = candidate(parent, &processes)?;
        process(child.pid).filter(|now| now == child)
    }

    // Follow only the foreground leader's direct ancestors. Nested login
    // shells can have separate process groups on the same controlling tty.
    fn shell_chain(
        pane: &Process,
        leader: &Process,
        read_process: impl Fn(u32) -> Option<Process>,
    ) -> Option<Vec<Process>> {
        let mut chain = Vec::new();
        let mut next = leader.parent;
        while next != pane.pid && leader.pid != pane.pid {
            if chain.len() == MAX_SHELLS || next == 0 {
                return None;
            }
            let parent = read_process(next)?;
            if parent.pid != next
                || !same_terminal(pane, &parent)
                || !(shell(&parent.name) || shell_executable(parent.pid))
            {
                return None;
            }
            next = parent.parent;
            chain.push(parent);
        }
        launcher(chain.first().unwrap_or(pane), leader).then_some(chain)
    }

    pub(super) fn lookup(pid: u32) -> Option<&'static str> {
        find(pid).map(|(kind, _)| kind)
    }

    pub(super) fn subject(pid: u32) -> Option<(u32, u64)> {
        let found = match find(pid) {
            Some((_, agent)) => agent,
            None => process(process(pid)?.foreground)?,
        };
        Some((found.pid, found.started))
    }

    fn find(pid: u32) -> Option<(&'static str, Process)> {
        let pane = process(pid)?;
        let leader = process(pane.foreground)?;
        let chain = shell_chain(&pane, &leader, process)?;
        // Only a unique same-job path can identify an agent. A Node process
        // must launch the agent directly, never an arbitrary script tree.
        let mut path = vec![leader];
        let mut shells = chain.len();
        let mut hops = 0;
        while hops < MAX_HOPS {
            let parent = path.last()?;
            let child = only_child(parent)?;
            if let Some(kind) =
                agent(&child.name).or_else(|| super::native_claude(child.pid, &child.name))
            {
                // Recheck the entire path, including start times and sibling
                // ambiguity, before trusting a snapshot taken over many reads.
                path.push(child);
                for pair in path.windows(2).rev() {
                    if only_child(&pair[0])? != pair[1] {
                        return None;
                    }
                }
                if process(path[0].pid)? != path[0]
                    || process(pid)? != pane
                    || chain.iter().any(|p| process(p.pid).as_ref() != Some(p))
                {
                    return None;
                }
                return Some((kind, path.pop()?));
            }
            if node(&parent.name) || !wrapper(&child) {
                return None;
            }
            if hops == 0 && shell(&parent.name) && shell(&child.name) {
                if shells == MAX_SHELLS {
                    return None;
                }
                shells += 1;
            } else {
                hops += 1;
            }
            path.push(child);
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn row(pid: u32, name: &str, parent: u32, group: u32) -> Process {
            let data = format!(
                "{pid} ({name}) S {parent} {group} 10 34816 20 0 0 0 0 0 0 0 0 0 0 0 0 0 12345 0"
            );
            parse(pid, &data).unwrap()
        }

        #[test]
        fn validates_foreground_and_process_names() {
            let pane = row(10, "bash (x)", 1, 10);
            assert_eq!(pane.started, 12345);
            let leader = row(20, "node", 10, 20);
            assert!(launcher(&pane, &leader));
            assert!(launcher(&leader, &leader));
            assert!(!launcher(&pane, &row(20, "node", 99, 20)));
            assert!(!launcher(&pane, &row(20, "python", 10, 20)));
            assert_eq!(agent("codex-aarch64-u"), Some("codex"));
            assert_eq!(agent("codex-x86_64-un"), Some("codex"));
            assert_eq!(agent("codex-cli"), Some("codex"));
            assert_eq!(agent("claude-code"), Some("claude"));
            assert_eq!(agent("codex-helper"), None);
            assert_eq!(agent("node"), None);
        }

        #[test]
        fn nested_shells_must_connect_the_foreground_job_to_this_pane() {
            let pane = row(10, "bash", 1, 10);
            let leader = row(20, "bash", 19, 20);
            let read = |pid| match pid {
                19 => Some(row(19, "bash", 18, 19)),
                18 => Some(row(18, "-bash", 10, 18)),
                _ => None,
            };
            assert_eq!(shell_chain(&pane, &leader, read).unwrap().len(), 2);
            let nested = |pid| Some(row(pid, "bash", pid - 1, pid));
            assert_eq!(shell_chain(&pane, &leader, nested).unwrap().len(), 9);
            let too_deep = row(20, "bash", 40, 20);
            assert!(shell_chain(&pane, &too_deep, nested).is_none());
            assert!(shell_chain(&pane, &leader, |_| None).is_none());
            assert!(shell_chain(&pane, &leader, |p| Some(row(p, "bash", p, p))).is_none());
            assert!(shell_chain(&pane, &leader, |p| Some(row(p, "python", 10, p))).is_none());
            for key in 0..3 {
                assert!(shell_chain(&pane, &leader, |pid| {
                    let mut p = read(pid)?;
                    match key {
                        0 => p.tty += 1,
                        1 => p.session += 1,
                        _ => p.foreground += 1,
                    }
                    Some(p)
                })
                .is_none());
            }
        }

        #[test]
        fn foreground_bash_can_hold_one_node_launcher() {
            let pane = row(10, "bash", 1, 10);
            let leader = row(20, "bash", 10, 20);
            assert!(launcher(&pane, &leader));
            assert!(candidate(&leader, &[row(21, "node", 20, 20)]).is_some());
            assert!(candidate(&leader, &[row(21, "node", 20, 21)]).is_none());
            assert!(candidate(&leader, &[row(21, "node", 10, 20)]).is_none());
            assert!(!supported("codex"));
            assert!(!supported("node-helper"));
            let mut other = row(21, "node", 20, 20);
            other.session += 1;
            assert!(candidate(&leader, &[other]).is_none());
        }

        #[test]
        fn rejects_ambiguous_stale_and_background_children() {
            let leader = row(20, "node", 10, 20);
            let mut children = vec![row(21, "codex", 20, 21)];
            assert!(candidate(&leader, &children).is_none());
            children.push(row(22, "claude", 20, 20));
            assert_eq!(candidate(&leader, &children).unwrap().pid, 22);
            children[1].tty += 1;
            assert!(candidate(&leader, &children).is_none());
            children[1].tty -= 1;
            children[0].group = 20;
            assert!(candidate(&leader, &children).is_none());
            assert!(candidate(&leader, &[row(22, "codex", 99, 20)]).is_none());
        }

        #[test]
        fn rejects_missing_stat_and_dead_or_unattached_jobs() {
            assert!(parse(1, "1 (node) S 2").is_none());
            for fields in ["Z 1 2 3 45 2", "S 1 2 3 0 2", "S 1 2 3 45 -1"] {
                let data = format!("2 (node) {fields} 0 0 0 0 0 0 0 0 0 0 0 0 0 9");
                assert!(parse(2, &data).is_none());
            }
        }
    }
}
