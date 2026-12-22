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
