//! A name-only fallback for Node launchers. This is a display hint, never
//! proof of identity. Never read argv, environ, file descriptors or terminals.
//! A version name (`2.1.220`) is Claude only when the executable also resolves
//! to `.../claude/versions/<version>` (#154).

#[cfg(not(target_os = "linux"))]
pub fn identify(_pane_pid: u32, _command: &str) -> Option<&'static str> {
    None
}

#[cfg(target_os = "linux")]
pub fn identify(pane_pid: u32, command: &str) -> Option<&'static str> {
    let name = command.rsplit('/').next()?;
    if pane_pid != 0 && linux::version(name) {
        return linux::native(pane_pid);
    }
    if pane_pid == 0 || !linux::supported(name) {
        return None;
    }
    linux::lookup(pane_pid)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{fs, io::Read, path::Path};

    const MAX_TASKS: usize = 32;
    const MAX_CHILDREN: usize = 32;
    const MAX_BYTES: usize = 4096;

    pub(super) fn node(name: &str) -> bool {
        matches!(name, "node" | "nodejs")
    }

    pub(super) fn supported(name: &str) -> bool {
        node(name) || matches!(name, "bash" | "-bash")
    }

    // The native Claude install runs `.../claude/versions/<version>`, so the
    // process name is the release number, for example `2.1.220` (#154).
    pub(super) fn version(name: &str) -> bool {
        let parts: Vec<&str> = name.split('.').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    }

    // Never the version alone: the resolved executable must carry the same
    // version under a `claude/versions` directory.
    fn native_path(name: &str, exe: &Path) -> bool {
        let mut tail = exe.components().rev().map(|c| c.as_os_str().to_str());
        version(name)
            && exe.is_absolute()
            && tail.next() == Some(Some(name))
            && tail.next() == Some(Some("versions"))
            && tail.next() == Some(Some("claude"))
    }

    fn native_exe(name: &str, pid: u32) -> bool {
        fs::canonicalize(format!("/proc/{pid}/exe")).is_ok_and(|exe| native_path(name, &exe))
    }

    // The foreground job of the pane's own terminal. Name and path are read
    // from that one process, and it must be unchanged afterwards.
    pub(super) fn native(pid: u32) -> Option<&'static str> {
        let pane = process(pid)?;
        let leader = process(pane.foreground)?;
        if leader.group != leader.pid
            || !same_terminal(&pane, &leader)
            || !native_exe(&leader.name, leader.pid)
            || process(leader.pid)? != leader
            || process(pid)? != pane
        {
            return None;
        }
        Some("claude")
    }

    fn agent(name: &str) -> Option<&'static str> {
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
            && supported(&leader.name)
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

    fn wrapped_node(parent: &Process, child: &Process) -> bool {
        matches!(parent.name.as_str(), "bash" | "-bash")
            && node(&child.name)
            && child.parent == parent.pid
            && child.group == parent.group
            && same_terminal(parent, child)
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
            if chain.len() == 3 || next == 0 {
                return None;
            }
            let parent = read_process(next)?;
            if parent.pid != next
                || !same_terminal(pane, &parent)
                || !matches!(parent.name.as_str(), "bash" | "-bash")
            {
                return None;
            }
            next = parent.parent;
            chain.push(parent);
        }
        launcher(chain.first().unwrap_or(pane), leader).then_some(chain)
    }

    pub(super) fn lookup(pid: u32) -> Option<&'static str> {
        let pane = process(pid)?;
        let leader = process(pane.foreground)?;
        let chain = shell_chain(&pane, &leader, process)?;
        // A foreground Bash wrapper may hold a native agent directly
        // or a single Node launcher. Every hop must stay on this terminal.
        let direct = only_child(&leader)?;
        let launch = if wrapped_node(&leader, &direct) {
            &direct
        } else {
            &leader
        };
        let nested;
        let child = if launch.pid == leader.pid {
            &direct
        } else {
            nested = only_child(launch)?;
            &nested
        };
        let kind = agent(&child.name)?;
        if process(launch.pid)? != *launch
            || process(leader.pid)? != leader
            || process(pid)? != pane
            || process(child.pid)? != *child
            || chain.iter().any(|p| process(p.pid).as_ref() != Some(p))
        {
            return None;
        }
        Some(kind)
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
            assert!(wrapped_node(&leader, &row(21, "node", 20, 20)));
            assert!(!wrapped_node(&leader, &row(21, "node", 20, 21)));
            assert!(!wrapped_node(&leader, &row(21, "node", 10, 20)));
            assert!(!wrapped_node(&leader, &row(21, "codex", 20, 20)));
            assert!(!wrapped_node(&leader, &row(21, "node-helper", 20, 20)));
            let mut other = row(21, "node", 20, 20);
            other.session += 1;
            assert!(!wrapped_node(&leader, &other));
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

        #[test]
        fn a_version_is_claude_only_with_its_versions_path() {
            for name in ["2.1.220", "2.1.332", "10.0.1"] {
                assert!(version(name), "{name}");
            }
            for name in [
                "2.1",
                "2.1.220.4",
                "2..220",
                "v2.1.220",
                "2.1.x",
                "2.1.220 ",
                "",
            ] {
                assert!(!version(name), "{name:?}");
            }
            let installed = "/home/server/.local/share/claude/versions/2.1.220";
            assert!(native_path("2.1.220", Path::new(installed)));
            for (name, exe) in [
                ("2.1.220", "/usr/local/bin/2.1.220"),
                (
                    "2.1.220",
                    "/home/server/.local/share/claude/versions/2.1.332",
                ),
                ("2.1.220", "/home/server/.local/share/claude/2.1.220"),
                ("2.1.220", "/home/server/.local/share/versions/2.1.220"),
                ("2.1.220", "claude/versions/2.1.220"),
                ("claude", "/home/server/.local/share/claude/versions/claude"),
            ] {
                assert!(!native_path(name, Path::new(exe)), "{name} {exe}");
            }
            // The version string alone never selects an agent.
            assert_eq!(super::super::identify(0, "2.1.220"), None);
            assert_eq!(super::super::identify(std::process::id(), "2.1.220"), None);
        }

        // Stand-in for a seat: the next test runs a copy of this test binary
        // with this test as its filter. It does nothing in a normal run.
        #[test]
        fn native_seat_stand_in() {
            if std::env::var_os("KOVAN_TEST_NATIVE_SEAT").is_some() {
                std::thread::sleep(std::time::Duration::from_secs(20));
            }
        }

        fn observe(binary: &Path) -> (String, bool) {
            let mut tries = 0;
            let mut child = loop {
                let spawned = std::process::Command::new(binary)
                    .arg("native_seat_stand_in")
                    .env("KOVAN_TEST_NATIVE_SEAT", "1")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                match spawned {
                    Ok(child) => break child,
                    // Another test thread may fork while the copy is open for writing.
                    Err(_) if tries < 50 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(e) => panic!("{}: {e}", binary.display()),
                }
            };
            let name = fs::read_to_string(format!("/proc/{}/comm", child.id())).unwrap_or_default();
            let name = name.trim_end().to_owned();
            let found = native_exe(&name, child.id());
            let _ = child.kill();
            let _ = child.wait();
            (name, found)
        }

        #[test]
        fn a_copy_named_by_version_is_claude_only_under_claude_versions() {
            let own = std::env::current_exe().unwrap();
            let root = own.with_file_name(format!("kovan-issue-154-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let installed = root.join("claude/versions/2.1.220");
            let elsewhere = root.join("elsewhere/2.1.220");
            fs::create_dir_all(installed.parent().unwrap()).unwrap();
            fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
            fs::copy(&own, &installed).unwrap();
            let inside = observe(&installed);
            fs::rename(&installed, &elsewhere).unwrap();
            let outside = observe(&elsewhere);
            let _ = fs::remove_dir_all(&root);
            assert_eq!(inside, ("2.1.220".to_owned(), true));
            assert_eq!(outside, ("2.1.220".to_owned(), false));
        }
    }
}
