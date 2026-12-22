//! Recover plain Claude rows from tmux capture-pane -e. Only a complete,
//! explicitly faint suggestion in the live input box counts as empty.
use regex::Regex;
use std::sync::OnceLock;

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
            const RETRY: &str = "Send a message to try again";
            if body.starts_with(RETRY) {
                // Claude wraps its own error text. Cross only continuations
                // with two spaces followed immediately by a letter.
                let above = rows[..end - 2].iter().rev().find(|line| {
                    !line
                        .strip_prefix("  ")
                        .is_some_and(|rest| rest.starts_with(char::is_alphabetic))
                });
                retry = body == RETRY
                    && retry_border
                    && above.is_some_and(|line| retry_hint(line, raw));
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

fn retry_hint(above: &str, raw: &str) -> bool {
    static ERROR: OnceLock<Regex> = OnceLock::new();
    let error = ERROR.get_or_init(|| Regex::new(r"^∷ API Error: [45][0-9]{2}(?:\s|$)").unwrap());
    // The cursor may invert just the initial S. The rest must be faint.
    static HINT: OnceLock<Regex> = OnceLock::new();
    let hint = HINT.get_or_init(|| {
        Regex::new(
            r"❯\s*(?:\x1b\[2mS|\x1b\[7mS\x1b\[0;2m)end a message to try again(?:\x1b\[0m)?\z",
        )
        .unwrap()
    });
    error.is_match(above.trim_start()) && hint.is_match(raw)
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
