//! Read-only attention snapshot. Poll each tmux session independently.
//! Rendering uses an allowlist of fields shared by text and JSON.
use super::{journal, valid_id, Mux, Pane, ReadStatus};
use serde::Serialize;
use std::io::{self, Write};

const HELP: &str = "kovan [-L NAME | -S SOCKET] [-t SESSION] inbox [--json] [--all]
Show blocked panes, exited panes, pending handoffs and completed work.
Use --all for every session on this socket, or -t SESSION for one session.
Reading this report leaves focus, tasks and handoff acknowledgements unchanged.";

pub(super) fn clean(text: &str) -> String {
    text.chars().map(clean_char).collect()
}

pub(super) fn clean_char(c: char) -> char {
    match c {
        '\u{061c}'
        | '\u{200e}'
        | '\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}' => '�',
        c if c.is_control() => '�',
        _ => c,
    }
}

#[derive(Serialize)]
struct Session {
    id: String,
    name: String,
}

fn sessions(mux: &Mux, all: bool) -> io::Result<Vec<Session>> {
    const FORMAT: &str = "#{session_id}\x1f#{s/[\x01-\x1f\x7f]/ /:session_name}";
    let raw = if all {
        mux.query(&["-N", "list-sessions", "-F", FORMAT])?
    } else {
        let mut args = vec!["-N", "display-message", "-p"];
        if let Some(target) = mux.anchor.as_deref() {
            args.extend(["-t", target]);
        }
        args.push(FORMAT);
        mux.query(&args)?
    };
    let mut rows = Vec::new();
    for line in raw.lines() {
        let (id, name) = line
            .split_once('\x1f')
            .filter(|(id, name)| valid_id(id, '$') && !name.is_empty() && !name.contains('\x1f'))
            .ok_or_else(|| io::Error::other("invalid session metadata"))?;
        rows.push(Session {
            id: id.into(),
            name: clean(name),
        });
    }
    if rows.is_empty() || (!all && rows.len() != 1) {
        return Err(io::Error::other("missing or ambiguous session"));
    }
    if !all
        && mux
            .anchor
            .as_deref()
            .and_then(|s| s.split_once(':'))
            .is_some_and(|(expected, _)| expected != rows[0].id)
    {
        return Err(io::Error::other("target session changed"));
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(rows)
}

#[derive(Serialize)]
struct Item {
    state: &'static str,
    /// The open question is a permission. Display only.
    #[serde(skip)]
    permission: bool,
    session: String,
    id: String,
    task: String,
    #[serde(flatten)]
    source: Source,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Source {
    Pane {
        window: String,
        name: String,
        active: bool,
    },
    Handoff {
        age_ms: u64,
        needs_review: bool,
        stage: String,
        from: String,
        to: String,
        /// Why an orphaned handoff has no live session ("server gone", "session gone").
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<&'static str>,
    },
}

#[derive(Default, Serialize)]
struct Report {
    captured_ms: u64,
    scope: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<&'static str>,
    sessions: Vec<Session>,
    items: Vec<Item>,
    errors: Vec<String>,
    complete: bool,
    working: usize,
    idle: usize,
    unknown: usize,
}

impl Report {
    fn add_pane(&mut self, session: &str, row: Pane) {
        let state = match row.state.as_str() {
            "blocked" => "blocked",
            "down" => "down",
            "done" => "done",
            "working" => {
                self.working += 1;
                return;
            }
            "idle" => {
                self.idle += 1;
                return;
            }
            // #44: a drafted composer stays "unknown" in the detector; its rule names it.
            "unknown" if row.detail == "composer_has_text" => "unsent input",
            "unknown" if row.detail == "last_turn_failed" => "turn failed",
            _ => {
                self.unknown += 1;
                if row.read_status == ReadStatus::Unavailable {
                    self.errors.push(format!(
                        "{} {} · pane snapshot unavailable",
                        clean(session),
                        clean(&row.id)
                    ));
                }
                return;
            }
        };
        self.items.push(Item {
            permission: crate::i18n::is_permission(state, &row.detail),
            state,
            session: clean(session),
            id: clean(&row.id),
            task: clean(&row.task),
            source: Source::Pane {
                window: clean(&row.window),
                name: clean(&row.name),
                active: row.active,
            },
        });
    }

    fn add_handoff(
        &mut self,
        row: journal::Pending,
        stage: String,
        created: u64,
        expired: bool,
        assigning: bool,
        reason: Option<&'static str>,
    ) {
        let age_ms = self.captured_ms.saturating_sub(created);
        // Do not serialize Pending directly. Its note belongs in the journal.
        self.items.push(Item {
            permission: false,
            state: if reason.is_some() {
                "orphaned"
            } else if expired {
                "expired"
            } else if assigning {
                // A task write was started and never confirmed (#58): not plain pending.
                "assigning"
            } else {
                "pending"
            },
            session: clean(&row.session),
            id: clean(&row.id),
            task: clean(&row.task),
            source: Source::Handoff {
                age_ms,
                // Expired, orphaned and half-applied handoffs always need a decision
                // (--stale keeps them).
                needs_review: expired
                    || assigning
                    || reason.is_some()
                    || age_ms >= 4 * 60 * 60 * 1000,
                stage,
                from: clean(&row.from),
                to: clean(&row.to),
                reason,
            },
        });
    }

    fn finish(&mut self) {
        let rank = |item: &Item| match item.state {
            "blocked" => 0,
            "down" => 1,
            "pending" | "assigning" | "expired" | "orphaned" => 2,
            _ => 3,
        };
        self.items.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then(a.session.cmp(&b.session))
                .then(a.id.len().cmp(&b.id.len()))
                .then(a.id.cmp(&b.id))
        });
        self.complete = self.errors.is_empty();
    }

    fn retain_stale(&mut self) {
        self.filter = Some("stale");
        self.items.retain(|i| {
            matches!(
                &i.source,
                Source::Handoff {
                    needs_review: true,
                    ..
                }
            )
        });
    }

    fn render(&self, out: &mut impl Write) -> io::Result<()> {
        self.render_in(out, crate::i18n::Lang::from_env())
    }

    fn render_in(&self, out: &mut impl Write, lang: crate::i18n::Lang) -> io::Result<()> {
        let scope = match self.sessions.as_slice() {
            [session] if self.scope == "session" => session.name.clone(),
            [session] => format!("1 session ({})", session.name),
            rows => format!("{} sessions", rows.len()),
        };
        let stale = self.filter == Some("stale");
        writeln!(
            out,
            "KOVAN  INBOX{}   ·   {scope}   ·   {} item{}{}",
            if stale { " (stale only)" } else { "" },
            self.items.len(),
            if self.items.len() == 1 { "" } else { "s" },
            if self.complete {
                ""
            } else {
                "   ·   INCOMPLETE"
            }
        )?;
        for error in &self.errors {
            writeln!(out, "! {error}")?;
        }
        if self.complete && self.items.is_empty() {
            let message = if stale {
                "No overdue handoffs."
            } else {
                "No panes need attention and no handoffs are pending."
            };
            writeln!(out, "{message}")?;
        }
        let label = |item: &Item| {
            let shown = crate::i18n::shown(item.state, item.permission);
            crate::i18n::pane_label(shown, lang, usize::MAX).unwrap_or(item.state)
        };
        // Keep the eight-cell minimum, but align all rows to the longest
        // displayed label. All current state words use single-cell letters.
        let width = self
            .items
            .iter()
            .map(|item| label(item).chars().count())
            .fold(8, usize::max);
        for item in &self.items {
            write!(
                out,
                "{:<width$}  {}  {}  ",
                label(item).to_ascii_uppercase(),
                item.session,
                item.id
            )?;
            match &item.source {
                Source::Pane {
                    window,
                    name,
                    active,
                } => {
                    let label = name
                        .rsplit_once(' ')
                        .filter(|(label, id)| !label.is_empty() && *id == item.id)
                        .map_or(name.as_str(), |(label, _)| label);
                    write!(
                        out,
                        "{}{}  ·  {window}",
                        if *active { "* " } else { "" },
                        label
                    )?;
                }
                Source::Handoff {
                    from,
                    to,
                    stage,
                    age_ms,
                    needs_review,
                    reason,
                } => write!(
                    out,
                    "{from} → {to}  ·  {stage}  ·  {}h {}m{}{}",
                    age_ms / 3600000,
                    age_ms / 60000 % 60,
                    if item.state == "assigning" {
                        " · needs inspection"
                    } else if *needs_review && item.state == "pending" {
                        " · review overdue"
                    } else {
                        ""
                    },
                    reason.map_or(String::new(), |r| format!(" · {r}"))
                )?,
            }
            if !item.task.is_empty() {
                write!(out, "  ·  {}", item.task)?;
            }
            writeln!(out)?;
        }
        writeln!(
            out,
            "{} {}   ·   {} {}   ·   {} {}   ·   * {}",
            self.working,
            crate::i18n::Msg::InboxWorking.text(lang),
            self.idle,
            crate::i18n::Msg::Idle.text(lang),
            self.unknown,
            crate::i18n::Msg::InboxUnknown.text(lang),
            crate::i18n::Msg::ActivePane.text(lang)
        )
    }
}

fn collect(mux: &Mux, all: bool) -> Report {
    let all = all || mux.anchor.is_none();
    let mut report = Report {
        captured_ms: super::lifecycle::now(),
        scope: if all { "all" } else { "session" },
        ..Report::default()
    };
    let targets = match sessions(mux, all) {
        Ok(rows) => rows,
        Err(_) => {
            report
                .errors
                .push("Session lookup failed. Check the tmux socket and session.".into());
            return report;
        }
    };
    let mut pinned = mux.clone();
    for session in &targets {
        pinned.anchor = Some(format!("{}:", session.id));
        match pinned.list() {
            Ok(panes) => {
                for pane in panes {
                    report.add_pane(&session.name, pane);
                }
            }
            Err(_) => report.errors.push(format!(
                "{} ({}) · pane inventory unavailable",
                session.name, session.id
            )),
        }
    }
    match journal::pending(if all { mux } else { &pinned }, all) {
        Ok(rows) => {
            for journal::OpenHandoff {
                sid,
                item: mut row,
                stage,
                created,
                expired,
                assigning,
                orphan,
            } in rows
            {
                // A handoff is never dropped silently: no live session makes it orphaned.
                let reason = match targets.iter().find(|t| t.id == sid) {
                    Some(active) if orphan.is_none() => {
                        row.session.clone_from(&active.name);
                        None
                    }
                    _ => Some(orphan.unwrap_or("session gone")),
                };
                report.add_handoff(row, stage, created, expired, assigning, reason);
            }
        }
        Err(_) => report.errors.push("Pending handoffs unavailable.".into()),
    }
    report.sessions = targets;
    report.finish();
    report
}

pub(super) fn run(mux: &Mux, args: &[&str]) -> io::Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let (mut all, mut json, mut stale) = (false, false, false);
    for arg in args {
        match *arg {
            "--all" if !all => all = true,
            "--stale" if !stale => stale = true,
            "--json" if !json => json = true,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, HELP)),
        }
    }
    if all && mux.anchor.as_deref().is_some_and(|s| s.starts_with('$')) {
        return Err(io::Error::other("choose either -t SESSION or --all"));
    }
    let mut report = collect(mux, all);
    if stale {
        report.retain_stale();
    }
    let mut out = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut out, &report)?;
        writeln!(out)?;
    } else {
        report.render(&mut out)?;
    }
    if !report.complete {
        return Err(io::Error::other(
            "inbox incomplete; see report for unavailable reads",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: &str, state: &str) -> Pane {
        Pane {
            activity: Default::default(),
            attention: false,
            id: id.into(),
            name: "Café-design\x1b]2;bad\u{7}".into(),
            window: "0 work\narea".into(),
            agent: Some("claude".into()),
            kind: crate::mux::Kind::Agent,
            state: state.into(),
            detail: "hidden-detail".into(),
            active: true,
            task: "Layout\u{202e}fix".into(),
            lane: String::new(),
            report: None,
            read_status: ReadStatus::Ok,
        }
    }

    #[test]
    fn inbox_summary_uses_one_language_and_keeps_json_counts() {
        use crate::i18n::Lang;
        let mut report = Report::default();
        for (id, state) in [
            ("%1", "working"),
            ("%2", "idle"),
            ("%3", "unknown"),
            ("%4", "unknown"),
        ] {
            report.add_pane("studio", pane(id, state));
        }
        report.finish();
        for (lang, expected) in [
            (
                Lang::Tr,
                "1 ÇALIŞIYOR   ·   1 BEKLEMEDE   ·   2 BELİRSİZ   ·   * etkin panel",
            ),
            (
                Lang::En,
                "1 working   ·   1 STANDBY   ·   2 unknown   ·   * active pane",
            ),
        ] {
            let mut out = Vec::new();
            report.render_in(&mut out, lang).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap().lines().last(),
                Some(expected)
            );
        }
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["working"], 1);
        assert_eq!(json["idle"], 1);
        assert_eq!(json["unknown"], 2);
    }

    #[test]
    fn mixed_inbox_aligns_session_columns() {
        use unicode_width::UnicodeWidthStr;
        let mut report = Report::default();
        report.add_pane("studio", pane("%1", "blocked"));
        report.add_pane("studio", pane("%2", "done"));
        report.add_pane("studio", pane("%3", "idle"));
        report.finish();
        for (lang, label, column) in [
            (crate::i18n::Lang::Tr, "SİZİ BEKLİYOR", 16),
            (crate::i18n::Lang::En, "NEEDS YOU", 12),
        ] {
            let mut text = Vec::new();
            report.render_in(&mut text, lang).unwrap();
            let text = String::from_utf8(text).unwrap();
            assert!(text.contains(&format!("{label}  studio")));
            let columns: Vec<_> = text
                .lines()
                .filter_map(|line| line.split_once("studio  %"))
                .map(|(prefix, _)| prefix.width() + 1)
                .collect();
            assert_eq!(columns, [column, column]);
        }
    }

    #[test]
    fn inbox_displays_labels_but_serializes_state_codes() {
        let mut report = Report::default();
        report.add_pane("east", pane("%1", "blocked"));
        report.add_pane("east", pane("%2", "idle"));
        report.finish();
        let mut text = Vec::new();
        report.render(&mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        let lang = crate::i18n::Lang::from_env();
        assert!(text.contains(crate::i18n::pane_label("blocked", lang, 13).unwrap()));
        assert!(text.contains(&format!(
            "1 {}",
            crate::i18n::pane_label("idle", lang, 13).unwrap()
        )));
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["items"][0]["state"], "blocked");
        assert_eq!(json["idle"], 1);
        // A known permission has its own word on the screen, and no trace of it in the JSON.
        let mut report = Report::default();
        let mut asks = pane("%1", "blocked");
        asks.detail = "bash_permission_prompt".into();
        report.add_pane("east", asks);
        report.finish();
        let mut text = Vec::new();
        report.render_in(&mut text, crate::i18n::Lang::En).unwrap();
        assert!(String::from_utf8(text).unwrap().contains("APPROVAL"));
        let same = serde_json::to_value(report).unwrap();
        assert_eq!(same["items"][0], json["items"][0]);
    }

    #[test]
    fn empty_stale_view_does_not_rule_out_blocked_panes() {
        let mut report = Report::default();
        report.add_pane("east", pane("%1", "blocked"));
        report.finish();
        report.retain_stale();

        let mut text = Vec::new();
        report.render(&mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(text.lines().next().unwrap().contains("(stale only)"));
        assert!(text.lines().any(|line| line == "No overdue handoffs."));
        assert!(!text.contains("No panes need attention"));
    }

    #[test]
    fn overdue_at_four_hours_does_not_cancel() {
        let mut report = Report {
            captured_ms: 14_400_001,
            ..Report::default()
        };
        for t in [1, 2] {
            report.add_handoff(
                journal::Pending {
                    id: format!("h{t}"),
                    from: "%0".into(),
                    to: "%1".into(),
                    task: "test".into(),
                    note: "private".into(),
                    session: "lab".into(),
                },
                "build".into(),
                t,
                false,
                false,
                None,
            );
        }
        let data = serde_json::to_value(&report.items).unwrap();
        assert_eq!(data[0]["state"], "pending");
        assert_eq!(data[0]["needs_review"], true);
        assert_eq!(data[1]["needs_review"], false);
        assert!(data[0].get("reason").is_none());

        report.finish();
        let full = serde_json::to_value(&report).unwrap();
        assert!(full.get("filter").is_none());
        report.retain_stale();
        let stale = serde_json::to_value(&report).unwrap();
        assert_eq!(stale["filter"], "stale");
        assert_eq!(stale["complete"], true);
        assert_eq!(stale["items"], serde_json::json!([data[0]]));
    }
    #[test]
    fn expired_and_orphaned_handoffs_are_listed_not_dropped() {
        let mut report = Report {
            captured_ms: 3_600_000,
            ..Report::default()
        };
        for (id, expired, reason) in [
            ("h1", false, None),
            ("h2", true, None),
            ("h3", false, Some("server gone")),
            ("h4", true, Some("session gone")),
        ] {
            report.add_handoff(
                journal::Pending {
                    id: id.into(),
                    from: "%0".into(),
                    to: "%1".into(),
                    task: "test".into(),
                    note: "private".into(),
                    session: "lab".into(),
                },
                "build".into(),
                0,
                expired,
                false,
                reason,
            );
        }
        report.finish();
        assert!(report.complete);
        let data = serde_json::to_value(&report.items).unwrap();
        let states: Vec<_> = (0..4)
            .map(|i| {
                (
                    data[i]["state"].as_str().unwrap(),
                    data[i]["reason"].as_str(),
                )
            })
            .collect();
        assert_eq!(
            states,
            [
                ("pending", None),
                ("expired", None),
                ("orphaned", Some("server gone")),
                ("orphaned", Some("session gone")),
            ]
        );
        let mut out = Vec::new();
        report.render(&mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("EXPIRED   lab  h2"), "{s}");
        assert!(
            s.contains("ORPHANED  lab  h3") && s.contains(" · server gone"),
            "{s}"
        );
        assert_eq!(s.matches("review overdue").count(), 0, "{s}");
        let review: Vec<_> = (0..4).map(|i| data[i]["needs_review"].clone()).collect();
        assert_eq!(review, [false, true, true, true]);
    }
    #[test]
    fn a_half_applied_handoff_is_not_shown_as_plain_pending() {
        // #58: an Assigning record (task write started, never confirmed) read "pending".
        let mut report = Report {
            captured_ms: 60_000,
            ..Report::default()
        };
        for (id, assigning) in [("h1", true), ("h2", false)] {
            report.add_handoff(
                journal::Pending {
                    id: id.into(),
                    from: "%0".into(),
                    to: "%1".into(),
                    task: "test".into(),
                    note: "private".into(),
                    session: "lab".into(),
                },
                "build".into(),
                0,
                false,
                assigning,
                None,
            );
        }
        report.finish();
        let data = serde_json::to_value(&report.items).unwrap();
        assert_eq!(data[0]["id"], "h1");
        assert_eq!(data[0]["state"], "assigning");
        assert_eq!(data[0]["needs_review"], true);
        assert_eq!(data[1]["state"], "pending");
        assert_eq!(data[1]["needs_review"], false);
        let mut out = Vec::new();
        report.render(&mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        let line = s.lines().find(|l| l.contains("  h1  ")).unwrap();
        assert!(line.starts_with("ASSIGNING  lab  h1  "), "{s}");
        assert!(line.ends_with(" · needs inspection  ·  test"), "{s}");
        assert_eq!(s.matches("needs inspection").count(), 1, "{s}");
        assert!(s.contains("PENDING    lab  h2"), "{s}");
        // Half-applied work survives the --stale filter.
        report.retain_stale();
        let ids: Vec<_> = report.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["h1"]);
    }

    #[test]
    fn unsent_composer_text_is_listed_for_attention() {
        // #44: a drafted composer was counted as unknown and never listed.
        let mut report = Report::default();
        let mut draft = pane("%3", "unknown");
        draft.detail = "composer_has_text".into();
        report.add_pane("east", draft);
        // Any other unknown pane is still only counted.
        report.add_pane("east", pane("%4", "unknown"));
        // The rule alone never overrides a busy pane.
        let mut busy = pane("%5", "working");
        busy.detail = "composer_has_text".into();
        report.add_pane("east", busy);
        report.finish();
        assert!(report.complete);
        assert_eq!((report.unknown, report.working), (1, 1));
        let listed: Vec<_> = report
            .items
            .iter()
            .map(|i| (i.id.as_str(), i.state))
            .collect();
        assert_eq!(listed, [("%3", "unsent input")]);
        let mut text = Vec::new();
        report.render(&mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(text.contains("UNSENT INPUT  east  %3"), "{text}");
        assert!(!text.contains("composer_has_text"), "{text}");
    }
    #[test]
    fn orders_items_and_excludes_notes_and_control_text() {
        let mut report = Report::default();
        for (id, state) in [
            ("%1", "done"),
            ("%10", "blocked"),
            ("%2", "blocked"),
            ("%8", "idle"),
            ("%4", "working"),
            ("%5", "down"),
        ] {
            report.add_pane("east", pane(id, state));
        }
        report.add_handoff(
            journal::Pending {
                id: "h3".into(),
                from: "%1".into(),
                to: "%8".into(),
                session: "east".into(),
                task: "Check\u{9b}panel".into(),
                note: "private-body".into(),
            },
            "verify".into(),
            0,
            false,
            false,
            None,
        );
        report.finish();
        let ids: Vec<_> = report.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["%2", "%10", "%5", "h3", "%1"]);
        assert_eq!((report.idle, report.working), (1, 1));
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["items"][0]["active"], true);
        assert_eq!(json["items"][3]["kind"], "handoff");
        assert_eq!(json["items"][3]["session"], "east");
        assert!(json["items"][3].get("note").is_none());
        let mut text = Vec::new();
        report.render(&mut text).unwrap();
        for s in [String::from_utf8(text).unwrap(), json.to_string()] {
            assert!(s.contains("Café-design"));
            assert!(!s.contains("private-body"));
            assert!(!s.contains("hidden-detail"));
            assert!(!s.contains(['\x1b', '\u{9b}', '\u{202e}']));
        }
    }

    #[test]
    fn missing_snapshot_cannot_look_like_an_empty_inbox() {
        let mut report = Report::default();
        let mut row = pane("%4", "unknown");
        // #65: the typed status marks the failed read. The detail stays "hidden-detail".
        row.read_status = ReadStatus::Unavailable;
        report.add_pane("east", row);
        report.finish();
        assert!(!report.complete);
        assert_eq!(report.unknown, 1);
        let mut text = Vec::new();
        report.render(&mut text).unwrap();
        let output = String::from_utf8(text).unwrap();
        assert!(output.contains("INCOMPLETE"));
        assert!(output.contains("east %4"));
        assert!(!output.contains("No panes need attention"));
    }

    #[test]
    fn detail_text_alone_does_not_mark_a_read_as_failed() {
        // #65: before the fix this display text alone made the report incomplete.
        let mut report = Report::default();
        let mut row = pane("%4", "unknown");
        row.detail = "snapshot unavailable".into();
        report.add_pane("east", row);
        report.finish();
        assert_eq!(report.unknown, 1);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.complete);
    }

    #[test]
    fn unanchored_inbox_defaults_to_all_sessions() {
        // An unreachable socket tests scope selection without a tmux server.
        let mux = Mux {
            socket: vec!["-S".into(), "/dev/null/inbox-test".into()],
            anchor: None,
        };
        let implicit = collect(&mux, false);
        let explicit = collect(&mux, true);

        assert_eq!(explicit.scope, "all");
        assert_eq!(implicit.scope, explicit.scope);
        assert_eq!(implicit.items.len(), explicit.items.len());
        assert!(!implicit.complete);
    }

    #[test]
    fn conflicting_scopes_and_duplicate_flags_fail_before_querying() {
        let mux = Mux {
            socket: vec![],
            anchor: Some("$7:".into()),
        };
        assert!(run(&mux, &["--all", "--json"]).is_err());
        assert!(run(&mux, &["--json", "--json"]).is_err());
        assert!(run(&mux, &["--notes"]).is_err());
    }
}
