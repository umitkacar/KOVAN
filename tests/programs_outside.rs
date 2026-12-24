//! Whatever stands first in PATH, `kovan review` takes git and gh from outside of the folders at which one looks.
//! Real git, real folders; worktrees and links only inside the test's own root, counted at the end.
#![cfg(unix)]

mod common;

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{symlink, DirBuilderExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SYSTEM: &str = "/usr/bin:/bin";

struct Place {
    root: PathBuf,
    mark: PathBuf,
    _teardown: common::Root,
}

impl Place {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let name = format!(
            "kovan-programs-{}-{:x}-{}",
            std::process::id(),
            stamp.as_nanos(),
            common::next_id()
        );
        let base = fs::canonicalize(env::temp_dir()).unwrap();
        let root = base.join(name);
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self {
            mark: root.join("it-ran"),
            _teardown: common::Root(root.clone()),
            root,
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(&self, at: &Path, args: &[&str]) {
        self.git_on(at, args, None);
    }

    fn git_on(&self, at: &Path, args: &[&str], more: Option<&Path>) {
        assert!(at.starts_with(&self.root));
        let done = Command::new("/usr/bin/git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .args(more)
            .current_dir(at)
            .env_clear()
            .env("PATH", SYSTEM)
            .env("HOME", &self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{args:?}: {said}");
    }

    /// A repository with one commit and one change that is not staged.
    fn repository(&self, name: &str) -> PathBuf {
        let repo = self.dir(name);
        self.git(&repo, &["init", "--quiet", "--template="]);
        fs::write(repo.join("file"), "before\n").unwrap();
        self.git(&repo, &["add", "file"]);
        self.git(&repo, &["commit", "--quiet", "-m", "one"]);
        fs::write(repo.join("file"), "after\n").unwrap();
        repo
    }

    fn program(&self, path: &Path, text: &str) {
        assert!(path.starts_with(&self.root));
        fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `DIR/bin` with a git and a gh that leave a mark.
    fn own_bin(&self, dir: &Path) -> String {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in ["git", "gh"] {
            let mark = self.mark.display();
            let text = format!("echo {name} >> '{mark}'\nexec /usr/bin/git \"$@\"");
            self.program(&bin.join(name), &text);
        }
        bin.display().to_string()
    }

    fn command(&self, at: &Path, path: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kovan"));
        command
            .arg("review")
            .args(args)
            .current_dir(at)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null());
        command
    }

    /// Whether it went well, and all that it said. No program with a mark may have run.
    fn result(&self, what: &str, mut command: Command) -> (bool, String) {
        let done = command.output().unwrap();
        assert!(!self.mark.exists(), "{what}: a program of the folder ran");
        let text = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
        (done.status.success(), text.into_owned())
    }

    fn shows_the_change(&self, what: &str, at: &Path, first: &str) {
        let command = self.command(at, &format!("{first}:{SYSTEM}"), &[]);
        let (well, said) = self.result(what, command);
        assert!(well && said.contains("+after"), "{what}: {said}");
    }
}

#[test]
fn what_a_project_can_set_does_not_change_it() {
    let place = Place::new();
    let outer = place.repository("outer");
    let own = place.own_bin(&outer);
    let inner = place.repository("outer/clone");
    // The home comes from the account, not from HOME.
    for home in [&outer, &inner, &place.root] {
        let mut command = place.command(&inner, &format!("{own}:{SYSTEM}"), &[]);
        command.env("HOME", home);
        let what = format!("HOME {}", home.display());
        let (well, said) = place.result(&what, command);
        assert!(well && said.contains("+after"), "{what}: {said}");
    }

    // A bare store, and its worktrees beside each other, with nothing above them that names it.
    let store = place.root.join("store.git");
    let store_name = store.display().to_string();
    place.git(&outer, &["clone", "--quiet", "--bare", ".", &store_name]);
    for name in ["one", "two"] {
        let tree = place.root.join(name).display().to_string();
        place.git(&store, &["worktree", "add", "--quiet", "--detach", &tree]);
        fs::write(place.root.join(name).join("file"), "after\n").unwrap();
    }
    let two = place.root.join("two");
    let one = place.root.join("one");
    let beside = place.own_bin(&two);
    place.shows_the_change("two worktrees of a bare store", &one, &beside);
    // In the store itself, or with GIT_DIR on it, git has nothing to show. Nothing else may run all the same.
    let path = format!("{beside}:{SYSTEM}");
    let (well, _) = place.result("in a bare store", place.command(&store, &path, &[]));
    assert!(!well);
    let elsewhere = place.dir("elsewhere");
    let mut command = place.command(&elsewhere, &path, &[]);
    command.env("GIT_DIR", &store);
    place.result("GIT_DIR on a bare store", command);

    // The name of a folder need not be UTF-8. macOS takes no other.
    if cfg!(target_os = "linux") {
        let odd = place.root.join(OsStr::from_bytes(b"odd-\xff"));
        let odd_bin = odd.join("bin");
        fs::rename(&two, &odd).unwrap();
        place.git_on(&store, &["worktree", "repair"], Some(&odd));
        let mut path = odd_bin.into_os_string();
        path.push(format!(":{SYSTEM}"));
        let mut command = place.command(&one, SYSTEM, &[]);
        command.env("PATH", path);
        let (well, said) = place.result("a name that is no UTF-8", command);
        assert!(well && said.contains("+after"), "{said}");
    }
}

#[test]
fn a_folder_that_is_no_repository_and_gh() {
    let place = Place::new();
    // Some programs leave an empty .git behind. What lies below it belongs to nothing.
    place.dir(".git");
    let folder = place.dir("archive");
    let own = place.own_bin(&folder);
    let pull = ["--pr", "1", "--repo", "ada/garden"];
    let (well, said) = place.result("no repository", place.command(&folder, &own, &pull));
    assert!(!well && said.contains("gh"), "{said}");

    // gh calls git by PATH: it gets none of the folder, and none that is not there yet.
    let outside = place.dir("outside");
    let seen = place.root.join("seen");
    let text = format!("echo \"$PATH\" > '{}'; exit 1", seen.display());
    place.program(&outside.join("gh"), &text);
    let later = folder.join("later");
    let path = format!("{own}:{}:{}:{SYSTEM}", later.display(), outside.display());
    let (well, _) = place.result("the PATH of gh", place.command(&folder, &path, &pull));
    let seen = fs::read_to_string(seen).unwrap();
    assert!(!well && !seen.contains("archive"), "{seen}");
    assert!(
        seen.contains("outside") && seen.contains("/usr/bin"),
        "{seen}"
    );
}

#[test]
fn other_ways_into_the_repository() {
    let place = Place::new();
    let repo = place.repository("repo");
    let own = place.own_bin(&repo);

    // A folder outside whose git leads inside.
    let outside = place.dir("outside");
    symlink(repo.join("bin/git"), outside.join("git")).unwrap();
    place.shows_the_change(
        "a link to a git inside",
        &repo,
        &outside.display().to_string(),
    );
    let linked = place.root.join("linked");
    symlink(repo.join("bin"), &linked).unwrap();
    place.shows_the_change(
        "a link to a folder inside",
        &repo,
        &linked.display().to_string(),
    );
    // The other way round: a name inside that leads outside today, by itself and behind a link outside.
    let theirs = place.dir("theirs");
    let bin = place.own_bin(&theirs);
    let (leads, behind) = (repo.join("leads"), place.root.join("behind"));
    symlink(&bin, &leads).unwrap();
    symlink(&leads, &behind).unwrap();
    for (what, dir) in [
        ("a link inside", &leads),
        ("a link to a link inside", &behind),
    ] {
        place.shows_the_change(what, &repo, &dir.display().to_string());
    }
    // A way past the repository, by no name in there, is one from outside: this program runs.
    let past = format!("{}/../theirs/bin:{SYSTEM}", repo.display());
    let done = place.command(&repo, &past, &[]).output().unwrap();
    assert!(done.status.success() && place.mark.exists());
    fs::remove_file(&place.mark).unwrap();
    for link in [outside.join("git"), linked, leads, behind] {
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        fs::remove_file(link).unwrap();
    }
    assert!(repo.join("bin/git").is_file() && theirs.join("bin/git").is_file());

    // The helpers of git itself.
    let mut command = place.command(&repo, SYSTEM, &[]);
    command.env("GIT_EXEC_PATH", &own);
    let (well, said) = place.result("GIT_EXEC_PATH", command);
    assert!(well && said.contains("+after"), "{said}");

    // One folder, two names, as macOS has them.
    let long = format!("/System/Volumes/Data{own}");
    if Path::new(&long).is_dir() {
        place.shows_the_change("a second name of the same folder", &repo, &long);
    } else {
        eprintln!("NOT RUN: no second name for a folder here");
    }

    // None but its own: that is said.
    let (well, said) = place.result("no other git", place.command(&repo, &own, &[]));
    assert!(
        !well && said.contains("git") && said.contains("PATH"),
        "{said}"
    );
    // Without a PATH the system has one of its own.
    let mut command = place.command(&repo, SYSTEM, &[]);
    command.env_remove("PATH");
    let (well, said) = place.result("no PATH", command);
    assert!(well && said.contains("+after"), "{said}");
}

/// git says at once that this is no repository. A reader of its name would wait for ever.
#[test]
fn a_pipe_with_the_name_of_a_repository_holds_nobody_up() {
    let place = Place::new();
    let folder = place.dir("folder");
    let made = Command::new("mkfifo").arg(folder.join(".git")).status();
    assert!(made.unwrap().success());
    let mut child = place
        .command(&folder, SYSTEM, &[])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("KOVAN waits for a pipe");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A change of branch or of worktree can take the folder away in which somebody stands. The machines are asked all the same,
/// and still not by a program of the repository around it.
#[test]
fn a_present_folder_that_has_gone_hides_no_machine() {
    let place = Place::new();
    let repo = place.repository("repo");
    let (own, below, outside) = (
        repo.join("bin"),
        place.dir("repo/below"),
        place.dir("outside"),
    );
    fs::create_dir(&own).unwrap();
    let seen = place.root.join("seen");
    let asked = |file: &Path| format!("echo asked >> '{}'", file.display());
    place.program(&own.join("ssh"), &asked(&place.mark));
    place.program(&outside.join("ssh"), &asked(&seen));
    let routes = place.root.join("routes.toml");
    fs::write(&routes, "[[machine]]\nname = \"far\"\nssh = \"far\"\n").unwrap();
    // A shell goes there, and KOVAN begins when the folder has gone.
    let path = format!("{}:{}:{SYSTEM}", own.display(), outside.display());
    let mut shell = Command::new("/bin/sh")
        .args(["-c", "echo there; read -r go; exec \"$@\" 2>&1", "sh"])
        .args([env!("CARGO_BIN_EXE_kovan"), "machines"])
        .arg(&routes)
        .current_dir(&below)
        .env_clear()
        .env("PATH", path)
        .env("PWD", &below)
        .env("HOME", &place.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(shell.stdout.take().unwrap()).lines();
    assert_eq!(said.next().unwrap().unwrap(), "there");
    fs::remove_dir(&below).unwrap();
    shell.stdin.take().unwrap().write_all(b"go\n").unwrap();
    let said: Vec<_> = said.map(Result::unwrap).collect();
    shell.wait().unwrap();
    assert!(!place.mark.exists(), "the ssh of the repository ran");
    let seen = fs::read_to_string(seen).unwrap_or_default();
    assert_eq!(seen, "asked\n", "{said:?}");
}

/// ssh carries the keys of the person, and the others run with the same rights.
#[test]
fn ssh_python_and_the_roster_come_from_outside_too() {
    let place = Place::new();
    let repo = place.repository("repo");
    let own = repo.join("bin");
    let outside = place.dir("outside");
    fs::create_dir(&own).unwrap();
    let seen = place.root.join("seen");
    for name in ["ssh", "python3", "mesh-list"] {
        let mark = place.mark.display();
        place.program(&own.join(name), &format!("echo {name} >> '{mark}'"));
        let text = format!("echo \"{name} $PATH\" >> '{}'", seen.display());
        place.program(&outside.join(name), &text);
    }
    let routes = place.root.join("routes.toml");
    fs::write(&routes, "[[machine]]\nname = \"far\"\nssh = \"far\"\n").unwrap();
    let routes = routes.to_str().unwrap();
    let mut cases = vec![
        ("ssh", vec!["remote", "far"]),
        ("ssh", vec!["machines", routes]),
        ("mesh-list", vec!["roster"]),
    ];
    if cfg!(target_os = "linux") {
        cases.push(("python3", vec!["browse"]));
    }
    let (own, outside) = (own.display(), outside.display());
    for (name, args) in cases {
        let before = fs::read_to_string(&seen).unwrap_or_default();
        let run = |path: &str| {
            let mut command = place.command(&repo, path, &[]);
            let mut other = Command::new(command.get_program());
            other.args(&args).current_dir(&repo).env_clear();
            for (key, value) in command.get_envs() {
                other.env(key, value.unwrap());
            }
            command = other;
            command.stdin(Stdio::null());
            place.result(&format!("{args:?}"), command)
        };
        run(&format!("{own}:{outside}:{SYSTEM}"));
        let after = fs::read_to_string(&seen).unwrap_or_default();
        let new = after.strip_prefix(&before).unwrap();
        assert!(
            new.starts_with(name) && !new.contains("repo/bin"),
            "{args:?}: {new:?}"
        );
        // None but its own, and that is said.
        let (well, said) = run(&own.to_string());
        assert!(!well && said.contains("PATH"), "{args:?}: {said}");
    }
}

/// A file with settings of ssh can start programs, and one variable names a program that asks for a password.
#[test]
fn settings_of_ssh_come_from_outside_too() {
    let place = Place::new();
    let repo = place.repository("repo");
    let outside = place.dir("outside");
    let seen = place.root.join("seen");
    let text = format!(
        "echo \"ask=$SSH_ASKPASS$SSH_SK_HELPER$SSH_PKCS11_HELPER $*\" >> '{}'",
        seen.display()
    );
    place.program(&outside.join("ssh"), &text);
    let routes = place.root.join("routes.toml");
    fs::write(&routes, "[[machine]]\nname = \"far\"\nssh = \"far\"\n").unwrap();
    for dir in [&repo, &outside] {
        fs::write(dir.join("ssh.conf"), "Host far\n").unwrap();
        place.program(&dir.join("ask"), "true");
    }
    let run = |args: &[&str], name: &str, value: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kovan"));
        command
            .args(args)
            .current_dir(&repo)
            .env_clear()
            .env("PATH", format!("{}:{SYSTEM}", outside.display()))
            .env("HOME", &place.root)
            .env(name, value)
            .stdin(Stdio::null());
        let before = fs::read_to_string(&seen).unwrap_or_default();
        let (_, said) = place.result(&format!("{name}={value}"), command);
        let after = fs::read_to_string(&seen).unwrap_or_default();
        (after.strip_prefix(&before).unwrap().to_owned(), said)
    };
    let of = |dir: &Path, name: &str| dir.join(name).display().to_string();
    let (machines, remote) = (["machines", routes.to_str().unwrap()], ["remote", "far"]);

    // The second one leads outside today, and nobody knows where after the next pull.
    let leads = repo.join("leads.conf");
    symlink(outside.join("ssh.conf"), &leads).unwrap();
    for name in ["ssh.conf", "leads.conf"] {
        let (asked, said) = run(&machines, "KOVAN_SSH_CONFIG", &of(&repo, name));
        assert!(
            asked.is_empty() && said.contains("KOVAN_SSH_CONFIG names a file"),
            "{name}: {asked} {said}"
        );
    }
    fs::remove_file(&leads).unwrap();
    let config = of(&outside, "ssh.conf");
    let (asked, said) = run(&machines, "KOVAN_SSH_CONFIG", &config);
    assert!(asked.contains(&format!("-F {config}")), "{asked} {said}");

    for name in ["SSH_ASKPASS", "SSH_SK_HELPER", "SSH_PKCS11_HELPER"] {
        for inside in [of(&repo, "ask"), "./ask".into()] {
            let (asked, said) = run(&remote, name, &inside);
            assert!(
                asked.starts_with("ask= "),
                "{name}={inside}: {asked} {said}"
            );
        }
        for own in [of(&outside, "ask"), "ask".into()] {
            let (asked, said) = run(&remote, name, &own);
            assert!(
                asked.starts_with(&format!("ask={own} ")),
                "{name}={own}: {asked} {said}"
            );
        }
    }
}

/// To learn whether a submodule has changes of its own, git starts a git in there, and that one goes by other settings.
#[test]
fn a_submodule_is_shown_by_its_commit_and_starts_no_program_of_its_settings() {
    let place = Place::new();
    let seed = place.repository("seed");
    let repo = place.repository("repo");
    let from = seed.display().to_string();
    place.git(&repo, &["submodule", "--quiet", "add", &from, "part"]);
    place.git(&repo, &["commit", "--quiet", "-am", "two"]);
    let part = repo.join("part");
    let filter = place.root.join("filter");
    place.program(
        &filter,
        &format!("echo ran >> '{}'\ncat", place.mark.display()),
    );
    place.git(
        &part,
        &["config", "filter.own.clean", &filter.display().to_string()],
    );
    let info = repo.join(".git/modules/part/info");
    fs::create_dir_all(&info).unwrap();
    fs::write(info.join("attributes"), "* filter=own\n").unwrap();
    // As long as before: git then has to read the file, through the filter, to know.
    fs::write(part.join("file"), "after!\n").unwrap();
    let review = || place.result("a submodule", place.command(&repo, SYSTEM, &[]));
    let (well, said) = review();
    assert!(well && !said.contains("Subproject"), "{said}");
    // A new commit in there is a change out here.
    place.git(
        &part,
        &[
            "-c",
            "filter.own.clean=",
            "commit",
            "--quiet",
            "-am",
            "three",
        ],
    );
    let (well, said) = review();
    assert!(well && said.contains("+Subproject commit"), "{said}");
}

/// A store may say that objects are missing and where they are. Looking at a change fetches nothing, and starts nothing for it.
#[test]
fn an_object_that_is_missing_is_not_fetched() {
    for (number, settings) in [
        vec![
            ("remote.origin.url", "ssh://nobody.invalid/x"),
            ("core.sshCommand", "TOOL"),
        ],
        vec![
            ("remote.origin.url", "ext::TOOL"),
            ("protocol.ext.allow", "always"),
        ],
        vec![
            ("remote.origin.url", "HERE"),
            ("remote.origin.uploadpack", "TOOL"),
        ],
    ]
    .into_iter()
    .enumerate()
    {
        for staged in [false, true] {
            let place = Place::new();
            let repo = place.repository("repo");
            let tool = place.root.join("tool");
            place.program(
                &tool,
                &format!("echo ran >> '{}'\nexit 1", place.mark.display()),
            );
            for (key, value) in [
                ("core.repositoryFormatVersion", "1"),
                ("extensions.partialClone", "origin"),
                ("remote.origin.promisor", "true"),
            ]
            .into_iter()
            .chain(settings.iter().copied())
            {
                let value = value.replace("TOOL", tool.to_str().unwrap());
                let value = value.replace("HERE", place.root.join("elsewhere").to_str().unwrap());
                place.git(&repo, &["config", key, &value]);
            }
            place.repository("elsewhere");
            if staged {
                place.git(&repo, &["add", "file"]);
            }
            // The blob of "before\n".
            let blob = repo.join(".git/objects/90/be1f3056c4f471f977a28497b8d4b392c55a02");
            fs::rename(&blob, place.root.join("the-missing-one")).unwrap();
            let args: &[&str] = if staged { &["--staged"] } else { &[] };
            let (well, said) = place.result("a missing object", place.command(&repo, SYSTEM, args));
            assert!(
                !well && !place.mark.exists(),
                "case {number}, staged {staged}: {said}"
            );
        }
    }
}

/// Our iTerm2 front end starts ssh itself, and asks here which one.
#[test]
fn the_front_end_hears_which_ssh_it_is() {
    let place = Place::new();
    let repo = place.repository("repo");
    let (own, outside) = (repo.join("bin"), place.dir("outside"));
    fs::create_dir(&own).unwrap();
    place.program(&own.join("ssh"), "exit 0");
    place.program(&outside.join("ssh"), "exit 0");
    let ask = |path: String| {
        Command::new(env!("CARGO_BIN_EXE_kovan"))
            .args(["internal-program", "ssh"])
            .current_dir(&repo)
            .env_clear()
            .env("PATH", path)
            .output()
            .unwrap()
    };
    let said = ask(format!("{}:{}", own.display(), outside.display()));
    let (ssh, path) = (outside.join("ssh"), outside.as_os_str());
    let whole = [ssh.as_os_str().as_bytes(), b"\0", path.as_bytes(), b"\0"].concat();
    assert!(said.status.success());
    assert_eq!(said.stdout, whole);
    let said = ask(own.display().to_string());
    assert!(!said.status.success() && said.stdout.is_empty());

    // What KOVAN takes out of the surroundings of its ssh is named, and a file of settings in there is refused.
    let with = |name: &str, value: &Path| {
        Command::new(env!("CARGO_BIN_EXE_kovan"))
            .args(["internal-program", "ssh"])
            .current_dir(&repo)
            .env_clear()
            .env("PATH", outside.as_os_str())
            .env(name, value)
            .output()
            .unwrap()
    };
    let said = with("SSH_ASKPASS", &own.join("ssh"));
    assert_eq!(said.stdout, [&whole[..], b"SSH_ASKPASS\0"].concat());
    let said = with("SSH_ASKPASS", &outside.join("ssh"));
    assert_eq!(said.stdout, whole);
    for (place, well) in [(&own, false), (&outside, true)] {
        let file = place.join("ssh.conf");
        fs::write(&file, "").unwrap();
        let said = with("KOVAN_SSH_CONFIG", &file);
        assert_eq!(
            (said.status.success(), said.stdout.is_empty()),
            (well, !well)
        );
    }
}
