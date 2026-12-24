//! Recover plain Claude rows from tmux capture-pane -e. Only a complete,
//! explicitly faint suggestion in the live input box counts as empty.
use regex::Regex;
use std::sync::OnceLock;
use unicode_width::UnicodeWidthStr;

pub(super) struct Capture {
    pub text: String,
    pub retry: bool,
}

pub(super) fn screen(styled: &str) -> Capture {
    // capture-pane -e also decorates links. Keep the label, never the URI.
    static LINK: OnceLock<Regex> = OnceLock::new();
    let links = LINK.get_or_init(|| {
        Regex::new(r"\x1b\]8;[^\x1b\x07\r\n;]*;[^\x1b\x07\r\n]*(?:\x1b\\|\x07)").unwrap()
    });
    let styled = links.replace_all(styled, "");
    static SGR: OnceLock<Regex> = OnceLock::new();
    let sgr = SGR.get_or_init(|| Regex::new(r"\x1b\[[0-9;:]*m").unwrap());
    let mut rows: Vec<_> = styled
        .split('\n')
        .map(|line| sgr.replace_all(line, ""))
        .collect();
    let Some(end) = rows.iter().rposition(|s| {
        let s = s.trim();
        s.starts_with("────") && s.chars().all(|c| c == '─')
    }) else {
        return Capture {
            text: rows.join("\n"),
            retry: false,
        };
    };
    let mut retry = false;
    if end >= 2 && rows[end - 1].trim_start().starts_with('❯') {
        let top = rows[end - 2].trim_end();
        // A title can occupy almost the entire upper rule.
        if top.ends_with('─') && !top.trim_start().starts_with('❯') {
            let retry_border = top.trim_start().starts_with("────") || top.ends_with(" ─");
            if !top.trim_start().chars().all(|c| c == '─') {
                rows[end - 2] = "────".into();
            }
            let raw = styled.split('\n').nth(end - 1).unwrap();
            // Never erase a retry hint as a generic suggestion. Keep the
            // draft warning when the error, wording or style is ambiguous.
            let body = rows[end - 1].split_once('❯').unwrap().1.trim_start();
            if let Some(hint) = HINTS.iter().find(|hint| body.starts_with(hint.text)) {
                retry = body == hint.text
                    && retry_border
                    && retry_hint(
                        hint,
                        &rows[..end - 2],
                        rows[end].trim().chars().count(),
                        raw,
                    );
            } else if faint_hint(raw, sgr) {
                rows[end - 1] = "❯".into();
            }
        }
    }
    Capture {
        text: rows.join("\n"),
        retry,
    }
}

/// What Claude Code writes into the empty box after a turn that failed.
struct Hint {
    text: &'static str,
    /// The row of the error above it.
    error: &'static str,
}

const HINTS: [Hint; 2] = [
    Hint {
        text: "Send a message to try again",
        error: r"^∷ API Error: (?:[45][0-9]{2}|Repeated 529 Overloaded errors\.|Request rejected \(429\))(?:\s|$)",
    },
    // A new try alone does not help: a sign-in that is over (401), a right that is missing (403).
    Hint {
        text: "Once fixed, send a message",
        error: r"^∷ (?:Please run /login · )?API Error: [45][0-9]{2}(?:\s|$)",
    },
];

fn retry_hint(hint: &Hint, above: &[std::borrow::Cow<'_, str>], width: usize, raw: &str) -> bool {
    // The cursor may invert just the first letter. The rest must be faint.
    let (first, rest) = hint.text.split_at(1);
    let shown = raw
        .split_once('❯')
        .map_or("", |(_, body)| body.trim_start());
    let shown = shown.strip_suffix("\x1b[0m").unwrap_or(shown);
    if shown != format!("\x1b[2m{first}{rest}") && shown != format!("\x1b[7m{first}\x1b[0;2m{rest}")
    {
        return false;
    }

    // A new turn, prompt or rule is never part of the preceding error,
    // even when it happens to have the same indentation as a continuation.
    let boundary = |line: &str| {
        line.trim_start()
            .starts_with(['●', '❯', '─', '✻', '✳', '✽', '✢', '✶', '∷'])
    };
    // One notice just above the box, ending two cells from the right.
    // Claude can clip it or temporarily replace it after an edit.
    let mut lines = above.iter().rev().peekable();
    if lines.peek().is_some_and(|line| {
        line.starts_with("  ") && !boundary(line) && line.trim_end().width() + 2 == width
    }) {
        lines.next();
    }
    // Blank padding follows the error, never separates its continuation rows.
    let mut error = lines.skip_while(|line| line.trim().is_empty());
    let header = error.find(|line| {
        boundary(line)
            || line
                .strip_prefix("  ")
                .and_then(|rest| rest.chars().next())
                .is_none_or(char::is_whitespace)
    });
    header.is_some_and(|line| {
        Regex::new(hint.error).is_ok_and(|error| error.is_match(line.trim_start()))
    })
}

fn faint_hint(row: &str, sgr: &Regex) -> bool {
    let Some((_, body)) = row.split_once('❯') else {
        return false;
    };
    let mut faint = false;
    let mut offset = 0;
    let mut seen = false;
    for style in sgr.find_iter(body) {
        if !body[offset..style.start()].trim().is_empty() {
            if !faint {
                return false;
            }
            seen = true;
        }
        // Never interpret RGB components or palette indices as attributes.
        faint = style.as_str() == "\x1b[2m";
        offset = style.end();
    }
    if body[offset..].trim().is_empty() {
        seen
    } else {
        faint
    }
}
