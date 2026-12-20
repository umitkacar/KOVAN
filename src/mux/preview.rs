//! A read-only tail, scoped to the same session and sidebar policy as list.
use super::{invisible_format, parse_inventory, valid_id, Mux, PANE_FORMAT};
use std::io;

fn clean(line: &str) -> String {
    line.chars()
        .map(|c| {
            if c.is_control() || invisible_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    let usage = || io::Error::other("usage: kovan preview %ID --json [--lines 1..500]");
    let (id, count) = match args {
        [id, "--json"] => (*id, 40),
        [id, "--json", "--lines", n] | [id, "--lines", n, "--json"]
            if n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (*id, n.parse::<usize>().map_err(|_| usage())?)
        }
        _ => return Err(usage()),
    };
    if !valid_id(id, '%') || !(1..=500).contains(&count) {
        return Err(usage());
    }

    // Filter inside the selected session. A bare %ID can otherwise address
    // any pane on this server. Recheck membership before releasing any text.
    let filter = format!("#{{==:#{{pane_id}},{id}}}");
    let format =
        format!("#{{history_size}} #{{pid}}:#{{start_time}}:#{{session_created}} {PANE_FORMAT}");
    let mut query = vec!["-N", "list-panes", "-s", "-f", &filter, "-F", &format];
    if let Some(anchor) = mux.anchor.as_deref() {
        query.extend(["-t", anchor]);
    }
    let unavailable = || io::Error::other("preview requires a non-sidebar pane in this session");
    let inspect = || {
        let raw = mux.query(&query)?;
        let mut parts = raw.splitn(3, ' ');
        let history = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(unavailable)?;
        let server = parts.next().ok_or_else(unavailable)?;
        let rows = parse_inventory(parts.next().ok_or_else(unavailable)?)?;
        let [pane] = rows.as_slice() else {
            return Err(unavailable());
        };
        if pane.id != id {
            return Err(unavailable());
        }
        let target = format!("{}:{}.{}", pane.session, pane.window, id);
        Ok((target, format!("{server}:{}", pane.pid), history))
    };
    let (target, pin, history) = inspect()?;
    // -S counts physical rows but -J joins soft wraps. Read farther back
    // only if the first logical line could still be incomplete.
    let mut depth = count as u32 + 1;
    let (lines, truncated) = loop {
        let start = format!("-{depth}");
        let text = mux.query(&["capture-pane", "-p", "-J", "-S", &start, "-t", &target])?;
        let (current, identity, _) = inspect()?;
        if current != target || identity != pin {
            return Err(unavailable());
        }
        let mut tail = text.lines().rev();
        let mut lines: Vec<_> = tail.by_ref().take(count).map(clean).collect();
        let truncated = tail.next().is_some();
        if truncated || depth >= history {
            lines.reverse();
            break (lines, truncated);
        }
        depth = depth.saturating_mul(2).min(history);
    };
    println!(
        "{}",
        serde_json::json!({"version": 1, "pane": id, "lines": lines, "truncated": truncated})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn preview_replaces_controls_without_losing_unicode_or_indentation() {
        assert_eq!(super::clean("  café\t界\u{202e}\u{7f}"), "  café 界  ");
    }
}
