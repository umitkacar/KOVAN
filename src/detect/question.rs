//! What an agent asks, taken from its own screen.
//!
//! Every row of an answer stands on the screen as it is there, without the margin and the frame of the dialog. What cannot be
//! taken apart with certainty is an `unknown` question without words. The text above a dialog and the text inside it come from
//! the agent, so a dialog is read from its last row upwards: there the program itself always writes last.
use super::{canonical_agent, classify_with_progress, claude_capture};
use crate::mux::clean;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Bytes of one field.
const LIMIT: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Permission,
    Choice,
    Start,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Choice {
    pub n: Option<u32>,
    pub label: String,
    pub marked: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Question {
    pub hash: String,
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub command: String,
    pub choices: Vec<Choice>,
    /// Only from the record of a hook.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<u64>,
    pub truncated: bool,
    pub altered: bool,
    pub source: &'static str,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Reading {
    /// The program shows an older part of itself. A question can wait behind that.
    Hidden,
    Nothing,
    Asked(Box<Question>),
}

/// The rows of a dialog, before anything is replaced or cut.
struct Dialog {
    kind: Kind,
    title: Vec<String>,
    detail: Vec<String>,
    command: Vec<String>,
    choices: Vec<Choice>,
    truncated: bool,
}

/// The words of the last rows of a dialog, in lower case.
const FOOTERS: [&str; 13] = [
    "enter to ",
    "enter continue",
    "press enter to ",
    "tab to ",
    "tab/arrow ",
    "space to ",
    "esc to ",
    "arrow keys ",
    "arrows to ",
    "↑/↓ to ",
    "↑↓ to ",
    "←/→ to ",
    "ctrl+g to edit",
];
const CLAUDE_START: [&str; 7] = [
    "Trust this folder?",
    "Do you trust the files in this folder?",
    "Quick safety check",
    "Accessing workspace",
    "Detected a custom API key",
    "New MCP server found",
    "Choose the text style",
];
/// The first words only: a narrow pane wraps the rest.
const CODEX_HEADINGS: [(&str, Kind); 9] = [
    ("Would you like to run the following", Kind::Permission),
    ("Would you like to make the following", Kind::Permission),
    ("Would you like to grant these", Kind::Permission),
    ("Would you like to send input", Kind::Permission),
    ("Do you want to approve network", Kind::Permission),
    ("Welcome to Codex,", Kind::Start),
    ("You are in ", Kind::Start),
    ("Folder access", Kind::Start),
    ("Update available", Kind::Start),
];

/// `screen` as tmux gives it, for Claude Code with its attributes. `progress` as in `classify_with_progress`.
pub fn read(agent: &str, screen: &str, title: &str, progress: &str) -> Reading {
    let (state, mut rule) = classify_with_progress(agent, screen, title, progress);
    if matches!(rule.as_str(), "codex_scrolled" | "transcript_viewer") {
        return Reading::Hidden;
    }
    let claude = match canonical_agent(agent) {
        Some("claude") => true,
        Some("codex") => false,
        _ if state == "blocked" => return Reading::Asked(Box::new(unknown())),
        _ => return Reading::Nothing,
    };
    let plain = screen.replace('\r', "");
    let plain = if claude {
        claude_capture::screen(&plain).text
    } else {
        plain
    };
    let rows: Vec<&str> = plain.lines().map(str::trim_end).collect();
    if state != "blocked" {
        // Some dialogs are known by no rule for the state: several answers, a new server, a short last row in a narrow pane.
        // They count when the whole dialog is one that is known here. A title alone does not speak against them.
        rule = classify_with_progress(agent, screen, "", "").1;
        // In a narrow pane the marked choice of Codex looks like a draft.
        // A row of the agent inside the dialog can look like a turn or like a draft. It takes no known dialog away.
        let known = if claude {
            claude_known(&rows)
        } else {
            rule == "composer_has_text"
        };
        if rule != "no_match" && !known {
            return Reading::Nothing;
        }
    }
    let dialog = if claude {
        claude_dialog(&rows, &rule).filter(|d| {
            let head = d.title.first().map_or("", String::as_str);
            state == "blocked" || known_head(head)
        })
    } else {
        codex_dialog(&rows)
    };
    match dialog {
        Some(dialog) => Reading::Asked(Box::new(finish(dialog))),
        None if state == "blocked" || stands(&rows, claude) => Reading::Asked(Box::new(unknown())),
        None => Reading::Nothing,
    }
}

/// A known dialog stands at the end of the screen, also when it cannot be taken apart.
fn stands(rows: &[&str], claude: bool) -> bool {
    if claude {
        return claude_known(rows);
    }
    footer(rows, false).is_some_and(|(end, _)| {
        rows[..end].iter().any(|r| {
            let words = r.trim_start();
            indent(r) == 2
                && (numbered_page(words)
                    || CODEX_HEADINGS.iter().any(|(h, _)| words.starts_with(h)))
        })
    })
}

fn known_head(heading: &str) -> bool {
    // The last one stands below a line of its own, with the plan above it.
    let heads = [
        "Ask ",
        "Bash command",
        "Tool use",
        "Edit file",
        "Create file",
        "Fetch",
        "Ready to code?",
        "Would you like to proceed?",
    ];
    heads.iter().any(|s| heading.starts_with(s)) || starts(heading)
}

/// The same for the state: `screen` without attributes.
pub(super) fn claude_waits(screen: &str) -> bool {
    claude_known(&screen.lines().map(str::trim_end).collect::<Vec<_>>())
}

/// A dialog of Claude Code with a known heading below its frame, and its last rows at the end of the screen.
fn claude_known(rows: &[&str]) -> bool {
    // A sentence of the agent says "Press enter to …". The last row of a dialog does not.
    let Some((end, _)) = footer(rows, true).filter(|(_, words)| !words.starts_with("press "))
    else {
        return false;
    };
    let top = rows[..end].iter().rposition(|r| frame(r));
    top.and_then(|n| rows[n + 1..end].iter().find(|r| !r.is_empty()))
        .is_some_and(|r| known_head(r.trim_start()))
}

fn unknown() -> Question {
    finish(Dialog {
        kind: Kind::Unknown,
        title: Vec::new(),
        detail: Vec::new(),
        command: Vec::new(),
        choices: Vec::new(),
        truncated: true,
    })
}

/// Without the marks that `clean` replaces, and without characters that nobody sees or that look like a blank. The two joiners
/// U+200C and U+200D stay: writing needs them, and emoji.
fn visible(row: &str) -> String {
    let hidden = |c| {
        matches!(
            c,
            '\u{ad}' | '\u{200b}' | '\u{2060}' | '\u{feff}' | '\u{3164}' | '\u{2800}' | '\u{e0000}'
                ..='\u{e007f}'
        )
    };
    clean(row).replace(hidden, "\u{fffd}")
}

fn finish(dialog: Dialog) -> Question {
    let (mut truncated, mut altered) = (dialog.truncated, false);
    let mut field = |text: String| {
        let mut shown = text.split('\n').map(visible).collect::<Vec<_>>().join("\n");
        altered |= shown != text;
        if shown.len() > LIMIT {
            truncated = true;
            let end = (0..=LIMIT).rev().find(|n| shown.is_char_boundary(*n));
            shown.truncate(end.unwrap_or(0));
        }
        shown
    };
    let title = field(dialog.title.join("\n"));
    let detail = field(dialog.detail.join("\n"));
    let command = field(dialog.command.join("\n"));
    let choices: Vec<Choice> = dialog
        .choices
        .into_iter()
        .map(|c| Choice {
            label: field(c.label),
            ..c
        })
        .collect();
    Question {
        hash: hash(dialog.kind, &title, &detail, &command, &choices),
        kind: dialog.kind,
        title,
        detail,
        command,
        choices,
        since_ms: None,
        truncated,
        altered,
        source: "screen",
    }
}

/// Each part with its length before it, so that no two questions share their bytes.
fn hash(kind: Kind, title: &str, detail: &str, command: &str, choices: &[Choice]) -> String {
    let kind = match kind {
        Kind::Permission => "permission",
        Kind::Choice => "choice",
        Kind::Start => "start",
        Kind::Unknown => "unknown",
    };
    let mut all = Sha256::new();
    let labels = choices.iter().map(|c| c.label.as_str());
    for part in [kind, title, detail, command].into_iter().chain(labels) {
        all.update(format!("{}:", part.len()));
        all.update(part);
    }
    format!("{:x}", all.finalize())
}

fn indent(row: &str) -> usize {
    row.chars().take_while(|c| *c == ' ').count()
}

/// The row without a margin of at most `margin` cells.
fn inside(row: &str, margin: usize) -> &str {
    &row[indent(row).min(margin)..]
}

/// A frame of the program: it begins in the first column, where no text of a dialog of Claude Code does.
fn frame(row: &str) -> bool {
    row.starts_with("───") && row.ends_with('─') || row.starts_with("▔▔▔")
}

/// A line of the program between two parts of a dialog, at exactly this column.
fn divider(row: &str, column: usize) -> bool {
    let line = row.trim_start();
    indent(row) == column && line.chars().count() >= 10 && line.chars().all(|c| c == '╌')
}

/// The program says itself that rows are left out: `↑ 49 more lines`, `↓`, `[… 65 lines] ^a view all`, `… +3 lines`.
fn left_out(row: &str) -> bool {
    let row = row.trim();
    let counted = |rest: &str| {
        let rest = rest.trim_start_matches([' ', '+']);
        let word = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        word.len() < rest.len()
            && [" more", " line", " row"]
                .iter()
                .any(|w| word.starts_with(w))
    };
    matches!(row, "↑" | "↓")
        || row
            .strip_prefix(['↑', '↓', '…'])
            .or(row.strip_prefix("[…"))
            .is_some_and(counted)
}

/// The row without the arrow at its right end: a part of the dialog that can be scrolled goes on there.
fn scrolls(row: &str) -> Option<&str> {
    let text = row.strip_suffix(['↑', '↓'])?;
    text.ends_with("  ").then(|| text.trim_end())
}

/// The number of a choice, the column of the number, whether it is marked, and its first row.
fn numbered(row: &str) -> Option<(u32, usize, bool, &str)> {
    let start = row.trim_start();
    let rest = start.strip_prefix(['❯', '›', '>']);
    let marked = rest.is_some();
    let rest = rest.unwrap_or(start).trim_start();
    let (digits, label) = rest.split_once('.')?;
    if digits.is_empty()
        || digits.len() > 3
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || !(label.is_empty() || label.starts_with(' '))
    {
        return None;
    }
    let column = row[..row.len() - rest.len()].chars().count();
    Some((digits.parse().ok()?, column, marked, label.trim_start()))
}

/// The first of the last rows, and all of them in lower case as one line.
fn footer(rows: &[&str], claude: bool) -> Option<(usize, String)> {
    let found = |end: usize| {
        let end = rows[..end].iter().rposition(|r| !r.is_empty())? + 1;
        let first = (end.saturating_sub(4)..end)
            .rev()
            .take_while(|n| {
                let row = rows[*n];
                !row.is_empty() && !frame(row) && !left_out(row) && numbered(row).is_none()
            })
            .filter(|n| {
                let row = rows[*n].trim_start().to_lowercase();
                FOOTERS.iter().any(|words| row.starts_with(words))
            })
            .last()?;
        let words = rows[first..end]
            .iter()
            .map(|r| r.trim())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let ends: &[&str] = if claude {
            &[
                "esc to cancel",
                "esc to reject",
                "esc to decline",
                "enter to continue",
            ]
        } else {
            &[
                "enter to confirm",
                "enter to submit",
                "enter to continue",
                "enter continue",
            ]
        };
        ends.iter()
            .any(|e| words.contains(e))
            .then_some((first, words))
    };
    // Below the dialog a session with a name has one more line with that name.
    found(rows.len()).or_else(|| found(rows.iter().rposition(|r| claude && frame(r))?))
}

/// The choices that end above `end`: the first row of the first one, all of them, and whether rows were left out.
fn choices(rows: &[&str], end: usize) -> Option<(usize, Vec<Choice>, bool)> {
    let mut cut = false;
    let mut last = end;
    while last > 0 && (rows[last - 1].is_empty() || left_out(rows[last - 1])) {
        cut |= !rows[last - 1].is_empty();
        last -= 1;
    }
    let (first, mut found) = numbered_choices(rows, last).or_else(|| marked_choices(rows, last))?;
    for choice in &mut found {
        cut |= choice.label.lines().any(left_out);
    }
    (found.iter().filter(|c| c.marked).count() <= 1).then_some((first, found, cut))
}

/// Upwards from the last number to 1, all of them in one column. Nothing above the 1 is a choice, whatever it looks like.
fn numbered_choices(rows: &[&str], end: usize) -> Option<(usize, Vec<Choice>)> {
    let mut next: Option<(u32, usize)> = None;
    let mut first = None;
    for n in (0..end).rev() {
        let row = rows[n];
        match (numbered(row), next) {
            (Some((number, column, ..)), None) if number > 0 => next = Some((number, column)),
            (Some((number, column, ..)), Some((below, at)))
                if number + 1 == below && column.abs_diff(at) <= 1 =>
            {
                next = Some((number, column));
            }
            _ => {
                // Further rows of a choice, a gap, or a line between two choices.
                let at = next.map_or(1, |(_, at)| at);
                let marked = row.trim_start().starts_with(['❯', '›']);
                if !row.is_empty() && !frame(row) && indent(row) <= at && !marked {
                    return None;
                }
                continue;
            }
        }
        if next.is_some_and(|(number, _)| number == 1) {
            first = Some(n);
            break;
        }
    }
    let first = first?;
    // The agent writes the further rows of a choice. One that begins with the next number stands further in.
    let numbers = numbered(rows[first])?.1;
    let mut found: Vec<Choice> = Vec::new();
    let mut boxes = None;
    let mut want = 1;
    for row in &rows[first..end] {
        if let Some((number, column, marked, label)) =
            numbered(row).filter(|c| c.0 == want && c.1.abs_diff(numbers) <= 1)
        {
            want += 1;
            // `[ ] Label`: several can be taken, and the row that sends them has no number.
            boxes = (label.starts_with('[') && label.chars().nth(2) == Some(']'))
                .then_some(column + 3)
                .or(boxes);
            found.push(Choice {
                n: Some(number),
                label: label.to_owned(),
                marked,
            });
            continue;
        }
        if row.is_empty() || frame(row) {
            continue;
        }
        let text = row.trim_start();
        let marked = text.strip_prefix(['❯', '›']);
        if marked.is_some() || boxes == Some(indent(row)) {
            found.push(Choice {
                n: None,
                label: marked.unwrap_or(text).trim_start().to_owned(),
                marked: marked.is_some(),
            });
        } else {
            let label = &mut found.last_mut()?.label;
            label.push('\n');
            label.push_str(text);
        }
    }
    Some((first, found))
}

/// Choices without numbers: a block of rows in one column, exactly one of them marked.
fn marked_choices(rows: &[&str], end: usize) -> Option<(usize, Vec<Choice>)> {
    // The column of the text, behind the mark and behind a tick.
    let column = |row: &str| {
        let text = row.trim_start_matches(['❯', '›', '✔', ' ']);
        row[..row.len() - text.len()].chars().count()
    };
    let is_marked = |row: &str| row.trim_start().starts_with(['❯', '›']);
    let top = rows[..end]
        .iter()
        .rposition(|r| r.is_empty())
        .map_or(0, |n| n + 1);
    let mark = (top..end).find(|n| is_marked(rows[*n]))?;
    let at = column(rows[mark]);
    let first = (top..=mark)
        .rev()
        .take_while(|n| column(rows[*n]) >= at)
        .last()?;
    // Such a row can go on in the same column. It does only where the next word had no room.
    let width = rows[..first]
        .iter()
        .rev()
        .find(|r| frame(r))
        .map(|r| r.chars().count());
    let goes_on = |n: usize| {
        let row = rows[n].trim_start();
        let word = row.split(' ').next().unwrap_or_default().chars().count();
        n > first
            && !is_marked(rows[n])
            && row.starts_with(char::is_lowercase)
            && width.is_some_and(|w| rows[n - 1].chars().count() + 1 + word + 2 > w)
    };
    // A list with numbers that did not hold as one is no list without them.
    if rows[first..end].iter().any(|r| numbered(r).is_some()) {
        return None;
    }
    let mut found: Vec<Choice> = Vec::new();
    for (n, row) in rows.iter().enumerate().take(end).skip(first) {
        let text = row.trim_start();
        if column(row) == at && !goes_on(n) {
            found.push(Choice {
                n: None,
                label: text.trim_start_matches(['❯', '›']).trim_start().to_owned(),
                marked: is_marked(row),
            });
        } else if column(row) >= at {
            let label = &mut found.last_mut()?.label;
            label.push('\n');
            label.push_str(text);
        } else {
            return None;
        }
    }
    (found.len() > 1).then_some((first, found))
}

fn starts(heading: &str) -> bool {
    CLAUDE_START.iter().any(|s| heading.starts_with(s))
}

/// Claude Code draws a bar before rows that it has wrapped or that hold several lines.
fn unbar(rows: &[&str], margin: usize) -> Vec<String> {
    let bar = |row: &str| inside(row, margin) == "│" || inside(row, margin).starts_with("│ ");
    let mut out = Vec::new();
    for part in rows.chunk_by(|a, b| bar(a) == bar(b)) {
        let framed = part.len() > 1 && bar(part[0]);
        out.extend(part.iter().map(|row| {
            let row = inside(row, margin);
            let row = if framed { &row["│".len()..] } else { row };
            if framed { inside(row, 1) } else { row }.to_owned()
        }));
    }
    out
}

fn claude_dialog(rows: &[&str], rule: &str) -> Option<Dialog> {
    let theme = rule == "claude_theme_setup";
    let (end, words) = footer(rows, true)?;
    let end = if theme {
        // An example of the colours stands between the choices and the last row.
        rows[..end].iter().position(|r| divider(r, 1))?
    } else {
        end
    };
    let (first, choices, cut) = choices(rows, end)?;
    let top = if theme {
        rows[..first]
            .iter()
            .rposition(|r| r.trim_start().starts_with("Choose the text style"))
    } else {
        let below = |n: usize| rows[n + 1..first].iter().find(|r| !r.is_empty());
        let mut frames = (0..first).rev().filter(|n| frame(rows[*n]));
        let last = frames.next();
        // The question below a plan can have a line of its own. The plan is above it, or higher than the screen.
        if last
            .and_then(below)
            .is_some_and(|r| r.trim_start() == "Would you like to proceed?")
        {
            frames.find(|n| below(*n).is_some_and(|r| r.trim_start() == "Ready to code?"))
        } else {
            last
        }
        .map(|n| n + 1)
    };
    // Without its upper line the dialog is higher than the screen, unless there is a conversation above it.
    let whole = top.is_some();
    let body = &rows[top.unwrap_or(0)..first];
    if !whole
        && body
            .iter()
            .any(|r| r.starts_with(['●', '❯', '>', '⎿', '✻', '∷']))
    {
        return None;
    }
    let text = |r: &&&str| !r.is_empty() && !r.trim_start().starts_with(['╌', '─']);
    let margin = body.iter().filter(text).map(|r| indent(r)).min()?;
    let begin = body.iter().position(|r| !r.is_empty())?;
    let last = body.iter().rposition(|r| !r.is_empty())?;
    let asking = |r: &str| {
        let row = r.trim_start();
        row.starts_with("Do you want to ") || row.starts_with("Would you like to ")
    };
    let line = |n: usize| divider(body[n], 0) || divider(body[n], 2);
    // A narrow pane wraps the row that asks.
    let ask = (last.saturating_sub(3)..=last)
        .rev()
        .take_while(|n| !body[*n].is_empty() && !line(*n))
        .find(|n| asking(body[*n]))
        .unwrap_or(last);
    // Claude Code writes the hint of a key at the right end of a heading.
    let head = body[begin].trim_start();
    let head = head
        .split_once("   ")
        .filter(|(_, r)| r.trim_start().starts_with("ctrl+"))
        .map_or(head, |(h, _)| h);
    let tool = words.contains("to select") || words.contains("to toggle");
    let start = !tool && whole && starts(head) || words.contains("esc to decline");
    // The heading is one row. Where a gap follows it, it can have been wrapped.
    let title = if !whole {
        ask..last + 1
    } else if start && !theme || tool {
        let gap = (begin..body.len()).find(|n| body[*n].is_empty() || line(*n));
        begin..gap.unwrap_or(body.len())
    } else {
        begin..begin + 1
    };
    // Two lines of the program set the command apart.
    let lines: Vec<usize> = (begin..body.len()).filter(|n| line(*n)).collect();
    if head.starts_with("Bash command") && lines.len() > 2 {
        return None;
    }
    let command = match lines[..] {
        [from, to] if whole && head.starts_with("Bash command") => from + 1..to,
        _ => 0..0,
    };
    let inner = match lines[..] {
        [from, to] => from + 1..to,
        _ => 0..0,
    };
    let detail: Vec<&str> = (0..body.len())
        .filter(|n| !title.contains(n) && !command.contains(n) && !line(*n))
        .filter(|n| !body[*n].is_empty() || inner.contains(n))
        .map(|n| scrolls(body[n]).unwrap_or(body[n]))
        // The line above the question of a plan.
        .filter(|r| !(r.len() >= 30 && r.trim_start().chars().all(|c| c == '─')))
        .collect();
    let asks = body[ask].trim_start();
    let yes = choices.first().is_some_and(|c| c.label.starts_with("Yes"));
    let kind = if start {
        Kind::Start
    } else if crate::i18n::is_permission("blocked", rule)
        || !tool && yes && (asks.starts_with("Do you want to ") || head.starts_with("Tool use"))
    {
        Kind::Permission
    } else {
        Kind::Choice
    };
    Some(Dialog {
        kind,
        // A dialog that begins with the row that asks has lost what it asks about.
        truncated: cut
            || !whole
            || lines.len() == 1
            || ask == begin && !start && asking(head)
            || body.iter().any(|r| left_out(r) || scrolls(r).is_some()),
        title: title
            .map(|n| {
                if n == begin {
                    head
                } else {
                    body[n].trim_start()
                }
                .to_owned()
            })
            .collect(),
        detail: unbar(&detail, margin),
        command: unbar(&body[command], margin),
        choices,
    })
}

fn codex_dialog(rows: &[&str]) -> Option<Dialog> {
    let (end, words) = footer(rows, false)?;
    // The last row tells which dialog it is. The agent can have written the heading of another one above it.
    let kind = if words.contains("enter to submit") {
        Kind::Choice
    } else if words.contains("enter to confirm") {
        Kind::Permission
    } else {
        Kind::Start
    };
    let (first, choices, mut cut) = choices(rows, end)?;
    // A choice that does not fit is left out without a word. Only the gap below the choices is missing then.
    let declines = choices
        .last()
        .is_some_and(|c| c.label.starts_with("No, ") && c.label.ends_with("(esc)"));
    cut |= !rows[end - 1].is_empty() && !declines;
    // Text of a dialog never begins in the first column. The first heading counts: a command can hold the same words.
    let text = |r: &str| r.trim_start_matches(['>', '✨', ' ']).to_owned();
    let is_head = |r: &str| {
        let words = text(r);
        let known = |(heading, of): &(&str, Kind)| *of == kind && words.starts_with(heading);
        match kind {
            Kind::Start => CODEX_HEADINGS.iter().any(known),
            Kind::Choice => indent(r) == 2 && numbered_page(&words),
            _ => indent(r) == 2 && CODEX_HEADINGS.iter().any(known),
        }
    };
    let above = rows[..first]
        .iter()
        .rposition(|r| r.starts_with(|c: char| c != ' ') && !is_head(r))
        .map_or(0, |n| n + 1);
    // The message of the agent above the dialog has the same margin, and so has the command. With two headings nobody can tell
    // which one is the program's.
    let mut heads = (above..first).filter(|n| is_head(rows[*n]));
    let head = heads.next()?;
    if heads.next().is_some() {
        return None;
    }
    let gap = (head..first).find(|n| rows[*n].is_empty()).unwrap_or(first);
    let title = if kind != Kind::Permission {
        head..head + 1
    } else {
        head..gap
    };
    // From the first one: a command can hold such a row too. The reason above it is the agent's, and a wrapped row of it can
    // begin like that, but no empty row stands before that one.
    let from = (title.end..first)
        .find(|n| {
            kind == Kind::Permission && rows[*n].starts_with("  $ ") && rows[*n - 1].is_empty()
        })
        .unwrap_or(first);
    let mut command: Vec<String> = rows[from..first]
        .iter()
        .map(|r| inside(r, 2).to_owned())
        .collect();
    if let Some(row) = command.first_mut() {
        row.drain(..2);
    }
    command.retain(|r| !left_out(r));
    while command.last().is_some_and(String::is_empty) {
        command.pop();
    }
    cut |= rows[head..first].iter().any(|r| left_out(r));
    Some(Dialog {
        kind,
        truncated: cut,
        title: rows[title.clone()].iter().map(|r| text(r)).collect(),
        detail: rows[title.end..from]
            .iter()
            .filter(|r| !r.is_empty())
            .map(|r| inside(r, 2).to_owned())
            .collect(),
        command,
        choices,
    })
}

/// `Question 1/3 (2 unanswered)`
fn numbered_page(words: &str) -> bool {
    words
        .strip_prefix("Question ")
        .and_then(|rest| rest.split(' ').next()?.split_once('/'))
        .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;
