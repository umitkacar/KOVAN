//! Read-only local and GitHub reviews. Git and gh produce plain output;
//! the renderer owns all terminal control sequences.
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use wait_timeout::ChildExt;

const HELP: &str = "kovan review                     Unstaged changes to tracked files
kovan review --staged            Staged changes
kovan review --pr NUMBER [--repo OWNER/REPO]   GitHub pull request
kovan review --prs [--repo OWNER/REPO]         Up to 50 open pull requests
Local reviews cover the entire repository. ␉ marks a tab and ␍ marks a carriage return.
GitHub views use the configured gh CLI. Pipe output for plain text.";
const FIELDS: &str =
    "number,title,author,isDraft,state,headRefName,baseRefName,additions,deletions";
const LIMIT: usize = 4 * 1024 * 1024;

enum Source<'a> {
    Local(bool),
    Github {
        number: Option<&'a str>,
        repo: Option<&'a str>,
    },
}

fn parse<'a>(args: &[&'a str]) -> io::Result<Source<'a>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, HELP);
    let (number, rest) = match args {
        [] => return Ok(Source::Local(false)),
        ["--staged"] => return Ok(Source::Local(true)),
        ["--prs", tail @ ..] => (None, tail),
        ["--pr", n, tail @ ..]
            if n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u32>().is_ok_and(|v| v > 0) =>
        {
            (Some(*n), tail)
        }
        _ => return Err(invalid()),
    };
    let repo = match rest {
        [] => None,
        ["--repo", name] => {
            let (owner, project) = name.split_once('/').ok_or_else(invalid)?;
            for part in [owner, project] {
                if part.is_empty()
                    || part.starts_with('-')
                    || matches!(part, "." | "..")
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
                {
                    return Err(invalid());
                }
            }
            Some(*name)
        }
        _ => return Err(invalid()),
    };
    Ok(Source::Github { number, repo })
}

// Drain concurrently so a large patch cannot fill the pipe and stall the child.
fn capture(cmd: &mut Command, failure: &'static str) -> io::Result<Vec<u8>> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| io::Error::other(failure))?;
    let mut output = child.stdout.take().unwrap().take((LIMIT + 1) as u64);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut data = Vec::new();
        let read = output.read_to_end(&mut data).map(|_| data);
        let _ = tx.send(read);
    });
    let status = match child.wait_timeout(Duration::from_secs(30)) {
        Ok(Some(status)) => status,
        result => {
            let _ = child.kill();
            let _ = child.wait();
            result?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "review timed out"));
        }
    };
    let bytes = rx
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| io::Error::other("review output unavailable"))??;
    if bytes.len() > LIMIT {
        return Err(io::Error::other(
            "review exceeds 4 MiB; use git or gh directly",
        ));
    }
    if !status.success() {
        return Err(io::Error::other(failure));
    }
    Ok(bytes)
}

fn git() -> Command {
    let mut cmd = Command::new("git");
    cmd.env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["--no-pager", "-c", "core.fsmonitor=false"]);
    cmd
}

// Git's --no-ext-diff and --no-textconv do not disable clean/process filters.
// Inspect names only and override drivers for this invocation of Git.
fn disable_filters(cmd: &mut Command, keys: &[u8]) -> io::Result<bool> {
    let mut drivers = BTreeSet::new();
    for key in keys.split(|&b| b == 0) {
        let Some(rest) = key.strip_prefix(b"filter.") else {
            continue;
        };
        let invalid = || io::Error::other("cannot safely disable this Git filter name");
        let rest = std::str::from_utf8(rest).map_err(|_| invalid())?;
        let Some((driver, _)) = rest.rsplit_once('.') else {
            continue;
        };
        if driver.is_empty() || driver.contains('=') || driver.chars().any(char::is_control) {
            return Err(invalid());
        }
        drivers.insert(driver);
    }
    for driver in &drivers {
        for setting in ["clean=", "smudge=", "process=", "required=false"] {
            cmd.arg("-c").arg(format!("filter.{driver}.{setting}"));
        }
    }
    Ok(!drivers.is_empty())
}

fn github(repo: Option<&str>, args: &[&str]) -> io::Result<Vec<u8>> {
    let mut cmd = Command::new("gh");
    cmd.env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_PAGER", "cat")
        .args(args);
    if let Some(repo) = repo {
        cmd.args(["--repo", repo]);
    }
    capture(
        &mut cmd,
        "GitHub review failed; check gh, repository, access and PR number",
    )
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pull {
    number: u64,
    title: String,
    author: Option<Author>,
    is_draft: bool,
    state: String,
    head_ref_name: String,
    base_ref_name: String,
    additions: u64,
    deletions: u64,
}

impl Pull {
    fn summary(&self) -> String {
        let author = self.author.as_ref().map_or("unknown", |a| &a.login);
        let state = if self.is_draft { "DRAFT" } else { &self.state };
        format!(
            "#{}  {}  {}  ·  @{}  {} → {}  +{} -{}",
            self.number,
            clean(state),
            clean(&self.title),
            clean(author),
            clean(&self.head_ref_name),
            clean(&self.base_ref_name),
            self.additions,
            self.deletions
        )
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' => '␉',
            '\r' => '␍',
            '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => '�',
            c if c.is_control() => '�',
            _ => c,
        })
        .collect()
}

struct Review {
    heading: String,
    lines: Vec<String>,
    files: Vec<usize>,
}

impl Review {
    fn patch(heading: String, bytes: &[u8]) -> io::Result<Self> {
        let mut files = Vec::new();
        let mut lines = Vec::new();
        // A CR just before Git's LF delimiter can be part of the file's data.
        for line in String::from_utf8_lossy(bytes).split_terminator('\n') {
            if lines.len() == 120_000 {
                return Err(io::Error::other("review exceeds 120,000 lines"));
            }
            if line.starts_with("diff --") {
                files.push(lines.len());
            }
            lines.push(clean(line));
        }
        if lines.is_empty() {
            lines.push("No changes.".into());
        }
        Ok(Self {
            heading,
            lines,
            files,
        })
    }

    fn load(source: Source<'_>) -> io::Result<Self> {
        match source {
            Source::Local(staged) => {
                let keys = capture(
                    git().args(["config", "--null", "--name-only", "--list"]),
                    "could not read Git filter names",
                )?;
                let mut cmd = git();
                let filtered = disable_filters(&mut cmd, &keys)?;
                cmd.args([
                    "-c",
                    "core.quotePath=false",
                    "diff",
                    "--patch",
                    "--no-relative",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--submodule=short",
                ]);
                if staged {
                    cmd.arg("--cached");
                }
                let bytes = capture(cmd.arg("--"), "git diff failed; run inside a working tree")?;
                let mut heading = String::from(if staged { "Staged" } else { "Unstaged" });
                if filtered {
                    heading.push_str(" · Warning: Git filters disabled, raw content may differ");
                }
                Self::patch(heading, &bytes)
            }
            Source::Github {
                number: Some(n),
                repo,
            } => {
                let meta = github(repo, &["pr", "view", n, "--json", FIELDS])?;
                let pr: Pull = serde_json::from_slice(&meta)
                    .map_err(|_| io::Error::other("unexpected GitHub PR metadata"))?;
                let bytes = github(repo, &["pr", "diff", n, "--color", "never"])?;
                Self::patch(pr.summary(), &bytes)
            }
            Source::Github { number: None, repo } => {
                let data = github(
                    repo,
                    &[
                        "pr", "list", "--state", "open", "--limit", "50", "--json", FIELDS,
                    ],
                )?;
                let prs: Vec<Pull> = serde_json::from_slice(&data)
                    .map_err(|_| io::Error::other("unexpected GitHub PR list"))?;
                let mut lines: Vec<_> = prs.iter().map(Pull::summary).collect();
                if lines.is_empty() {
                    lines.push("No open pull requests.".into());
                }
                let heading = format!(
                    "Open pull requests · {} shown · {}",
                    prs.len(),
                    repo.unwrap_or("current repository")
                );
                Ok(Self {
                    heading,
                    lines,
                    files: Vec::new(),
                })
            }
        }
    }
}

fn regional_indicator(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// User-perceived characters, close to extended grapheme clusters: a base with its
/// combining marks, variation selectors and skin tones, a ZWJ sequence, or a pair of
/// regional indicators (a flag) (#79). Not covered: conjoining Hangul L+L jamo.
fn clusters(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut prev, mut indicators) = (0, None, 0);
    for (i, c) in s.char_indices() {
        let joins = prev.is_some()
            && (c.width() == Some(0)
                || prev == Some('\u{200D}')
                || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
                || (regional_indicator(c) && indicators % 2 == 1));
        if !joins && i > start {
            out.push(&s[start..i]);
            start = i;
        }
        indicators = match (regional_indicator(c), joins) {
            (true, true) => indicators + 1,
            (true, false) => 1,
            _ => 0,
        };
        prev = Some(c);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// Terminal columns of one cluster. A control character counts zero columns, as before.
fn columns(glyph: &str) -> usize {
    if glyph.chars().any(|c| c.width().is_none()) {
        glyph.chars().filter_map(|c| c.width()).sum()
    } else {
        glyph.width()
    }
}

// Use terminal columns for both edges and never split a user-perceived character.
// An intersected wide glyph leaves a blank cell on the left so the following
// columns keep their alignment.
fn clip(s: &str, mut skip: usize, mut width: usize) -> String {
    let mut out = String::new();
    for glyph in clusters(s) {
        let size = columns(glyph);
        if skip > 0 {
            if size > skip && width > 0 {
                out.push(' ');
                width -= 1;
            }
            skip = skip.saturating_sub(size);
        } else if size > width {
            break;
        } else if size != 0 || !out.is_empty() {
            out.push_str(glyph);
            width -= size;
        }
    }
    out
}

fn color(s: &str) -> Color {
    let n = if s.starts_with("diff --") {
        221
    } else if s.starts_with("@@") {
        117
    } else if s.starts_with('+') {
        121
    } else if s.starts_with('-') {
        210
    } else {
        252
    };
    Color::AnsiValue(n)
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn file_step(files: &[usize], top: usize, next: bool) -> usize {
    if next {
        files.iter().copied().find(|&i| i > top).unwrap_or(top)
    } else {
        files.iter().rev().copied().find(|&i| i < top).unwrap_or(0)
    }
}

fn interactive(view: Review) -> io::Result<()> {
    let mut out = io::stdout();
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    execute!(out, EnterAlternateScreen, Hide)?;
    let (mut top, mut offset) = (0usize, 0usize);
    let mut help = false;
    let longest = view
        .lines
        .iter()
        .map(|s| clusters(s).iter().map(|g| columns(g)).sum::<usize>())
        .max()
        .unwrap_or(0);
    loop {
        let (cols, rows) = terminal::size()?;
        let width = usize::from(cols.saturating_sub(1));
        let height = usize::from(rows.saturating_sub(2).max(1));
        let last = view.lines.len() - 1;
        let mut frame = Vec::new();
        queue!(frame, Clear(ClearType::All), MoveTo(0, 0))?;
        if rows >= 3 {
            let title = format!(" KOVAN   {}/{}   {}", top + 1, last + 1, view.heading);
            queue!(
                frame,
                Print(
                    clip(&title, 0, width)
                        .black()
                        .on(Color::AnsiValue(221))
                        .bold()
                )
            )?;
        }
        let hints = [
            "j/k, arrows    scroll",
            "PgUp/PgDn      page",
            "h/l, ←/→       pan",
            "n/p            next/previous file",
            "g/G            first/last line",
            "?              toggle keys",
            "q, Esc         quit",
        ];
        for i in 0..height {
            let line = if help {
                hints.get(i).copied()
            } else {
                view.lines.get(top + i).map(String::as_str)
            };
            let Some(line) = line else { break };
            let y = i as u16 + u16::from(rows >= 3);
            let text = clip(line, if help { 0 } else { offset }, width);
            queue!(frame, MoveTo(0, y), Print(text.with(color(line))))?;
        }
        if rows >= 2 {
            let bar = " j/k Scroll   h/l Pan   n/p File   ? Keys   q Quit";
            queue!(
                frame,
                MoveTo(0, rows - 1),
                Print(clip(bar, 0, width).on_dark_grey())
            )?;
        }
        out.write_all(&frame)?;
        out.flush()?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('?') => help = !help,
            _ if help => continue,
            KeyCode::Char('j') | KeyCode::Down => top = (top + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => top = top.saturating_sub(1),
            KeyCode::PageDown => top = (top + height).min(last),
            KeyCode::PageUp => top = top.saturating_sub(height),
            KeyCode::Char('h') | KeyCode::Left => offset = offset.saturating_sub(8),
            KeyCode::Char('l') | KeyCode::Right => {
                offset = (offset + 8).min(longest.saturating_sub(width))
            }
            KeyCode::Char('n') | KeyCode::Char('p') => {
                top = file_step(&view.files, top, key.code == KeyCode::Char('n'));
                offset = 0;
            }
            KeyCode::Home | KeyCode::Char('g') => top = 0,
            KeyCode::End | KeyCode::Char('G') => top = last.saturating_sub(height - 1),
            _ => continue,
        }
    }
    Ok(())
}

pub fn run(args: &[&str]) -> io::Result<()> {
    if matches!(args, ["-h" | "--help"]) {
        println!("{HELP}");
        return Ok(());
    }
    let view = Review::load(parse(args)?)?;
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        return interactive(view);
    }
    let mut out = io::stdout().lock();
    writeln!(out, "KOVAN · {}", view.heading)?;
    for line in view.lines {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_one_read_only_source() {
        assert!(matches!(parse(&[]), Ok(Source::Local(false))));
        assert!(matches!(parse(&["--staged"]), Ok(Source::Local(true))));
        assert!(matches!(
            parse(&["--pr", "23", "--repo", "team/repo-kit"]),
            Ok(Source::Github {
                number: Some("23"),
                repo: Some("team/repo-kit")
            })
        ));
        assert!(matches!(
            parse(&["--prs"]),
            Ok(Source::Github {
                number: None,
                repo: None
            })
        ));
    }

    #[test]
    fn rejects_malformed_numbers_repositories_and_extra_arguments() {
        for args in [
            &["--pr", "--web"][..],
            &["--pr", "0"],
            &["--pr", "3\n4"],
            &["--pr", "4294967296"],
            &["--prs", "--repo", "team/repo/path"],
            &["--prs", "--repo", "a/.."],
            &["--prs", "--repo", "-R/abc"],
            &["--prs", "--repo", "team/project\n"],
            &["--staged", "--repo", "team/project"],
            &["--staged", "--prs"],
            &["--pr", "123", "--web"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn local_review_disables_monitor_and_all_configured_filter_drivers() {
        let mut cmd = git();
        assert!(!disable_filters(&mut cmd, b"core.fsmonitor\0").unwrap());
        assert!(disable_filters(
            &mut cmd,
            b"filter.lfs.clean\0filter.lfs.process\0filter.team.doc.required\0"
        )
        .unwrap());
        let args: Vec<_> = cmd.get_args().map(|s| s.to_str().unwrap()).collect();
        assert!(args.contains(&"core.fsmonitor=false"));
        for driver in ["lfs", "team.doc"] {
            for setting in ["clean=", "smudge=", "process=", "required=false"] {
                let key = format!("filter.{driver}.{setting}");
                assert_eq!(args.iter().filter(|arg| **arg == key).count(), 1);
            }
        }
        assert!(disable_filters(&mut git(), b"filter.ambiguous=name.clean\0").is_err());
    }

    #[test]
    fn sanitizes_control_sequences_from_metadata_and_patches() {
        let review = Review::patch("Test".into(), b"+\x1b]2;test\x07\rfoo\n").unwrap();
        assert!(!review.lines[0].chars().any(char::is_control));
        let pr: Pull = serde_json::from_str(
            r#"{
            "number": 17, "title":"a\n\u001b[2J\u202eb", "author":null,
            "state":"OPEN", "isDraft":true, "headRefName":"test","baseRefName":"main",
            "additions":42, "deletions":5
        }"#,
        )
        .unwrap();
        let line = pr.summary();
        assert!(line.contains("#17  DRAFT"));
        assert!(line.contains("+42 -5"));
        assert!(!line.contains('\u{202e}'));
        assert!(!line.chars().any(char::is_control));
        let open = Pull {
            is_draft: false,
            state: "OPEN\n\x1b[2J\u{202e}".into(),
            ..pr
        };
        let line = open.summary();
        assert!(line.contains("#17  OPEN"));
        assert!(!line.contains('\u{202e}'));
        assert!(!line.chars().any(char::is_control));
    }

    #[test]
    fn patch_distinguishes_tabs_spaces_and_carriage_returns() {
        let patch = b"-\t@echo hello\n+ @echo hello\n-abc\r\n+abc\n";
        let view = Review::patch(String::new(), patch).unwrap();
        assert_eq!(
            view.lines,
            ["-␉@echo hello", "+ @echo hello", "-abc␍", "+abc"]
        );
    }

    #[test]
    fn file_navigation_ignores_diff_like_added_text_and_handles_empty_patch() {
        let patch = b"diff --git a/a b/a\n+diff --git a/b b/b\n context\ndiff --git a/c b/c\n";
        let view = Review::patch(String::new(), patch).unwrap();
        assert_eq!(view.files, [0, 3]);
        assert_eq!(file_step(&view.files, 0, true), 3);
        assert_eq!(file_step(&view.files, 3, false), 0);
        assert_eq!(file_step(&view.files, 3, true), 3);
        let empty = Review::patch(String::new(), b"").unwrap();
        assert_eq!(empty.lines, ["No changes."]);
        assert_eq!(file_step(&empty.files, 0, false), 0);
    }

    #[test]
    fn horizontal_pan_preserves_display_columns() {
        assert_eq!(clip("a界ç", 0, 2), "a");
        assert_eq!(clip("a界ç", 1, 2), "界");
        assert_eq!(clip("a界ç", 2, 2), " ç");
        assert_eq!(clip("a界ç", 3, 2), "ç");
        assert_eq!(clip("e\u{301}çi", 0, 2), "e\u{301}ç");
        assert_eq!(clip("日", 0, 0), "");
        // #79: a ZWJ family, a flag and an emoji with VS16 stay whole at the edge.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(clusters(&format!("a{family}b")), ["a", family, "b"]);
        assert_eq!(clip(&format!("a{family}b"), 0, 3), format!("a{family}"));
        assert_eq!(clip(&format!("a{family}b"), 0, 2), "a");
        assert_eq!(clip(&format!("a{family}b"), 1, 2), family);
        assert_eq!(clip(&format!("a{family}b"), 2, 2), " b");
        let flag = "\u{1F1F9}\u{1F1F7}";
        assert_eq!(clusters(&format!("{flag}{flag}")), [flag, flag]);
        assert_eq!(clip(&format!("{flag}{flag}"), 0, 3), flag);
        let heart = "\u{2764}\u{FE0F}";
        assert_eq!(clip(&format!("x{heart}y"), 0, 3), format!("x{heart}"));
        assert_eq!(clip("\u{1F44D}\u{1F3FD}z", 0, 2), "\u{1F44D}\u{1F3FD}");
        // A control character keeps its old zero width and stays apart.
        assert_eq!(clusters("a\tb"), ["a", "\t", "b"]);
        assert_eq!(clip("a\tb", 0, 1), "a\t");
    }
}
