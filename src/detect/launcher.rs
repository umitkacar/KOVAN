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
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if pane_pid != 0 && (jobs::supported(name) || jobs::shell_executable(pane_pid)) {
        return jobs::lookup(pane_pid);
    }
    native_claude(pane_pid, name)
}

/// The process a reading of this pane is about: its number and its start, in clock ticks since boot
/// on Linux and in microseconds of the calendar on macOS. The start is for comparing only.
/// A shell outlives the agents started from it, so the pane process alone cannot tell two agents
/// apart. This is the agent when it is found, otherwise the leader of the foreground job.
/// None when the answer is not certain.
pub fn subject(pane_pid: u32) -> Option<(u32, u64)> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return jobs::subject(pane_pid);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pane_pid;
        None
    }
}

/// Any process of macOS, with a terminal or without: its state as the kernel numbers it, and its start in microseconds.
/// None when it has ended.
#[cfg(target_os = "macos")]
pub fn lifetime(pid: u32) -> Option<(u32, u64)> {
    let info = jobs::record(pid)?;
    Some((info.pbi_status, jobs::began(&info)?))
}

/// Whether this process is an agent itself, by its name. Unlike the reading of a pane it needs no
/// terminal: an agent starts the programs of its tools without one.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn is_agent(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|name| name.trim_end_matches('\n').to_owned());
    #[cfg(target_os = "macos")]
    let name = jobs::record(pid).map(|info| jobs::name(&info));
    name.is_some_and(|name| jobs::agent(&name).is_some() || native_claude(pid, &name).is_some())
}

/// The parent of any process of macOS, with a terminal or without.
#[cfg(target_os = "macos")]
pub fn parent(pid: u32) -> Option<u32> {
    Some(jobs::record(pid)?.pbi_ppid)
}

/// The processes that this one has started and that still live. None when there are more than `N - 1`.
#[cfg(target_os = "macos")]
pub fn started_by<const N: usize>(pid: u32) -> Option<Vec<u32>> {
    jobs::listed::<N>(pid)
}

/// The processor time of a process of macOS and of its children that have ended, in milliseconds.
#[cfg(target_os = "macos")]
pub fn cpu_ms(pid: u32) -> Option<u64> {
    // SAFETY: the record holds only integers; all zeros is a value of it.
    let mut used: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: the record is writable for the call and is of the version that is asked for.
    let failed = unsafe {
        libc::proc_pid_rusage(
            pid.try_into().ok()?,
            libc::RUSAGE_INFO_V2,
            (&raw mut used).cast(),
        )
    };
    let ticks = [
        used.ri_user_time,
        used.ri_system_time,
        used.ri_child_user_time,
        used.ri_child_system_time,
    ];
    (failed == 0).then(|| nanoseconds(ticks.iter().sum()) / 1_000_000)
}

/// The kernel of macOS counts in ticks of its own: 125/3 of a nanosecond on Apple Silicon, one on Intel.
#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc points to another crate for this one call
fn nanoseconds(ticks: u64) -> u64 {
    let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: the pair of numbers is writable for the call.
    unsafe { libc::mach_timebase_info(&raw mut base) };
    let ns = u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom.max(1));
    u64::try_from(ns).unwrap_or(u64::MAX)
}

/// Which process of a terminal is the agent. The rules are the same on both systems; only `process`
/// and `children` ask the kernel in its own way.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod jobs {
    #[cfg(target_os = "linux")]
    use std::{fs, io::Read};

    #[cfg(target_os = "linux")]
    const MAX_TASKS: usize = 32;
    const MAX_CHILDREN: usize = 32;
    #[cfg(target_os = "linux")]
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
        // Linux truncates the name to 15 bytes, macOS to 31. Match only exact
        // known names, never a broad prefix such as codex-* or claude-*.
        match name {
            "codex-x86_64-un" | "codex-aarch64-u" => Some("codex"),
            "codex-x86_64-apple-darwin" | "codex-aarch64-apple-darwin" => Some("codex"),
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

    #[cfg(target_os = "linux")]
    fn read(path: String, budget: usize) -> Option<String> {
        let mut data = String::new();
        fs::File::open(path)
            .ok()?
            .take((budget + 1) as u64)
            .read_to_string(&mut data)
            .ok()?;
        (data.len() <= budget).then_some(data)
    }

    #[cfg(target_os = "linux")]
    fn process(pid: u32) -> Option<Process> {
        parse(pid, &read(format!("/proc/{pid}/stat"), MAX_BYTES)?)
    }

    #[cfg(any(target_os = "linux", test))]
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

    /// What the kernel of macOS says about one process: the whole record or nothing.
    #[cfg(target_os = "macos")]
    pub(super) fn record(pid: u32) -> Option<libc::proc_bsdinfo> {
        let id = i32::try_from(pid).ok().filter(|id| *id > 0)?;
        // SAFETY: the record holds only integers and character arrays; all zeros is a value of it.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = i32::try_from(std::mem::size_of_val(&info)).ok()?;
        // SAFETY: the record is writable for the call, and its size in bytes is passed exactly.
        let filled = unsafe {
            libc::proc_pidinfo(id, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        (filled == size && info.pbi_pid == pid).then_some(info)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn began(info: &libc::proc_bsdinfo) -> Option<u64> {
        info.pbi_start_tvsec
            .checked_mul(1_000_000)?
            .checked_add(info.pbi_start_tvusec)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn name(info: &libc::proc_bsdinfo) -> String {
        let text = |field: &[libc::c_char]| {
            let end = field.iter().position(|c| *c == 0).unwrap_or(field.len());
            let bytes: Vec<u8> = field[..end].iter().map(|c| *c as u8).collect();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        // The long name can be empty; the short one is cut to 15 bytes.
        let name = text(&info.pbi_name);
        if name.is_empty() {
            return text(&info.pbi_comm);
        }
        name
    }

    #[cfg(target_os = "macos")]
    fn process(pid: u32) -> Option<Process> {
        let info = record(pid)?;
        // SAFETY: no memory is passed. A process that has ended gives -1.
        let session = unsafe { libc::getsid(i32::try_from(pid).ok()?) };
        job(&info, session)
    }

    #[cfg(target_os = "macos")]
    fn job(info: &libc::proc_bsdinfo, session: i32) -> Option<Process> {
        // Of sys/proc.h. As on Linux, a stopped process and a zombie are no answer.
        const SRUN: u32 = 2;
        const SSLEEP: u32 = 3;
        let p = Process {
            pid: info.pbi_pid,
            name: name(info),
            parent: info.pbi_ppid,
            group: info.pbi_pgid,
            session: session.try_into().ok()?,
            tty: info.e_tdev as i32,
            foreground: info.e_tpgid,
            started: began(info)?,
        };
        // Without a terminal the kernel leaves these at 0 or -1.
        (matches!(info.pbi_status, SRUN | SSLEEP)
            && !matches!(p.tty, 0 | -1)
            && !matches!(p.foreground, 0 | u32::MAX)
            && p.session > 0
            && p.started > 0)
            .then_some(p)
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

    #[cfg(target_os = "macos")]
    fn children(pid: u32) -> Option<Vec<u32>> {
        listed::<{ MAX_CHILDREN + 1 }>(pid)
    }

    // One place more than is allowed: a list that fills it may have been cut.
    #[cfg(target_os = "macos")]
    pub(super) fn listed<const N: usize>(pid: u32) -> Option<Vec<u32>> {
        const PROC_PPID_ONLY: u32 = 6; // sys/proc_info.h
        let mut ids = [0i32; N];
        let size = i32::try_from(std::mem::size_of_val(&ids)).ok()?;
        // SAFETY: the array is writable for the call, and its size in bytes is passed exactly.
        let filled =
            unsafe { libc::proc_listpids(PROC_PPID_ONLY, pid, ids.as_mut_ptr().cast(), size) };
        let count = usize::try_from(filled).ok()? / std::mem::size_of::<i32>();
        if count >= N {
            return None;
        }
        ids[..count]
            .iter()
            .filter(|id| **id != 0)
            .map(|id| u32::try_from(*id).ok())
            .collect()
    }

    // Linux tracks direct children per spawning thread. A missing file
    // or exhausted budget makes the result inconclusive, never partial.
    #[cfg(target_os = "linux")]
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

    #[cfg(any(target_os = "linux", target_os = "macos"))]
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
            assert_eq!(agent("codex-aarch64-apple-darwin"), Some("codex"));
            assert_eq!(agent("codex-aarch64-apple"), None);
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

        #[cfg(target_os = "macos")]
        #[test]
        fn the_kernel_of_macos_describes_a_child_of_this_process() {
            let mut child = std::process::Command::new("/bin/sleep")
                .arg("5")
                .spawn()
                .unwrap();
            let me = std::process::id();
            assert!(children(me).unwrap().contains(&child.id()));
            let mut info = record(child.id()).unwrap();
            assert_eq!(info.pbi_ppid, me);
            // The test may run without a terminal, so the fields of one are set here.
            info.e_tdev = 7;
            info.e_tpgid = info.pbi_pgid;
            info.pbi_status = 3;
            let p = job(&info, 10).unwrap();
            assert_eq!((p.pid, p.parent, p.session), (child.id(), me, 10));
            assert_eq!(p.name, "sleep");
            assert!(p.started > 1_600_000_000_000_000);
            for change in 0..4 {
                let mut other = info;
                match change {
                    0 => other.e_tdev = u32::MAX,
                    1 => other.e_tpgid = 0,
                    2 => other.pbi_status = 4, // stopped
                    _ => other.pbi_status = 5, // zombie
                }
                assert!(job(&other, 10).is_none(), "change {change}");
            }
            assert!(job(&info, -1).is_none());
            child.kill().unwrap();
            child.wait().unwrap();
            assert!(record(child.id()).is_none());
            assert!(record(0).is_none());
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
