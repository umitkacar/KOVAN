//! Run the actual Git and Kovan CLIs in a private, uncommitted repository.
#![cfg(unix)]

mod common;

use std::env;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn run(root: &Path, cwd: &Path, program: &str, args: &[&str]) -> String {
    assert!(root.is_absolute() && cwd.starts_with(root));
    let result = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("TMPDIR", root)
        .env("GIT_CEILING_DIRECTORIES", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .expect("launch CLI");
    assert!(
        result.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn child_directory_review_keeps_repo_scope_and_recipe_whitespace() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = env::temp_dir();
    assert!(base.is_absolute());
    let root = base.join(format!(
        "kovan-review-{}-{nonce:x}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone()); // #78: removed and checked when the test ends
    let repo = root.join("repo");
    let child = repo.join("unchanged");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&child).unwrap();
    let git = |args: &[&str]| run(&root, &repo, "git", args);
    git(&["init", "--quiet", "--template="]);
    git(&["config", "--local", "core.autocrlf", "false"]);
    git(&["config", "--local", "diff.relative", "true"]);

    // The index holds the old versions. Both changes are whitespace-only.
    let recipe = repo.join("build file.mk");
    let text = repo.join("end.txt");
    fs::write(&recipe, b"all:\n\t@echo hello\n").unwrap();
    fs::write(&text, b"abc\r\n").unwrap();
    git(&["add", "--", "build file.mk", "end.txt"]);
    fs::write(&recipe, b"all:\n @echo hello\n").unwrap();
    fs::write(&text, b"abc\n").unwrap();

    // Prove that Git's configured default would hide both sets of changes.
    for args in [
        &["diff", "--name-only"][..],
        &["diff", "--cached", "--name-only"],
    ] {
        assert!(run(&root, &child, "git", args).is_empty());
        assert!(!git(args).is_empty());
    }
    let kovan = env!("CARGO_BIN_EXE_kovan");
    let staged = run(&root, &child, kovan, &["review", "--staged"]);
    let unstaged = run(&root, &child, kovan, &["review"]);
    for output in [&staged, &unstaged] {
        assert!(
            output.contains("build file.mk") && output.contains("end.txt"),
            "{output}"
        );
        assert!(!output.contains("No changes."), "{output}");
        assert!(!output.contains(['\t', '\r', '\x1b']), "{output:?}");
    }
    assert!(staged.contains("\n+␉@echo hello\n"), "{staged}");
    assert!(staged.contains("\n+abc␍\n"), "{staged}");
    assert!(
        unstaged.contains("\n-␉@echo hello\n+ @echo hello\n"),
        "{unstaged}"
    );
    assert!(unstaged.contains("\n-abc␍\n+abc\n"), "{unstaged}");
}

#[test]
fn review_json_keeps_blank_context_despite_git_display_preferences() {
    let root = env::temp_dir().join(format!(
        "kovan-blank-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone());
    let git = |args: &[&str]| run(&root, &root, "git", args);
    git(&["init", "--quiet", "--template="]);
    git(&["config", "diff.suppressBlankEmpty", "true"]);
    let path = root.join("sample");
    fs::write(&path, "top\n\nbase\n").unwrap();
    git(&["add", "sample"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-qm",
        "base",
    ]);
    fs::write(&path, "top\n\nindex\n").unwrap();
    git(&["add", "sample"]);
    fs::write(&path, "top\n\nworktree\n").unwrap();
    for args in [&["review", "--json"][..], &["review", "--staged", "--json"]] {
        let result = run(&root, &root, env!("CARGO_BIN_EXE_kovan"), args);
        let doc: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(
            doc["files"][0]["hunks"][0]["lines"][1],
            serde_json::json!({"kind":"context","text":""})
        );
    }
    assert_eq!(git(&["config", "diff.suppressBlankEmpty"]).trim(), "true");
}

#[test]
fn review_json_separates_index_and_worktree_changes() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = env::temp_dir().join(format!(
        "kovan-json-{}-{nonce:x}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone());
    let git = |args: &[&str]| run(&root, &root, "git", args);
    git(&["init", "--quiet", "--template="]);
    git(&["config", "core.autocrlf", "false"]);
    git(&["config", "diff.renames", "true"]);
    fs::write(root.join("edit me"), "context\nold\n").unwrap();
    fs::write(root.join("gone"), "removed\n").unwrap();
    fs::write(root.join("before"), "kept\n".repeat(10) + "last\n").unwrap();
    git(&["add", "--", "before", "gone", "edit me"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-qm",
        "base",
    ]);
    let review = |args: &[&str]| -> serde_json::Value {
        serde_json::from_str(&run(&root, &root, env!("CARGO_BIN_EXE_kovan"), args)).unwrap()
    };
    assert_eq!(
        review(&["review", "--json"])["files"],
        serde_json::json!([])
    );
    git(&["mv", "before", "after name"]);
    fs::write(root.join("after name"), "kept\n".repeat(10) + "changed\n").unwrap();
    fs::write(root.join("edit me"), "context\n\tindex\r\n").unwrap();
    fs::write(root.join("new"), "added\n").unwrap();
    fs::write(root.join("binary"), b"a\0b").unwrap();
    git(&["rm", "-q", "gone"]);
    git(&["add", "--", "edit me", "new", "after name", "binary"]);
    fs::write(root.join("edit me"), "context\nworktree\n").unwrap();
    let staged = review(&["review", "--staged", "--json"]);
    assert_eq!(staged["version"], 1);
    assert_eq!(
        staged["source"],
        serde_json::json!({"kind":"staged","repo":null,"pr":null})
    );
    let files = staged["files"].as_array().unwrap();
    assert_eq!(files.len(), 5);
    let file = |name: &str| files.iter().find(|f| f["path"] == name).unwrap();
    for (name, status) in [
        ("edit me", "modified"),
        ("new", "added"),
        ("gone", "deleted"),
        ("after name", "renamed"),
    ] {
        let f = file(name);
        assert_eq!(f["status"], status);
        assert_eq!(f["binary"], false);
        assert_eq!(f["hunks"].as_array().unwrap().len(), 1);
    }
    assert_eq!(file("after name")["old_path"], "before");
    assert_eq!(
        file("binary"),
        &serde_json::json!({"path":"binary","old_path":null,"status":"added","binary":true,"hunks":[]})
    );
    let hunk = &file("edit me")["hunks"][0];
    assert_eq!(hunk["header"], "@@ -1,2 +1,2 @@");
    assert_eq!(
        hunk["lines"],
        serde_json::json!([
            {"kind":"context","text":"context"},{"kind":"del","text":"old"},{"kind":"add","text":"␉index␍"}
        ])
    );
    let local = review(&["review", "--json"]);
    assert_eq!(local["source"]["kind"], "unstaged");
    assert_eq!(local["files"].as_array().unwrap().len(), 1);
    assert_eq!(
        local["files"][0]["hunks"][0]["lines"][2]["text"],
        "worktree"
    );
}

/// Whatever stands first in PATH, git and gh come from outside of the repository.
#[test]
fn git_and_gh_come_from_outside_the_repository() {
    use std::os::unix::fs::PermissionsExt;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!(
        "kovan-own-git-{}-{:x}-{}",
        std::process::id(),
        stamp.as_nanos(),
        common::next_id()
    );
    let root = env::temp_dir().join(name);
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone());
    let (repo, outside) = (root.join("repo"), root.join("outside"));
    let below = repo.join("below");
    for dir in [
        &repo,
        &outside,
        &below,
        &repo.join("bin"),
        &below.join("bin"),
    ] {
        fs::create_dir(dir).unwrap();
    }
    let git = |args: &[&str]| run(&root, &repo, "git", args);
    git(&["init", "--quiet", "--template="]);
    fs::write(repo.join("file"), "before\n").unwrap();
    git(&["add", "file"]);
    fs::write(repo.join("file"), "after\n").unwrap();

    let mark = root.join("it-ran");
    let program = |path: &Path, text: String| {
        fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    for dir in [repo.join("bin"), below.join("bin")] {
        for name in ["git", "gh"] {
            let text = format!(
                "echo {name} >> '{}'; exec /usr/bin/git \"$@\"",
                mark.display()
            );
            program(&dir.join(name), text);
        }
    }
    let review = |path: &str, args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_kovan"))
            .arg("review")
            .args(args)
            .current_dir(&below)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert!(
            !mark.exists(),
            "{path} {args:?}: a program of the repository ran"
        );
        (
            result.status.success(),
            text(&result.stdout) + &text(&result.stderr),
        )
    };
    let own = repo.join("bin").display().to_string();
    // By its whole path, by a relative one and by an empty one, which mean the present folder.
    for first in [own.as_str(), "../bin", "bin", ""] {
        let (well, said) = review(&format!("{first}:/usr/bin:/bin"), &[]);
        assert!(well && said.contains("+after"), "{first}: {said}");
    }
    // None but its own: that is said, and it does not run.
    let (well, said) = review(&own, &[]);
    assert!(
        !well && said.contains("KOVAN runs no git from a folder of PATH that leads into"),
        "{said}"
    );

    // gh calls git by PATH, too.
    let seen = root.join("path-of-gh");
    program(
        &outside.join("gh"),
        format!("echo \"$PATH\" > '{}'; exit 1", seen.display()),
    );
    let path = format!("{own}:{}:/usr/bin:/bin", outside.display());
    let (well, _) = review(&path, &["--pr", "1"]);
    let seen = fs::read_to_string(seen).unwrap();
    assert!(
        !well && !seen.contains(&own) && seen.contains("/usr/bin"),
        "{seen}"
    );
}

/// What belongs together can lie in more than one folder. In each case the program lies in one of them and somebody stands in another.
#[test]
fn a_git_of_a_folder_around_or_of_another_worktree_does_not_run() {
    use std::os::unix::fs::PermissionsExt;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!(
        "kovan-git-around-{}-{:x}-{}",
        std::process::id(),
        stamp.as_nanos(),
        common::next_id()
    );
    let root = env::temp_dir().join(name);
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone());
    let git = |at: &Path, args: &[&str]| run(&root, at, "git", args);
    let repository = |name: &str| {
        let at = root.join(name);
        fs::create_dir_all(&at).unwrap();
        git(&at, &["init", "--quiet", "-b", "main", "--template="]);
        fs::write(at.join("file"), "before\n").unwrap();
        git(&at, &["add", "file"]);
        let who = ["-c", "user.name=a", "-c", "user.email=a@example.invalid"];
        git(
            &at,
            &[&who[..], &["commit", "--quiet", "-m", "one"]].concat(),
        );
        at
    };
    let bin = |at: &Path, ran: &Path| {
        let bin = at.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in ["git", "gh"] {
            let text = format!(
                "#!/bin/sh\necho {name} >> '{}'; exec /usr/bin/git \"$@\"\n",
                ran.display()
            );
            fs::write(bin.join(name), text).unwrap();
            fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        bin.display().to_string()
    };
    let review = |at: &Path, path: &str, home: &Path, more: &[(&str, &Path)], args: &[&str]| {
        fs::write(at.join("file"), "after\n").unwrap();
        let mut kovan = Command::new(env!("CARGO_BIN_EXE_kovan"));
        kovan.arg("review").args(args).current_dir(at).env_clear();
        kovan
            .env("PATH", path)
            .env("HOME", home)
            .env("KOVAN_TEST_HOME", home)
            .envs(more.iter().copied())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null());
        let result = kovan.output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };

    // git goes past a .git that is none.
    let past = repository("past");
    let below = past.join("below");
    fs::create_dir_all(below.join(".git")).unwrap();
    git(&past, &["add", "--all"]);
    // A clone inside of a repository.
    let outer = repository("outer");
    let inner = repository("outer/vendor/tool");
    // A repository and a worktree of it that lies elsewhere.
    let main = repository("main");
    let linked = root.join("linked");
    git(&main, &["worktree", "add", "--quiet", "../linked"]);
    // A store without a worktree of its own, and all of its worktrees beside it.
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    git(
        &project,
        &["clone", "--quiet", "--bare", "../main", ".bare"],
    );
    fs::write(project.join(".git"), "gitdir: ./.bare\n").unwrap();
    git(&project, &["worktree", "add", "--quiet", "one", "main"]);
    git(&project, &["worktree", "add", "--quiet", "two", "linked"]);
    // The same store, and a worktree that lies elsewhere.
    let far = root.join("far");
    git(
        &project,
        &["worktree", "add", "--quiet", "-b", "far", "../far"],
    );
    // A submodule and the repository around it.
    let around = repository("around");
    let part = around.join("part");
    git(
        &around,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            "../main",
            "part",
        ],
    );

    let two = project.join("two");
    let one = project.join("one");
    let cases = [
        ("past a .git that is none", &below, &past),
        ("around a clone", &inner, &outer),
        ("a worktree from the main one", &main, &linked),
        ("the main one from a worktree", &linked, &main),
        ("a worktree beside, of a bare store", &one, &two),
        ("a worktree elsewhere, of a bare store", &one, &far),
        ("the folder of a bare store", &far, &one),
        ("around a submodule", &part, &around),
    ];
    let mut wrong = vec![];
    for (name, at, owner) in cases {
        let ran = root.join(name.replace(' ', "-"));
        let own = bin(owner, &ran);
        let said = review(at, &format!("{own}:/usr/bin:/bin"), &root, &[], &[]);
        assert!(said.contains("+after") || at == &below, "{name}: {said}");
        // macOS has a second name for each folder of the person.
        let long = format!("/System/Volumes/Data{own}");
        if Path::new(&long).exists() {
            review(at, &format!("{long}:/usr/bin:/bin"), &root, &[], &[]);
        }
        if ran.exists() {
            wrong.push(name);
        }
    }
    assert!(
        wrong.is_empty(),
        "a program of the same work ran: {wrong:?}"
    );

    // A folder that is no repository, for a pull request of another one.
    let plain = root.join("plain");
    fs::create_dir(&plain).unwrap();
    let ran = root.join("ran-in-plain");
    let own = bin(&plain, &ran);
    let asked = ["--pr", "1", "--repo", "a/b"];
    review(&plain, &format!("{own}:/usr/bin:/bin"), &root, &[], &asked);
    assert!(!ran.exists(), "a gh of the present folder ran");

    // What gh gets: no folder that is still to come, and no helpers of git out of the work.
    let tools = root.join("tools");
    fs::create_dir(&tools).unwrap();
    let seen = root.join("surroundings-of-gh");
    let text = format!("#!/bin/sh\nenv > '{}'\nexit 1\n", seen.display());
    fs::write(tools.join("gh"), text).unwrap();
    fs::set_permissions(tools.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
    let still = main.join("still/to/come");
    let path = format!("{}:{}:/usr/bin:/bin", still.display(), tools.display());
    review(
        &main,
        &path,
        &root,
        &[("GIT_EXEC_PATH", &main.join("libexec"))],
        &["--pr", "1"],
    );
    let seen = fs::read_to_string(seen).unwrap();
    assert!(
        !seen.contains("to/come") && !seen.contains("GIT_EXEC_PATH"),
        "{seen}"
    );

    // A home that is a repository: the person's own tools are taken in a project below it, and not in the home itself.
    let home = repository("home");
    let project = repository("home/work/app");
    let ran = root.join("ran-at-home");
    let own = bin(&home, &ran);
    review(&home, &format!("{own}:/usr/bin:/bin"), &home, &[], &[]);
    assert!(!ran.exists(), "it ran in the home itself");
    review(&project, &format!("{own}:/usr/bin:/bin"), &home, &[], &[]);
    assert!(ran.exists(), "a tool of the person was not taken");
}

/// An agent makes new files more than anything else, and a difference does not know them.
#[test]
fn new_files_are_named_and_never_opened() {
    let root = env::temp_dir().join(format!(
        "kovan-new-{}-{}",
        std::process::id(),
        common::next_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = common::Root(root.clone());
    let repo = root.join("repo");
    let child = repo.join("deep/er");
    fs::create_dir_all(&child).unwrap();
    let kovan = env!("CARGO_BIN_EXE_kovan");
    let git = |args: &[&str]| run(&root, &repo, "git", args);
    let json = |args: &[&str]| -> serde_json::Value {
        serde_json::from_str(&run(&root, &child, kovan, args)).unwrap()
    };
    git(&["init", "--quiet", "--template="]);
    fs::write(repo.join("known"), "one\n").unwrap();
    fs::write(repo.join(".gitignore"), "left-out\n").unwrap();
    git(&["add", "known", ".gitignore"]);
    assert_eq!(
        run(&root, &child, kovan, &["review"]),
        "KOVAN · Unstaged\nNo changes.\n"
    );
    assert_eq!(
        json(&["review", "--json"])["new_files"],
        serde_json::json!({"names":[],"more":0})
    );

    // Nothing of the repository may run for this list either.
    let ran = root.join("ran");
    let spy = root.join("spy");
    fs::write(&spy, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    run(&root, &root, "chmod", &["700", "spy"]);
    git(&["config", "core.fsmonitor", spy.to_str().unwrap()]);

    fs::write(repo.join("key.txt"), "THE-WORDS-IN-IT\n").unwrap();
    fs::write(repo.join("left-out"), "x\n").unwrap();
    fs::write(child.join("çöp kutusu"), "x\n").unwrap();
    fs::write(repo.join("a\nb\x1b[31m"), "x\n").unwrap();
    // Read from the folder of somebody who stands far below.
    let text = run(&root, &child, kovan, &["review"]);
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(
        rows[..2],
        ["KOVAN · Unstaged", "New files, not in Git yet: 3"],
        "{text}"
    );
    assert_eq!(
        rows[rows.len() - 2..],
        ["", "No changes in files that Git knows."],
        "{text}"
    );
    for name in ["  key.txt", "  deep/er/çöp kutusu"] {
        assert!(rows.contains(&name), "{name} in {text}");
    }
    assert_eq!(rows.len(), 7, "a line end in a name makes no row: {text:?}");
    assert!(
        !text.contains("left-out") && !text.contains('\x1b'),
        "{text:?}"
    );
    assert!(!text.contains("THE-WORDS-IN-IT"), "{text}");
    assert!(!ran.exists(), "the repository has started a program");

    // The staged ones are known, and a request has no such list.
    let staged = json(&["review", "--staged", "--json"]);
    assert!(staged.get("new_files").is_none(), "{staged}");
    assert!(!run(&root, &child, kovan, &["review", "--staged"]).contains("New files"));

    // Below them the changes, as before; and with very many the rest is counted.
    fs::write(repo.join("known"), "two\n").unwrap();
    for n in 0..210 {
        fs::write(repo.join(format!("many-{n:03}")), "").unwrap();
    }
    let text = run(&root, &child, kovan, &["review"]);
    assert!(text.contains("New files, not in Git yet: 213\n"), "{text}");
    assert!(
        text.contains("\n  and 13 more\n\ndiff --git a/known b/known\n"),
        "{text}"
    );
    assert!(!text.contains("No changes"), "{text}");
    let document = json(&["review", "--json"]);
    assert_eq!(
        document["new_files"]["names"].as_array().unwrap().len(),
        200
    );
    assert_eq!(document["new_files"]["more"], 13);
    assert_eq!(document["files"][0]["path"], "known");
}
