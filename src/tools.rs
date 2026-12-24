//! Programs that KOVAN finds by PATH: git, gh, ssh, python3 and mesh-list.
//!
//! They come from outside of what one looks at, and what KOVAN starts gets the same PATH.
use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    process::Command,
    sync::{Mutex, PoisonError},
};

/// What was found for a name.
struct Found {
    program: PathBuf,
    path: OsString,
    /// Variables that would start a program of the work: the helpers of git and of ssh.
    without: Vec<&'static str>,
}

/// `name` out of PATH, for work in the present folder. It is looked up once: a desk asks for ssh as long as it stands open, and
/// the folder in which it was begun can have gone by then, or lie on a computer that does not answer any more.
pub(crate) fn command(name: &'static str) -> io::Result<Command> {
    static KNOWN: Mutex<BTreeMap<&str, Found>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if !known
        .get(name)
        .is_some_and(|found| executable(&found.program))
    {
        known.insert(name, look_up(name)?);
    }
    let found = &known[name];
    let mut command = Command::new(&found.program);
    command.env("PATH", &found.path);
    for name in &found.without {
        command.env_remove(name);
    }
    Ok(command)
}

/// Whether `file` belongs to the work in the present folder. Asked once for a file, as in [`command`].
pub(crate) fn of_the_work(file: &Path) -> io::Result<bool> {
    static KNOWN: Mutex<BTreeMap<PathBuf, bool>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(answer) = known.get(file) {
        return Ok(*answer);
    }
    let answer = work()?.holds(file);
    known.insert(file.to_owned(), answer);
    Ok(answer)
}

/// Where `name` was found, the PATH that goes with it, and the name of each variable that it must not get, each with a zero
/// byte behind it: for our iTerm2 front end, which starts ssh itself and must not have a rule of its own.
pub(crate) fn tell(name: &'static str) -> io::Result<()> {
    let command = command(name)?;
    let path = command
        .get_envs()
        .find_map(|(key, value)| (key == "PATH").then_some(value?));
    let without = command
        .get_envs()
        .filter_map(|(key, value)| value.is_none().then_some(key));
    let mut out = io::stdout().lock();
    for part in [command.get_program(), path.unwrap_or_default()]
        .into_iter()
        .chain(without)
    {
        out.write_all(part.as_bytes())?;
        out.write_all(b"\0")?;
    }
    out.flush()
}

/// The present folder. A shell can stand in one that has gone. It still says which one that was.
fn here() -> io::Result<PathBuf> {
    env::current_dir()
        .or_else(|gone| env::var_os("PWD").map(PathBuf::from).ok_or(gone))
        .map_err(|e| io::Error::new(e.kind(), format!("the present folder: {e}")))
}

/// The work at hand: around the present folder, and where git goes when the person has set one of these two.
fn work() -> io::Result<Own> {
    let mut own = Own::around(&here()?);
    for place in ["GIT_DIR", "GIT_WORK_TREE"]
        .into_iter()
        .filter_map(env::var_os)
    {
        own.0.extend(Own::around(Path::new(&place)).0);
    }
    Ok(own)
}

fn look_up(name: &str) -> io::Result<Found> {
    // Without a PATH the system itself would look there.
    let path = env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    let own = work()?;
    let folders: Vec<_> = env::split_paths(&path)
        .filter(|dir| own.lets(dir, name))
        .collect();
    let mut programs = folders.iter().map(|dir| dir.join(name));
    let Some(program) = programs.find(|program| executable(program)) else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            if env::split_paths(&path).any(|dir| executable(&dir.join(name))) {
                format!("KOVAN runs no {name} from a folder of PATH that leads into this repository or the folder here; put another one into PATH")
            } else {
                format!("install {name} and check PATH")
            },
        ));
    };
    let mut without = vec![];
    if env::var_os("GIT_EXEC_PATH").is_some_and(|dir| !own.lets(Path::new(&dir), name)) {
        without.push("GIT_EXEC_PATH");
    }
    // Programs that ssh starts: for a password, for a security key, for a card. A bare name is looked up in the PATH above.
    for helper in ["SSH_ASKPASS", "SSH_SK_HELPER", "SSH_PKCS11_HELPER"] {
        let leads_in =
            |file: &Path| file.components().count() > 1 && (!file.is_absolute() || own.holds(file));
        if env::var_os(helper).is_some_and(|file| leads_in(Path::new(&file))) {
            without.push(helper);
        }
    }
    Ok(Found {
        program,
        path: env::join_paths(&folders).map_err(io::Error::other)?,
        without,
    })
}

/// The folders whose programs belong to the work at one place. By device and number, since macOS has two names for one folder.
struct Own(Vec<(u64, u64)>);

impl Own {
    /// The folder itself, each one above it that is a repository, and all worktrees of the repositories there. git goes past a
    /// `.git` that is none, for example an empty folder that a sandbox has left behind: a file, or a folder with a HEAD, can
    /// be one. The home, and what is above it, counts only when the nearest repository is there: half of PATH can lie below it.
    fn around(place: &Path) -> Self {
        let place = nearest(place).unwrap_or_default();
        let mut own = vec![];
        for dir in place.ancestors() {
            let git = dir.join(".git");
            let trees = if git.is_file() || git.join("HEAD").symlink_metadata().is_ok() {
                worktrees(dir)
            } else if dir.join("HEAD").symlink_metadata().is_ok() && dir.join("worktrees").is_dir()
            {
                // A store by itself.
                trees(dir)
            } else {
                continue;
            };
            own.extend(number(dir));
            own.extend(
                trees
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|tree| number(tree)),
            );
        }
        let nearest = own.first().copied();
        own.extend(number(&place));
        let home = crate::account::home().and_then(|home| fs::canonicalize(home).ok());
        let wide = home.unwrap_or_default();
        let wide: Vec<_> = wide.ancestors().filter_map(number).collect();
        let whole = number(Path::new("/"));
        own.retain(|one| Some(*one) != whole && (Some(*one) == nearest || !wide.contains(one)));
        Self(own)
    }

    /// Whether the program `name` may come from `dir`. An empty or relative one means the present folder. When it, or a git or
    /// gh beside it, is a link into the work, the folder counts as one of the work: what KOVAN starts looks there, too.
    fn lets(&self, dir: &Path, name: &str) -> bool {
        dir.is_absolute()
            && !self.holds(dir)
            && !["git", "gh", name]
                .iter()
                .any(|name| self.holds(&dir.join(name)))
    }

    /// Whether `place` is one of the work, or a name on the way to it: a link in there that leads outside today can be a folder
    /// of the work after the next pull. What is not there yet, or not any more, counts by the folder in which it would be.
    /// `place` is absolute.
    fn holds(&self, place: &Path) -> bool {
        let inside = |dir: &Path| number(dir).is_some_and(|one| self.0.contains(&one));
        let (mut way, mut left, mut links) = (PathBuf::new(), place.to_owned(), 0);
        loop {
            let mut parts = left.components();
            let part = parts.next();
            let rest = parts.as_path().to_owned();
            left = match part {
                Some(Component::Normal(_)) if inside(&way) => return true,
                Some(Component::Normal(name)) => {
                    way.push(name);
                    match fs::read_link(&way) {
                        // The system itself follows no more than these.
                        Ok(target) if links < 40 => {
                            links += 1;
                            way.pop();
                            target.join(rest)
                        }
                        _ => rest,
                    }
                }
                Some(Component::ParentDir) => {
                    way.pop();
                    rest
                }
                Some(Component::CurDir) => rest,
                Some(_) => {
                    way = "/".into();
                    rest
                }
                None => return inside(&way),
            };
        }
    }
}

/// `place` by its real name. What is not there yet, or not any more, counts by the folder in which it would be.
fn nearest(place: &Path) -> Option<PathBuf> {
    place
        .ancestors()
        .find_map(|part| fs::canonicalize(part).ok())
}

fn number(place: &Path) -> Option<(u64, u64)> {
    place.metadata().ok().map(|m| (m.dev(), m.ino()))
}

/// The main worktree and the linked ones of the repository at `root`, as git has written them down.
fn worktrees(root: &Path) -> Option<Vec<PathBuf>> {
    let mut store = root.join(".git");
    if let Some(line) = line(&store) {
        store = root.join(path(line.strip_prefix(b"gitdir:")?));
    }
    if let Some(line) = line(&store.join("commondir")) {
        store.push(path(&line));
    }
    trees(&store)
}

/// The same for the store itself.
fn trees(store: &Path) -> Option<Vec<PathBuf>> {
    let store = fs::canonicalize(store).ok()?;
    // The store of a submodule lies below the one of the repository around it.
    let main = store.ancestors().find(|dir| dir.ends_with(".git"));
    let linked = fs::read_dir(store.join("worktrees")).into_iter().flatten();
    let linked = linked.flatten().filter_map(|one| {
        let one = one.path();
        Some(one.join(path(&line(&one.join("gitdir"))?)))
    });
    let gits = main.map(Path::to_owned).into_iter().chain(linked);
    Some(
        gits.filter_map(|git| git.parent().map(Path::to_owned))
            .collect(),
    )
}

/// The name of a folder need not be UTF-8, and it can end with a space. git writes one before it, and takes off every line end
/// behind it.
fn path(line: &[u8]) -> &Path {
    let line = line.strip_prefix(b" ").unwrap_or(line);
    let end = line.iter().rposition(|byte| !b"\r\n".contains(byte));
    Path::new(OsStr::from_bytes(&line[..end.map_or(0, |last| last + 1)]))
}

/// What a small file says. An archive can bring a pipe or something endless under such a name.
fn line(path: &Path) -> Option<Vec<u8>> {
    let kind = path.metadata().ok()?;
    (kind.is_file() && kind.len() <= 8192)
        .then(|| fs::read(path).ok())
        .flatten()
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_under_a_name_of_git_is_not_opened() {
        let root = env::temp_dir().join(format!("kovan-tools-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let made = Command::new("mkfifo")
            .arg(root.join(".git"))
            .status()
            .unwrap();
        assert!(made.success());
        assert!(line(&root.join(".git")).is_none());
        assert_eq!(worktrees(&root).map(|all| all.len()), Some(1));
        fs::write(root.join("words"), "gitdir: x\n").unwrap();
        assert_eq!(
            line(&root.join("words")).as_deref(),
            Some(&b"gitdir: x\n"[..])
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_name_loses_its_line_ends_and_nothing_else() {
        for (line, name) in [
            (" /a/b\n", "/a/b"),
            (" ../a b \r\n\r\n", "../a b "),
            ("a\n\n", "a"),
            ("\n", ""),
            ("", ""),
        ] {
            assert_eq!(path(line.as_bytes()), Path::new(name), "{line:?}");
        }
    }

    #[test]
    fn a_place_that_is_not_there_yet_counts_by_the_folder_around_it() {
        let here = env::current_dir().unwrap();
        let own = Own::around(&here);
        assert!(
            own.holds(&here.join("not/there/yet")) && !own.lets(&here.join("not/there"), "git")
        );
        assert!(
            own.lets(Path::new("/usr/bin"), "git")
                && !own.lets(Path::new("bin"), "git")
                && !own.lets(Path::new(""), "git")
        );
    }
}
