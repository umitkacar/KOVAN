//! Recover plain Claude rows from tmux capture-pane -e. Only a complete,
//! explicitly faint suggestion in the live input box counts as empty.
use regex::Regex;
use std::sync::OnceLock;

pub(super) struct Capture {
    pub text: String,
    pub retry: bool,
}

fn sgr() -> &'static Regex {
    static SGR: OnceLock<Regex> = OnceLock::new();
    SGR.get_or_init(|| Regex::new(r"\x1b\[[0-9;:]*m").unwrap())
}

fn api_error(line: &str) -> bool {
    static ERROR: OnceLock<Regex> = OnceLock::new();
    ERROR
        .get_or_init(|| Regex::new(r"^∷ API Error: [45][0-9]{2}(?:\s|$)").unwrap())
        .is_match(line.trim_start())
}

/// Bundled tmux capture-pane -F marks a soft wrap with W on the preceding
/// row. Join only the error: other rules need the original physical rows.
pub(crate) fn join_error_rows(capture: &str) -> Option<String> {
    let mut screen = String::with_capacity(capture.len());
    let mut continuing = false;
    for row in capture.lines() {
        let (flags, text) = row.split_once(' ')?;
        screen.push_str(text);
        continuing = flags.contains('W') && (continuing || api_error(&sgr().replace_all(text, "")));
        if !continuing {
            screen.push('\n');
        }
    }
    screen.truncate(screen.trim_end_matches('\n').len());
    Some(screen)
}

#[test]
fn join_only_soft_wrapped_provider_errors() {
    let error = "\x1b[31m∷ API Error: 500\x1b[0m mes";
    let capture = format!("W answer\n- continued\nWX {error}\nW sa\n- ge\n- \nX ✻ Worked for 3s");
    assert_eq!(
        join_error_rows(&capture).unwrap(),
        format!("answer\ncontinued\n{error}sage\n\n✻ Worked for 3s")
    );
}

pub(super) fn screen(styled: &str) -> Capture {
    // capture-pane -e also decorates links. Keep the label, never the URI.
    static LINK: OnceLock<Regex> = OnceLock::new();
    let links = LINK.get_or_init(|| {
        Regex::new(r"\x1b\]8;[^\x1b\x07\r\n;]*;[^\x1b\x07\r\n]*(?:\x1b\\|\x07)").unwrap()
    });
    let styled = links.replace_all(styled, "");
    let sgr = sgr();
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
                retry =
                    body == RETRY && retry_border && end >= 3 && retry_hint(&rows[end - 3], raw);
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
    // The cursor may invert just the initial S. The rest must be faint.
    static HINT: OnceLock<Regex> = OnceLock::new();
    let hint = HINT.get_or_init(|| {
        Regex::new(
            r"❯\s*(?:\x1b\[2mS|\x1b\[7mS\x1b\[0;2m)end a message to try again(?:\x1b\[0m)?\z",
        )
        .unwrap()
    });
    api_error(above) && hint.is_match(raw)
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
