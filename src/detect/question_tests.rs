//! The screens in tests/questions hold made-up work. NAME.json is the whole answer for NAME.txt.
use super::*;
use std::{collections::BTreeMap, fs, path::PathBuf};

fn screens() -> BTreeMap<String, (String, serde_json::Value)> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/questions");
    let found: BTreeMap<_, _> = fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_str().unwrap().to_owned();
            let answer = fs::read_to_string(p.with_extension("json")).unwrap_or_default();
            let answer = serde_json::from_str(&answer).unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, (fs::read_to_string(p).unwrap(), answer))
        })
        .collect();
    assert!(found.len() >= 28, "{}", found.len());
    found
}

fn agent(name: &str) -> &str {
    name.split_once('-').unwrap().0
}

fn ask(name: &str, screen: &str) -> Option<Question> {
    match read(agent(name), screen, "", "") {
        Reading::Asked(question) => Some(*question),
        _ => None,
    }
}

/// Every text of an answer, row by row.
fn rows(q: &Question) -> Vec<&str> {
    [&q.title, &q.detail, &q.command]
        .into_iter()
        .chain(q.choices.iter().map(|c| &c.label))
        .flat_map(|text| text.split('\n'))
        .collect()
}

fn invented<'a>(q: &'a Question, screen: &str) -> Option<&'a str> {
    let there: Vec<String> = screen.lines().map(visible).collect();
    rows(q)
        .into_iter()
        .find(|row| !there.iter().any(|r| r.contains(row)))
}

#[test]
fn each_screen_has_its_whole_answer() {
    for (name, (screen, answer)) in screens() {
        let question = ask(&name, &screen);
        assert_eq!(serde_json::to_value(&question).unwrap(), answer, "{name}");
        assert_eq!(question.is_none(), name.ends_with("-none"), "{name}");
        // The title of the window changes nothing in what stands on the screen.
        for title in [
            "✳ Claude Code",
            "⠂ Tidy the parser",
            "[ ! ] Action Required | w",
        ] {
            if name.ends_with("-none") && title.starts_with('[') {
                continue;
            }
            match read(agent(&name), &screen, title, "") {
                Reading::Asked(q) => assert_eq!(Some(*q), question, "{name} {title}"),
                _ => assert_eq!(question, None, "{name} {title}"),
            }
        }
    }
}

/// What is not on the screen is never missing in silence.
#[test]
fn a_dialog_without_its_upper_rows_says_so() {
    for (name, (screen, _)) in screens() {
        let Some(whole) = ask(&name, &screen) else {
            continue;
        };
        let all: Vec<&str> = screen.lines().collect();
        for from in 1..all.len() {
            let Some(part) = ask(&name, &all[from..].join("\n")) else {
                continue;
            };
            let same = Question {
                truncated: whole.truncated,
                ..part.clone()
            } == whole;
            assert!(same || part.truncated, "{name} from row {from}: {part:?}");
        }
    }
}

/// What the agent wants to run is there to the last row, or it is said that it is not.
#[test]
fn a_dialog_without_some_of_its_rows_never_claims_to_be_a_command_it_is_not() {
    let screens = screens();
    let q = |name: &str| ask(name, &screens[name].0).unwrap();
    let deceptive = q("codex-command-deceptive");
    assert!(
        deceptive.command.starts_with("cat <<'X'\n")
            && deceptive.command.ends_with("X\nrm out.txt")
    );
    let deceptive = q("claude-command-deceptive");
    assert!(
        deceptive.command.starts_with("cat <<'X'\n")
            && deceptive.command.ends_with("X\nrm out.txt")
    );
    assert_eq!(deceptive.choices.len(), 4);
    // A plan that can be scrolled says so with an arrow at the end of a row.
    let plan = q("claude-plan-high");
    assert!(plan.truncated && plan.detail.contains("9. Dig bed number 9\n"));
    // Without its heading nobody can see what is asked for.
    let rows = "─".repeat(40);
    for asks in ["Do you want to proceed?", "Would you like to proceed?"] {
        let screen = format!("● Bash command\n   rm x\n{rows}\n {asks}\n ❯ 1. Yes\n   2. No\n\n Esc to cancel · Tab to amend");
        assert!(
            !matches!(ask("claude-", &screen), Some(q) if !q.truncated),
            "{asks}"
        );
    }
    // Words of the agent above a dialog do not make another one of it.
    for (name, words) in [
        (
            "codex-command",
            "• Look:\n  You are in the folder of the garden.\n  Question 1/1 is open.\n",
        ),
        (
            "codex-choice",
            "• Look:\n  Would you like to run the following command?\n  Update available\n",
        ),
    ] {
        let screen = &screens[name].0;
        let at = screen
            .find("\n  Would you")
            .or(screen.find("\n  Question"))
            .unwrap()
            + 1;
        let more = format!("{}{words}\n{}", &screen[..at], &screen[at..]);
        assert_eq!(ask(name, &more), Some(q(name)), "{name}");
    }
    // Codex leaves out a choice, and says nothing.
    let cut = q("codex-command-cut");
    assert!(cut.truncated && cut.choices.len() == 2);
}

/// Each sign that something is missing counts alone.
#[test]
fn one_sign_of_missing_rows_is_enough() {
    let screens = screens();
    for (name, from, to) in [
        (
            "claude-plan-lines",
            " 1. Dig\n",
            " 1. Dig                    ↓\n",
        ),
        (
            "claude-command",
            "\n tab to amend",
            " ↑ 3 more lines\n tab to amend",
        ),
        ("codex-command", "\n  Press enter", "↓\n  Press enter"),
        (
            "codex-command",
            "\n› 1. Yes",
            "  [… 65 lines] ^a view all\n\n› 1. Yes",
        ),
    ] {
        let (screen, _) = &screens[name];
        let whole = ask(name, screen).unwrap();
        assert!(screen.contains(from) && !whole.truncated, "{name}");
        let want = Question {
            truncated: true,
            ..whole
        };
        assert_eq!(
            ask(name, &screen.replace(from, to)),
            Some(want),
            "{name} {to}"
        );
    }
    // A choice in the middle is gone: no list that anybody could answer.
    for (name, gone) in [
        ("claude-command-rows", "   2. Yes, and"),
        ("codex-edit", "  2. Yes, and"),
    ] {
        let rows: Vec<&str> = screens[name].0.lines().collect();
        let left: Vec<&str> = rows
            .iter()
            .filter(|r| !r.starts_with(gone))
            .copied()
            .collect();
        assert_eq!(left.len() + 1, rows.len(), "{name}");
        assert_eq!(ask(name, &left.join("\n")), Some(unknown()), "{name}");
    }
}

#[test]
fn marks_that_nobody_sees_are_replaced_and_told() {
    let screen = &screens()["claude-command"].0;
    let at = "npm run clean";
    assert!(screen.contains(at));
    for mark in [
        '\u{061c}',
        '\u{200e}',
        '\u{200f}',
        '\u{202a}',
        '\u{202b}',
        '\u{202c}',
        '\u{202d}',
        '\u{202e}',
        '\u{2066}',
        '\u{2067}',
        '\u{2068}',
        '\u{2069}',
        '\u{7}',
        '\u{85}',
        '\u{ad}',
        '\u{200b}',
        '\u{2060}',
        '\u{feff}',
        '\u{3164}',
        '\u{2800}',
        '\u{e0000}',
        '\u{e0041}',
        '\u{e007f}',
    ] {
        let q = ask(
            "claude-",
            &screen.replace(at, &format!("npm{mark} run clean")),
        )
        .unwrap();
        assert!(q.altered && !q.truncated, "{mark:?}");
        assert_eq!(q.command, "npm\u{fffd} run clean -- --all", "{mark:?}");
    }
}

#[test]
fn joiners_of_writing_and_emoji_stay() {
    let (screen, _) = &screens()["claude-command"];
    let words = "می\u{200c}خواهم 👩\u{200d}💻 npm run clean";
    let q = ask("claude-", &screen.replace("npm run clean", words)).unwrap();
    assert!(!q.altered);
    assert_eq!(q.command, format!("{words} -- --all"));
}

#[test]
fn a_field_has_a_limit() {
    let screen = &screens()["claude-command"].0;
    let long = "ğ".repeat(LIMIT);
    let q = ask(
        "claude-",
        &screen.replace("npm run clean", &format!("x{long}")),
    )
    .unwrap();
    assert!(q.truncated && !q.altered);
    assert_eq!(q.command, format!("x{}", "ğ".repeat(LIMIT / 2 - 1)));
}

#[test]
fn the_hash_is_the_one_of_the_document() {
    let choice = |n, label: &str| Choice {
        n: Some(n),
        label: label.into(),
        marked: n == 1,
    };
    let q = finish(Dialog {
        kind: Kind::Permission,
        title: vec!["Bash command".into()],
        detail: vec!["Do you want to proceed?".into()],
        command: vec!["echo ğ".into()],
        choices: vec![choice(1, "Yes"), choice(2, "No")],
        truncated: false,
    });
    let text = "10:permission12:Bash command23:Do you want to proceed?7:echo ğ3:Yes2:No";
    assert_eq!(q.hash, format!("{:x}", Sha256::digest(text)));
    let document =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/json-api.md")).unwrap();
    assert!(
        document.contains(text) && document.contains(&q.hash),
        "{}",
        q.hash
    );
}

#[test]
fn an_older_part_of_the_screen_is_no_answer() {
    let scrolled = "• Done\n\n  Earlier messages available\n";
    assert_eq!(read("codex", scrolled, "", ""), Reading::Hidden);
    let transcript = "● Done\n  Showing detailed transcript · ctrl+o to toggle";
    assert_eq!(read("claude", transcript, "", ""), Reading::Hidden);
}

#[test]
fn a_menu_that_a_person_opened_is_no_question() {
    let line = "─".repeat(60);
    let menu = format!(
        "{line}\n  Plugins\n\n  ❯ 1. garden\n    2. tree\n\n  space to toggle · esc to cancel\n"
    );
    assert_eq!(read("claude", &menu, "", ""), Reading::Nothing);
}

#[test]
fn a_command_begins_at_its_first_row() {
    let (screen, _) = &screens()["codex-command-deceptive"];
    let q = ask("codex-", &screen.replace("\n    $ ls\n", "\n  $ ls\n")).unwrap();
    assert!(q.command.starts_with("cat <<'X'\n") && q.command.contains("\n$ ls\n"));
}

#[test]
fn what_cannot_be_taken_apart_has_no_words() {
    for (agent, screen) in [
        ("codex", "Allow command?\n"),
        ("gemini", "Apply this change?\n● 1. Yes, allow once\n  2. No (esc)\n"),
        ("claude", "● Bash command\n   rm x\nDo you want to proceed?\n❯ Yes\nEsc to cancel · Tab to amend\n"),
    ] {
        if classify_with_progress(agent, screen, "", "").0 != "blocked" {
            assert_eq!(read(agent, screen, "", ""), Reading::Nothing, "{agent}");
            continue;
        }
        let Reading::Asked(q) = read(agent, screen, "", "") else {
            panic!("{agent}");
        };
        assert_eq!(*q, unknown(), "{agent}");
        assert!(q.truncated && !q.altered && q.choices.is_empty() && rows(&q).concat().is_empty());
    }
}

/// The same numbers in each run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

#[test]
fn nothing_is_invented_on_broken_screens() {
    const ODD: [&str; 14] = [
        "────────────────────",
        "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " ❯ 1. Yes",
        "  2. No",
        " ↑ 3 more lines",
        "↓",
        " │ rm x",
        "│",
        "  $ ls",
        " Bash command",
        "\u{202e}abc\u{7}",
        "ğüş 😀 日本",
        " enter to confirm · esc to cancel",
        "",
    ];
    let screens: Vec<_> = screens().into_iter().collect();
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let (mut asked, mut known) = (0, 0);
    for round in 0..6000 {
        let (name, (screen, _)) = &screens[round % screens.len()];
        let mut rows: Vec<String> = screen.lines().map(str::to_owned).collect();
        for _ in 0..=dice.roll(4) {
            let at = dice.roll(rows.len());
            match dice.roll(8) {
                0 if rows.len() > 1 => drop(rows.remove(at)),
                1 => rows.insert(at, rows[dice.roll(rows.len())].clone()),
                2 => rows.insert(at, ODD[dice.roll(ODD.len())].into()),
                3 => rows.truncate(at + 1),
                4 => drop(rows.drain(..at)),
                5 => {
                    let width = dice.roll(60);
                    rows[at] = rows[at].chars().take(width).collect();
                }
                6 => {
                    let other = dice.roll(rows.len());
                    rows.swap(at, other);
                }
                _ => {
                    let from = dice.roll(12);
                    rows[at] = rows[at].chars().skip(from).collect();
                }
            }
        }
        let broken = rows.join("\n");
        // Each program also gets the dialogs of the other one.
        for agent in ["claude-", "codex-"] {
            let Some(q) = ask(agent, &broken) else {
                continue;
            };
            asked += 1;
            known += usize::from(q.kind != Kind::Unknown);
            assert_eq!(
                invented(&q, &broken),
                None,
                "{agent} {name} round {round}\n{broken}"
            );
            assert!(q.choices.iter().filter(|c| c.marked).count() <= 1);
            assert_eq!(q.kind == Kind::Unknown, q.choices.is_empty());
        }
    }
    assert!(asked > 2000 && known > 1000, "{asked} {known}");
}

/// Rows that the agent writes: a description, a reason, a message, the text of a choice.
#[test]
fn rows_of_the_agent_make_no_other_question() {
    let screens = screens();
    let with = |name: &str, from: &str, to: &str| {
        let screen = &screens[name].0;
        assert!(screen.contains(from), "{name}");
        ask(name, &screen.replacen(from, to, 1)).unwrap()
    };
    // A number inside the text of a choice.
    let choice = "claude-choice";
    let q = with(
        choice,
        "One file, no server",
        "One file\n       2. No server",
    );
    let labels: Vec<_> = q.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels[0], "SQLite\nOne file\n2. No server");
    assert!(labels[1].starts_with("Redis\n") && labels.len() == 3);
    // A mark there: two marked ones are no list, and still a question.
    let q = with(choice, "One file, no server", "❯ One file");
    assert_eq!(q, unknown());
    // A description like the line above the command: nobody can tell where the command begins.
    let q = with(
        "claude-command",
        " Remove the build output",
        &format!("  {}", "╌".repeat(20)),
    );
    assert_eq!(q, unknown());
    // A row that looks like a turn hides nothing.
    let q = with(choice, "One file, no server", "* One file…");
    assert_eq!(q.kind, Kind::Choice);
    let name = "claude-command";
    let q = with(name, " Remove the build output", " * Removing the output…");
    assert_eq!(q.kind, Kind::Permission);
    assert_eq!(q.command, "npm run clean -- --all");
    assert!(q.detail.starts_with("* Removing the output…\n"));
    // A wrapped reason that goes on with `$`.
    let codex = "codex-command-tight";
    let q = with(
        codex,
        "Reason: Build three packages",
        "Reason: Build three packages with\n  $ ls -la",
    );
    assert!(q.command.starts_with("set -e\n") && q.detail.ends_with("\n$ ls -la"));
    // A heading in the message above.
    let ask = "  Would you like to run the following";
    let q = with(
        codex,
        ask,
        &format!("• So:\n\n{ask} command?\n\n  $ ls\n\n{ask}"),
    );
    assert_eq!(q, unknown());
}
