//! Run the actual Git and Kovan CLIs in a private, uncommitted repository.
#![cfg(unix)]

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

/// The private root, removed when the test ends, also after a failed assert (#78).
struct Root(std::path::PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn child_directory_review_keeps_repo_scope_and_recipe_whitespace() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = env::temp_dir();
    assert!(base.is_absolute());
    let root = base.join(format!("kovan-review-{}-{nonce:x}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _teardown = Root(root.clone());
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
