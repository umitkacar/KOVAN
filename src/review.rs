//! Local and GitHub reviews. Git and gh produce plain output; the renderer owns all terminal control sequences.
//! All of it only reads, but `--open`, which opens a pull request after a typed yes.
mod comments;
mod github;
mod open;

use crate::i18n::{fill, Lang, Msg};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use wait_timeout::ChildExt;

const HELP: &str = "kovan review                     Unstaged changes, and the names of new files
kovan review --staged            Staged changes
kovan review --pr NUMBER [--repo OWNER/REPO]   GitHub pull request
kovan review --prs [--repo OWNER/REPO]         Up to 50 open pull requests
kovan review --pr NUMBER --comments [--wait]   What was written about it, for the agent that opened it
kovan review --open [BRANCH]     Read a branch that is on GitHub, then open a pull request
Add --json to any review command for one JSON document without the viewer.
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
            if !is_repo(name) {
                return Err(invalid());
            }
            Some(*name)
        }
        _ => return Err(invalid()),
    };
    Ok(Source::Github { number, repo })
}

fn is_repo(name: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('-')
            && !matches!(part, "." | "..")
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
    };
    name.split_once('/')
        .is_some_and(|(owner, project)| part(owner) && part(project))
}

fn capture(cmd: &mut Command, failure: &'static str) -> io::Result<Vec<u8>> {
    match output(cmd, None, failure)? {
        (true, bytes) => Ok(bytes),
        _ => Err(io::Error::other(failure)),
    }
}

/// Whether it ended well, and what it printed.
// Drain concurrently so a large patch cannot fill the pipe and stall the child.
fn output(
    cmd: &mut Command,
    input: Option<Vec<u8>>,
    failure: &'static str,
) -> io::Result<(bool, Vec<u8>)> {
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| io::Error::other(failure))?;
    if let (Some(input), Some(mut pipe)) = (input, child.stdin.take()) {
        // One that ends without reading all of it says so by its end.
        thread::spawn(move || pipe.write_all(&input));
    }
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
    Ok((status.success(), bytes))
}

fn git() -> io::Result<Command> {
    let mut cmd = crate::tools::command("git")?;
    cmd.env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // We look at what is there and fetch nothing, also when an object is missing. An older git knows the second word alone.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args(["--no-pager", "-c", "core.fsmonitor=false"]);
    Ok(cmd)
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
    let mut cmd = crate::tools::command("gh")?;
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

#[derive(Deserialize, Serialize)]
struct Author {
    login: String,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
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
    fn summary(&self, lang: Lang) -> String {
        let nobody = Msg::ReviewNobody.text(lang);
        let author = self.author.as_ref().map_or(nobody, |a| &a.login);
        let state = match self.state.as_str() {
            _ if self.is_draft => Msg::PullDraft.text(lang),
            "OPEN" => Msg::PullOpen.text(lang),
            "CLOSED" => Msg::PullClosed.text(lang),
            "MERGED" => Msg::PullMerged.text(lang),
            other => other,
        };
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

/// Every sign that turns a line round, or that nobody sees, becomes one that everybody sees. A text may be read by an agent,
/// too, and a model reads the letters that a glass does not show.
fn clean(s: &str) -> String {
    let mut chosen = false;
    s.chars()
        .map(|c| {
            // One selector chooses the look of the sign before it. A row of them carries hidden bytes.
            let selector = matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}');
            let again = selector && chosen;
            chosen = selector;
            match c {
                '\t' => '␉',
                '\r' => '␍',
                '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}' => '�',
                '\u{ad}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{180e}'
                | '\u{200b}'
                | '\u{2060}'..='\u{2064}'
                | '\u{3164}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e007f}' => '�',
                c if again || c.is_control() => '�',
                _ => c,
            }
        })
        .collect()
}

#[derive(Serialize)]
struct ChangedFile<'a> {
    path: String,
    old_path: Option<String>,
    status: &'static str,
    binary: bool,
    hunks: Vec<Hunk<'a>>,
}

#[derive(Serialize)]
struct Hunk<'a> {
    header: &'a str,
    lines: Vec<PatchLine<'a>>,
}

#[derive(Serialize)]
struct PatchLine<'a> {
    kind: &'static str,
    text: &'a str,
}

// Git may C-quote pathnames, including octal escapes for UTF-8 bytes.
fn pathname(raw: &str) -> String {
    let Some(quoted) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return clean(raw);
    };
    let mut bytes = quoted.bytes();
    let mut path = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            path.push(byte);
            continue;
        }
        let Some(escape) = bytes.next() else {
            return clean(raw);
        };
        path.push(match escape {
            b't' => b'\t',
            b'r' => b'\r',
            b'a' | b'b' | b'f' | b'n' | b'v' => b'\n',
            b'0'..=b'3' => {
                let (Some(b @ b'0'..=b'7'), Some(c @ b'0'..=b'7')) = (bytes.next(), bytes.next())
                else {
                    return clean(raw);
                };
                (escape - b'0') * 64 + (b - b'0') * 8 + (c - b'0')
            }
            other => other,
        });
    }
    clean(&String::from_utf8_lossy(&path))
}

// Git leaves spaces unquoted. For unchanged names both header paths have
// equal width, even if a directory within the name is itself called "b".
fn header_path(header: &str) -> io::Result<String> {
    let invalid = || io::Error::other("unsupported review diff header");
    let pair = header.strip_prefix("diff --git ").ok_or_else(invalid)?;
    let middle = pair.len() / 2;
    if pair.as_bytes().get(middle) == Some(&b' ') {
        let old = pathname(&pair[..middle]);
        let new = pathname(&pair[middle + 1..]);
        if old == new {
            return Ok(new);
        }
        if let (Some((_, left)), Some((_, right))) = (old.split_once('/'), new.split_once('/')) {
            if left == right {
                return Ok(right.to_owned());
            }
        }
    }
    // Rename/copy metadata supplies both names when the paths differ.
    Ok(String::new())
}

fn changed_file(lines: &[String]) -> io::Result<ChangedFile<'_>> {
    let mut file = ChangedFile {
        path: header_path(&lines[0])?,
        old_path: None,
        status: "modified",
        binary: false,
        hunks: Vec::new(),
    };
    for line in &lines[1..] {
        if line.starts_with("@@ ") {
            file.hunks.push(Hunk {
                header: line,
                lines: Vec::new(),
            });
        } else if let Some(hunk) = file.hunks.last_mut() {
            let kind = match line.as_bytes().first() {
                Some(b' ') => "context",
                Some(b'+') => "add",
                Some(b'-') => "del",
                // Git's no-final-newline marker carries no file content.
                Some(b'\\') => continue,
                _ => return Err(io::Error::other("unsupported review hunk line")),
            };
            hunk.lines.push(PatchLine {
                kind,
                text: &line[1..],
            });
        } else if line.starts_with("new file mode ") || line == "--- /dev/null" {
            file.status = "added";
        } else if line.starts_with("deleted file mode ") || line == "+++ /dev/null" {
            file.status = "deleted";
        } else if let Some(old) = line.strip_prefix("rename from ") {
            file.old_path = Some(pathname(old));
        } else if let Some(new) = line.strip_prefix("rename to ") {
            file.path = pathname(new);
            file.status = "renamed";
        } else if let Some(new) = line.strip_prefix("copy to ") {
            file.path = pathname(new);
            file.status = "added";
        } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
            file.binary = true;
        }
    }
    if file.path.is_empty() {
        return Err(io::Error::other("unsupported review file path"));
    }
    Ok(file)
}

fn pulls(repo: Option<&str>) -> io::Result<Vec<Pull>> {
    let data = github(
        repo,
        &[
            "pr", "list", "--state", "open", "--limit", "50", "--json", FIELDS,
        ],
    )?;
    serde_json::from_slice(&data).map_err(|_| io::Error::other("unexpected GitHub PR list"))
}

fn clean_metadata(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::String(s) => *s = clean(s),
        Value::Object(map) => map.values_mut().for_each(clean_metadata),
        Value::Array(items) => items.iter_mut().for_each(clean_metadata),
        _ => {}
    }
}

fn list_json(prs: Vec<Pull>) -> io::Result<serde_json::Value> {
    let mut doc = serde_json::json!({"version": 1, "prs": serde_json::to_value(prs)?});
    clean_metadata(&mut doc);
    Ok(doc)
}

fn review_json(source: Source<'_>) -> io::Result<serde_json::Value> {
    let (kind, pr, repo) = match source {
        Source::Local(staged) => (if staged { "staged" } else { "unstaged" }, None, None),
        Source::Github {
            number: Some(n),
            repo,
        } => ("pr", Some(n), repo),
        Source::Github { number: None, repo } => return list_json(pulls(repo)?),
    };
    let view = Review::load(source, Lang::En)?;
    view.patch_json(kind, pr, repo)
}

impl Review {
    fn patch_json(
        &self,
        kind: &str,
        pr: Option<&str>,
        repo: Option<&str>,
    ) -> io::Result<serde_json::Value> {
        if self.files.first() != Some(&0) && !self.lines.is_empty() {
            return Err(io::Error::other("unsupported review diff format"));
        }
        let files = self
            .files
            .iter()
            .enumerate()
            .map(|(i, &start)| {
                let end = self.files.get(i + 1).copied().unwrap_or(self.lines.len());
                changed_file(&self.lines[start..end])
            })
            .collect::<io::Result<Vec<_>>>()?;
        let pr = pr.map(|n| n.parse::<u32>().expect("validated PR number"));
        let mut document = serde_json::json!({"version":1,"source":{"kind":kind,"pr":pr,"repo":repo},"files":files});
        if let Some(new) = &self.new {
            document["new_files"] = new.json();
        }
        Ok(document)
    }
}

struct Review {
    heading: String,
    lines: Vec<String>,
    files: Vec<usize>,
    /// What stands in place of the lines when there are none.
    nothing: Msg,
    /// Files that git does not know yet. A difference leaves them out, and they are what an agent makes most.
    new: Option<NewFiles>,
}

/// Names alone: what stands in a new file can be a key.
enum NewFiles {
    Names(Vec<String>, usize),
    Unknown,
}

impl NewFiles {
    const SHOWN: usize = 200;

    fn read(names: io::Result<Vec<u8>>) -> Self {
        // Too many for one answer, or a git that cannot say: that is not "none".
        let Ok(names) = names else {
            return Self::Unknown;
        };
        let mut all = names.split(|&b| b == 0).filter(|name| !name.is_empty());
        let shown = all.by_ref().take(Self::SHOWN);
        let shown = shown.map(|name| clean(&String::from_utf8_lossy(name)));
        let shown = shown.collect();
        Self::Names(shown, all.count())
    }

    /// The rows above the difference. None when there is nothing to say.
    fn rows(&self, lang: Lang) -> Vec<String> {
        let mut rows = match self {
            Self::Unknown => vec![Msg::ReviewNewUnknown.text(lang).to_owned()],
            Self::Names(names, _) if names.is_empty() => return Vec::new(),
            Self::Names(names, more) => {
                let count = (names.len() + more).to_string();
                let mut rows = vec![fill(Msg::ReviewNew.text(lang), &[&count])];
                rows.extend(names.iter().map(|name| format!("  {name}")));
                if *more > 0 {
                    let more = more.to_string();
                    rows.push(format!(
                        "  {}",
                        fill(Msg::ReviewNewMore.text(lang), &[&more])
                    ));
                }
                rows
            }
        };
        rows.push(String::new());
        rows
    }

    fn json(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::Value::Null,
            Self::Names(names, more) => serde_json::json!({"names":names,"more":more}),
        }
    }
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
        Ok(Self {
            heading,
            lines,
            files,
            nothing: Msg::ReviewNothing,
            new: None,
        })
    }

    /// The lines, or the one that says that there are none.
    fn shown(&self, lang: Lang) -> Vec<String> {
        let mut rows = self.new.as_ref().map_or(Vec::new(), |new| new.rows(lang));
        match self.lines.as_slice() {
            [] if rows.is_empty() => rows.push(self.nothing.text(lang).into()),
            // "No changes" below a list of new files would take the list back.
            [] => rows.push(Msg::ReviewNothingElse.text(lang).into()),
            lines => rows.extend_from_slice(lines),
        }
        rows
    }

    fn load(source: Source<'_>, lang: Lang) -> io::Result<Self> {
        match source {
            Source::Local(staged) => {
                let keys = capture(
                    git()?.args(["config", "--null", "--name-only", "--list"]),
                    "could not read Git filter names",
                )?;
                let mut cmd = git()?;
                let filtered = disable_filters(&mut cmd, &keys)?;
                cmd.args([
                    "-c",
                    "core.quotePath=false",
                    "-c",
                    "diff.suppressBlankEmpty=false",
                    "diff",
                    "--patch",
                    "--no-relative",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--submodule=short",
                    // A submodule is shown by its commit alone: no git is started in there.
                    "--ignore-submodules=dirty",
                ]);
                if staged {
                    cmd.arg("--cached");
                }
                let bytes = capture(cmd.arg("--"), "git diff failed; run inside a working tree. KOVAN lets git fetch nothing, so an object that is missing here stays missing")?;
                let kind = if staged {
                    Msg::ReviewStaged
                } else {
                    Msg::ReviewUnstaged
                };
                let mut heading = kind.text(lang).to_owned();
                if filtered {
                    heading.push_str(Msg::ReviewRaw.text(lang));
                }
                let mut view = Self::patch(heading, &bytes)?;
                if !staged {
                    let mut cmd = git()?;
                    cmd.args(["ls-files", "--others", "--exclude-standard", "-z"]);
                    // From the top, as the difference, wherever in the repository somebody stands.
                    cmd.args(["--full-name", "--", ":/"]);
                    view.new = Some(NewFiles::read(capture(&mut cmd, "")));
                }
                Ok(view)
            }
            Source::Github {
                number: Some(n),
                repo,
            } => {
                let meta = github(repo, &["pr", "view", n, "--json", FIELDS])?;
                let pr: Pull = serde_json::from_slice(&meta)
                    .map_err(|_| io::Error::other("unexpected GitHub PR metadata"))?;
                let bytes = github(repo, &["pr", "diff", n, "--color", "never"])?;
                Self::patch(pr.summary(lang), &bytes)
            }
            Source::Github { number: None, repo } => {
                let prs = pulls(repo)?;
                let count = prs.len().to_string();
                let place = repo.unwrap_or(Msg::ReviewHere.text(lang));
                Ok(Self {
                    heading: fill(Msg::ReviewPulls.text(lang), &[&count, place]),
                    lines: prs.iter().map(|pr| pr.summary(lang)).collect(),
                    files: Vec::new(),
                    nothing: Msg::ReviewNoPulls,
                    new: None,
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
pub(crate) fn clusters(s: &str) -> Vec<&str> {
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

#[derive(Clone, Copy, Eq, PartialEq)]
enum Leave {
    Quit,
    /// A question follows. Whatever is still being typed is no answer to it.
    GoOn,
}

/// What the person looks at: the first line and column, or the page of the keys.
#[derive(Clone, Copy)]
struct Look {
    top: usize,
    offset: usize,
    help: bool,
}

fn frame(
    heading: &str,
    lines: &[&str],
    look: Look,
    leave: Leave,
    lang: Lang,
    (cols, rows): (u16, u16),
) -> io::Result<Vec<u8>> {
    let width = usize::from(cols.saturating_sub(1));
    let height = usize::from(rows.saturating_sub(2).max(1));
    let mut frame = Vec::new();
    queue!(frame, Clear(ClearType::All), MoveTo(0, 0))?;
    if rows >= 3 {
        let title = format!(" KOVAN   {}/{}   {heading}", look.top + 1, lines.len());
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
    let (last_key, bar) = match leave {
        Leave::Quit => (Msg::ReviewQuitKey, Msg::ReviewBar),
        Leave::GoOn => (Msg::ReviewGoOnKey, Msg::ReviewBarGoOn),
    };
    let keys: Vec<&str> = Msg::ReviewKeys
        .text(lang)
        .lines()
        .chain([last_key.text(lang)])
        .collect();
    for i in 0..height {
        let line = if look.help {
            keys.get(i)
        } else {
            lines.get(look.top + i)
        };
        let Some(line) = line else { break };
        let y = i as u16 + u16::from(rows >= 3);
        let text = clip(line, if look.help { 0 } else { look.offset }, width);
        queue!(frame, MoveTo(0, y), Print(text.with(color(line))))?;
    }
    if rows >= 2 {
        queue!(
            frame,
            MoveTo(0, rows - 1),
            Print(clip(bar.text(lang), 0, width).on_dark_grey())
        )?;
    }
    Ok(frame)
}

/// How many lines were on the screen, counted from the first. None when the person has stopped with Ctrl-C.
fn interactive(view: &Review, leave: Leave, lang: Lang) -> io::Result<Option<usize>> {
    let lines = view.shown(lang);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let above = lines.len().saturating_sub(view.lines.len());
    let files: Vec<usize> = view.files.iter().map(|file| file + above).collect();
    let mut out = io::stdout();
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    execute!(out, EnterAlternateScreen, Hide)?;
    let (mut top, mut offset) = (0usize, 0usize);
    let mut help = false;
    let mut seen = 0;
    let longest = lines
        .iter()
        .map(|s| clusters(s).iter().map(|g| columns(g)).sum::<usize>())
        .max()
        .unwrap_or(0);
    loop {
        let (cols, rows) = terminal::size()?;
        let width = usize::from(cols.saturating_sub(1));
        let height = usize::from(rows.saturating_sub(2).max(1));
        let last = lines.len() - 1;
        if !help {
            seen = seen.max((top + height).min(last + 1));
        }
        let look = Look { top, offset, help };
        out.write_all(&frame(
            &view.heading,
            &lines,
            look,
            leave,
            lang,
            (cols, rows),
        )?)?;
        out.flush()?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return Ok(None),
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
                top = file_step(&files, top, key.code == KeyCode::Char('n'));
                offset = 0;
            }
            KeyCode::Home | KeyCode::Char('g') => top = 0,
            KeyCode::End | KeyCode::Char('G') => top = last.saturating_sub(height - 1),
            _ => continue,
        }
    }
    let since = Instant::now();
    while leave == Leave::GoOn && event::poll(Duration::from_millis(250))? {
        event::read()?;
        if since.elapsed() > Duration::from_secs(5) {
            return Err(io::Error::other("something keeps typing; nothing was done"));
        }
    }
    Ok(Some(seen))
}

pub fn run(args: &[&str]) -> io::Result<()> {
    match args {
        ["-h" | "--help"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["--open", rest @ ..] => return open::run(rest),
        ["--pr", number, rest @ ..] if rest.contains(&"--comments") => {
            return comments::run(number, rest)
        }
        _ => {}
    }
    if let Some(index) = args.iter().position(|s| *s == "--json") {
        let mut flags = args.to_vec();
        flags.remove(index);
        let result = review_json(parse(&flags)?)?;
        return writeln!(io::stdout().lock(), "{result}");
    }
    // A person at a terminal gets the words of the language that is chosen; a program behind a pipe always the same ones.
    let person = io::stdin().is_terminal() && io::stdout().is_terminal();
    let lang = if person { Lang::from_env() } else { Lang::En };
    let view = Review::load(parse(args)?, lang)?;
    if person {
        return interactive(&view, Leave::Quit, lang).map(|_| ());
    }
    let mut out = io::stdout().lock();
    writeln!(out, "KOVAN · {}", view.heading)?;
    for line in view.shown(lang) {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::untranslated;

    #[test]
    fn the_screen_has_both_languages_and_the_same_keys() {
        const NONE: [String; 0] = [];
        let said = |leave, help, nothing: Msg, lang| {
            let heading = [Msg::ReviewUnstaged, Msg::ReviewRaw].map(|msg| msg.text(lang));
            let view = Review {
                heading: heading.concat(),
                lines: Vec::new(),
                files: Vec::new(),
                nothing,
                new: None,
            };
            let look = Look {
                top: 0,
                offset: 0,
                help,
            };
            let lines = view.shown(lang);
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let drawn = frame(&view.heading, &lines, look, leave, lang, (140, 24)).unwrap();
            String::from_utf8(drawn).unwrap()
        };
        for leave in [Leave::Quit, Leave::GoOn] {
            for (help, nothing) in [
                (false, Msg::ReviewNothing),
                (false, Msg::ReviewNoPulls),
                (true, Msg::ReviewNothing),
            ] {
                let en = said(leave, help, nothing, Lang::En);
                let tr = said(leave, help, nothing, Lang::Tr);
                let names = ["PgUp", "PgDn", "Ctrl", "Git"];
                assert_eq!(untranslated(&en, &tr, &names), NONE, "{en}\n{tr}");
            }
        }
        let keys = |lang| Msg::ReviewKeys.text(lang).lines();
        assert_eq!(keys(Lang::En).count(), keys(Lang::Tr).count());
        for (en, tr) in keys(Lang::En).zip(keys(Lang::Tr)) {
            let key = |line: &str| line.split_whitespace().next().map(str::to_owned);
            assert_eq!(key(en), key(tr), "{en:?} / {tr:?}");
        }
    }

    #[test]
    fn the_state_of_a_request_has_both_languages() {
        let mut pr: Pull = serde_json::from_value(serde_json::json!({
            "number":4,"title":"fix","author":null,"isDraft":false,"state":"OPEN",
            "headRefName":"test","baseRefName":"main","additions":2,"deletions":1
        }))
        .unwrap();
        for (state, draft, en, tr) in [
            ("OPEN", false, "OPEN", "AÇIK"),
            ("CLOSED", false, "CLOSED", "KAPALI"),
            ("MERGED", false, "MERGED", "BİRLEŞTİ"),
            ("OPEN", true, "DRAFT", "TASLAK"),
            // A state that GitHub has made up since is shown as it is.
            ("QUEUED", false, "QUEUED", "QUEUED"),
        ] {
            pr.state = state.into();
            pr.is_draft = draft;
            let line = |lang| pr.summary(lang);
            assert!(line(Lang::En).starts_with(&format!("#4  {en}  fix  ·  @unknown  ")));
            assert!(line(Lang::Tr).starts_with(&format!("#4  {tr}  fix  ·  @bilinmiyor  ")));
        }
    }

    #[test]
    fn pr_patch_uses_viewer_lines_and_keeps_hunk_boundaries() {
        let patch = b"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@ fn\n--- old\n+++ new\n@@ -12 +12 @@\n-\told\r\n+diff --git a/b b/b\n\\ No newline at end of file\n";
        let view = Review::patch("PR".into(), patch).unwrap();
        let value = view
            .patch_json("pr", Some("17"), Some("owner/project"))
            .unwrap();
        assert_eq!(
            value["source"],
            serde_json::json!({"kind":"pr","pr":17,"repo":"owner/project"})
        );
        assert_eq!(value["files"].as_array().unwrap().len(), 1);
        let file = &value["files"][0];
        assert_eq!(file["path"], "a");
        assert_eq!(
            file["hunks"],
            serde_json::json!([
                {"header":"@@ -1 +1 @@ fn","lines":[{"kind":"del","text":"-- old"},{"kind":"add","text":"++ new"}]},
                {"header":"@@ -12 +12 @@","lines":[{"kind":"del","text":"␉old␍"},{"kind":"add","text":"diff --git a/b b/b"}]}
            ])
        );
    }

    #[test]
    fn pr_list_preserves_fields_and_cleans_nested_display_text() {
        let prs: Vec<Pull> = serde_json::from_value(serde_json::json!([{
            "number":4,"title":"fix\tme","author":{"login":"a","name":"b\r","id":"f"},
            "isDraft":false,"state":"OPEN","headRefName":"test","baseRefName":"main",
            "additions":1,"deletions":0
        }]))
        .unwrap();
        let doc = list_json(prs).unwrap();
        assert_eq!(doc["version"], 1);
        assert_eq!(
            doc["prs"][0]["author"],
            serde_json::json!({"login":"a","name":"b␍","id":"f"})
        );
        assert_eq!(doc["prs"][0]["title"], "fix␉me");
        assert_eq!(doc["prs"][0]["headRefName"], "test");
        assert_eq!(list_json(vec![]).unwrap()["prs"], serde_json::json!([]));
    }

    #[test]
    fn quoted_and_space_containing_paths_are_unambiguous() {
        assert_eq!(
            header_path(r#"diff --git "a/\303\251\tfile" "b/\303\251\tfile""#).unwrap(),
            "é␉file"
        );
        assert_eq!(
            header_path("diff --git a/x b/file b/x b/file").unwrap(),
            "x b/file"
        );
        assert_eq!(
            header_path("diff --git dir/name dir/name").unwrap(),
            "dir/name"
        );
    }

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
        let mut cmd = git().unwrap();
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
        assert!(disable_filters(&mut git().unwrap(), b"filter.ambiguous=name.clean\0").is_err());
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
        let line = pr.summary(Lang::En);
        assert!(line.contains("#17  DRAFT"));
        assert!(line.contains("+42 -5"));
        assert!(!line.contains('\u{202e}'));
        assert!(!line.chars().any(char::is_control));
        let open = Pull {
            is_draft: false,
            state: "OPEN\n\x1b[2J\u{202e}".into(),
            ..pr
        };
        let line = open.summary(Lang::En);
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
        assert_eq!(empty.shown(Lang::En), ["No changes."]);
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
