//! Recover plain Claude rows from tmux capture-pane -e. Only a complete,
//! explicitly faint suggestion in the live input box counts as empty.
use regex::Regex;
use std::sync::OnceLock;

pub(crate) fn screen(styled: &str) -> String {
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
        return rows.join("\n");
    };
    if end >= 2 && rows[end - 1].trim_start().starts_with('❯') {
        let top = rows[end - 2].trim_end();
        // A title can occupy almost the entire upper rule.
        if top.ends_with('─') {
            if !top.trim_start().chars().all(|c| c == '─') {
                rows[end - 2] = "────".into();
            }
            let raw = styled.split('\n').nth(end - 1).unwrap();
            if faint_hint(raw, sgr) {
                rows[end - 1] = "❯".into();
            }
        }
    }
    rows.join("\n")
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
