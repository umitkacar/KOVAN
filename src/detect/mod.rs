// SPDX-License-Identifier: Apache-2.0
// Adapted from Herdr v0.9.5 src/detect/mod.rs (herdrdev/herdr).
// Kovan changes: normalize names without inspecting processes, omit agents
// without bundled screen rules, classify only the supplied tmux snapshot.

pub mod launcher;
mod manifest;

pub fn canonical_agent(name: &str) -> Option<&'static str> {
    let name = normalized_agent_lookup_name(name);
    let name = path_basename(&name);
    match name {
        "pi" => Some("pi"),
        "claude" | "claude-code" => Some("claude"),
        "codex"
        | "codex-cli"
        | "codex-x86_64-unknown-linux-gnu"
        | "codex-x86_64-unknown-linux-musl"
        | "codex-aarch64-unknown-linux-gnu"
        | "codex-aarch64-unknown-linux-musl"
        | "codex-x86_64-apple-darwin"
        | "codex-aarch64-apple-darwin" => Some("codex"),
        "gemini" => Some("gemini"),
        "cursor" | "cursor-agent" => Some("cursor"),
        "devin" | "devin-cli" | "devin cli" => Some("devin"),
        "agy" | "antigravity" | "antigravity-cli" => Some("agy"),
        "cline" | ".cline" => Some("cline"),
        "opencode" | "opencode2" | "open-code" => Some("opencode"),
        "copilot" | "github-copilot" | "ghcs" => Some("copilot"),
        "kimi" | "kimi-code" | "kimi code" => Some("kimi"),
        "kiro" | "kiro-cli" => Some("kiro"),
        "droid" => Some("droid"),
        "amp" | "amp-local" => Some("amp"),
        "grok" | "grok-build" => Some("grok"),
        "hermes" | "hermes-agent" => Some("hermes"),
        "kilo" | "kilo-code" | "kilo code" => Some("kilo"),
        "qodercli" | "qoderclicn" | "qoder" | "qodercn" => Some("qodercli"),
        "qwen" | "qwen-code" | "qwen code" => Some("qwen"),
        "letta" | "letta-code" | "letta code" => Some("letta"),
        "maki" => Some("maki"),
        "muse" | "muse-code" | "muse-cli" => Some("muse"),
        _ if is_muse_versioned_binary(name) => Some("muse"),
        _ => None,
    }
}

/// Muse's install-dir launcher script resolves the active release and execs
/// `muse-bin-<version>` (e.g. `muse-bin-0.1.0-R708.1`), so the running
/// process never carries a bare `muse`/`muse-bin` alias. Require a digit
/// immediately after the `muse-bin-` prefix so unrelated binaries such as
/// `muse-binary` or a bare `muse-bin` stay unmatched.
/// Accepts path-qualified `argv0` values by checking only the basename, since
/// the launcher may `exec` with an absolute install-dir path.
fn is_muse_versioned_binary(name: &str) -> bool {
    path_basename(name)
        .strip_prefix("muse-bin-")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn normalized_agent_lookup_name(name: &str) -> String {
    let mut name = name.trim().to_lowercase();
    for suffix in [".exe", ".cmd", ".bat", ".ps1", ".js"] {
        if name.ends_with(suffix) {
            name.truncate(name.len() - suffix.len());
            break;
        }
    }
    name
}

fn path_basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|component| !component.is_empty())
        .unwrap_or(path)
}

// The option rows of Amp's "approve" dialog, as amp.toml's approval_footer lists them.
const AMP_APPROVAL_OPTIONS: [&str; 4] = [
    "allow all for this session",
    "allow all for every session",
    "allow file for every session",
    "deny with feedback",
];

// An option row of the dialog: the phrase starts the line once a selection marker is removed, so
// prose that only mentions an option does not count.
fn amp_option_row(line: &str) -> bool {
    let row = line.trim_start_matches(|c: char| {
        matches!(c, '>' | '❯' | '›' | '•' | '*') || c.is_whitespace()
    });
    AMP_APPROVAL_OPTIONS.iter().any(|o| row.starts_with(o))
}

// Amp's approval rule scans the entire transcript, so require a live prompt or controls.
fn amp_approval_live(screen: &str) -> bool {
    let mut tail = screen
        .lines()
        .rev()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(last) = tail.next() else {
        return false;
    };
    let line = last.to_ascii_lowercase();
    matches!(
        line.as_str(),
        "run this command?" | "waiting for approval" | "confirm tool call" | "invoke tool"
    ) || line.starts_with("allow editing file:")
        || line.starts_with("allow creating file:")
        || (line.contains("approve") && (line.contains("deny") || line.contains("allow all")))
        || (line.starts_with("approve") && AMP_APPROVAL_OPTIONS.iter().any(|o| line.contains(o)))
        || ((line.contains("esc to cancel")
            || line.contains("deny")
            || line.contains("enter to confirm")
            || amp_option_row(&line))
            && tail.take(5).any(|s| {
                let s = s.to_ascii_lowercase();
                matches!(
                    s.as_str(),
                    "run this command?"
                        | "waiting for approval"
                        | "confirm tool call"
                        | "invoke tool"
                ) || s.starts_with("approve")
                    || s.starts_with("allow editing file:")
                    || s.starts_with("allow creating file:")
            }))
}

// A side panel adds padding and a vertical border to the empty composer.
// Do not strip arbitrary text after a pipe in a draft.
pub(crate) fn side_placeholder(row: &str) -> bool {
    row.trim_end()
        .strip_suffix('│')
        .is_some_and(|left| left.ends_with(' ') && left.trim_end() == "› Ask Codex to do anything")
}

/// Return state and a rule identifier, never the pane's text or title.
pub fn classify(agent: &str, screen: &str, title: &str) -> (String, String) {
    let Some(id) = canonical_agent(agent) else {
        return ("unknown".into(), "unknown_agent".into());
    };

    // Region calculations count one byte per line separator.
    let normalized;
    let screen = if screen.contains('\r') {
        normalized = screen.replace('\r', "");
        &normalized
    } else {
        screen
    };
    // Scroll banners can wrap at word boundaries in narrow panes.
    if id == "codex" && (screen.contains("bottom") || screen.contains("Earlier")) {
        let lines: Vec<_> = screen
            .lines()
            .rev()
            .map(|s| s.trim().trim_end_matches('│').trim_end())
            .filter(|line| !line.is_empty())
            .take(12)
            .collect();
        let banner = |line: &str| {
            matches!(
                line,
                "New activity · ↓ Back to bottom · esc"
                    | "↓ Back to bottom · esc"
                    | "↓ Back to bottom"
                    | "Back to bottom"
                    | "Earlier messages available"
                    | "Earlier messages available · ↓ Back to bottom · esc"
            )
        };
        if lines.iter().any(|s| banner(s))
            || lines
                .windows(2)
                .any(|s| banner(&format!("{} {}", s[1], s[0])))
        {
            return ("blocked".into(), "codex_scrolled".into());
        }
    }
    let (state, rule) = manifest::evaluate(
        id,
        manifest::DetectionInput {
            screen,
            osc_title: title,
            osc_progress: "",
        },
    );
    refine(id, screen, title, state, rule)
}

// Everything `classify` decides after the bundled rules have read the screen.
// Split out so a test can supply a reading the bundled rules do not produce.
fn refine(id: &str, screen: &str, title: &str, state: &str, rule: &str) -> (String, String) {
    // A title can lag a newly displayed approval dialog or transcript viewer.
    if rule == "osc_title_working" && matches!(id, "claude" | "codex" | "qwen" | "hermes" | "amp") {
        let (screen_state, screen_rule) = manifest::evaluate(
            id,
            manifest::DetectionInput {
                screen,
                osc_title: "",
                osc_progress: "",
            },
        );
        if screen_rule == "transcript_viewer" || screen_state == "blocked" {
            return (screen_state.into(), screen_rule.into());
        }
    }
    if matches!(rule, "osc_title_working" | "osc_title_blocked")
        && !title.is_empty()
        && matches!(id, "claude" | "codex")
        && classify(id, screen, "").0 == "idle"
    {
        return ("unknown".into(), "title_screen_conflict".into());
    }
    if state == "idle"
        && rule == "live_prompt_box"
        && id == "claude"
        && manifest::prompt_box_body(screen).is_none_or(|s| s.trim() != "❯")
    {
        return ("unknown".into(), "composer_has_text".into());
    }
    if state == "idle" && rule == "composer_idle" && id == "qwen" {
        let prompt = screen
            .lines()
            .rev()
            .take(30)
            .find_map(|s| s.trim_start().strip_prefix('>'));
        if !prompt.is_some_and(|p| {
            matches!(
                p.trim().to_ascii_lowercase().trim_end_matches('.'),
                "type your message"
                    | "type your message or @path/to/file"
                    | "your message or @path/to/file"
                    | "@path/to/file"
            )
        }) {
            return ("unknown".into(), "composer_has_text".into());
        }
    }
    if id == "codex" && !matches!(state, "working" | "blocked") && rule != "transcript_viewer" {
        let recent: Vec<_> = screen
            .lines()
            .rev()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(9)
            .collect();
        // Inspect the live footer and at most its adjacent status above the composer.
        let prompt_pos = recent.iter().position(|line| line.starts_with('›'));
        let limit = prompt_pos.map_or(3, |pos| pos + 2).min(recent.len());
        if screen.contains("Pursuing goal") {
            static GOAL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            let goal = GOAL.get_or_init(|| {
                regex::Regex::new(
                    r"(?:^|[·•]\s*)Pursuing goal \([0-9]+[hms](?: [0-9]+[ms])*\)(?:$|\s+·)",
                )
                .unwrap()
            });
            let footer = &recent[..limit];
            let wrapped = recent.windows(2).take(limit).any(|pair| {
                pair[1].ends_with("Pursuing goal")
                    && goal.is_match(&format!("{} {}", pair[1], pair[0]))
            });
            if wrapped
                || footer
                    .iter()
                    .any(|line| !line.starts_with('›') && goal.is_match(line))
            {
                return ("working".into(), "codex_pursuing_goal".into());
            }
        }
        if let Some(prompt) = prompt_pos {
            let active_hint = recent[..prompt].iter().any(|s| {
                s.ends_with("· esc to interrupt")
                    || s.strip_prefix("← for agents · esc to interrupt")
                        .is_some_and(|rest| rest.trim_start().starts_with('⚠'))
            });
            // The row Codex draws its status on: the first line above the
            // composer that is not a queued message or a separator rule.
            let status = recent[prompt + 1..].iter().copied().find(|s| {
                !s.starts_with('↳') && !(s.starts_with("────") && s.chars().all(|c| c == '─'))
            });
            let reading = status.and_then(manifest::final_timer_is_live);
            // A finished summary may quote the hint before its own duration (#48).
            let timer = reading != Some(false)
                && status.is_some_and(|s| {
                    s.starts_with("• ") && s.contains(" (") && s.contains("esc to interrupt)")
                });
            if active_hint || timer {
                return ("working".into(), "codex_active_footer".into());
            }
            // A queued message directly above the composer is never refined to
            // idle by the empty composer below. It does not prove on its own
            // that a turn runs: working only under a live timer or Codex's own
            // "Working (12s)" status, never under a bare duration, which also
            // ends finished summaries.
            if recent.get(prompt + 1).is_some_and(|s| s.starts_with('↳')) {
                let above = recent[prompt + 1..].iter().copied().find(|s| !s.starts_with('↳'));
                if above.is_some_and(|s| {
                    manifest::final_timer_is_live(s) == Some(true)
                        || manifest::hintless_working_timer(s)
                }) {
                    return ("working".into(), "codex_active_footer".into());
                }
                return ("unknown".into(), "codex_queued_input".into());
            }
            // The status row ends in a timer that was not accepted as live
            // above. Without the interrupt hint it may still be a live status
            // whose hint is hidden or did not fit, whatever its label, so the
            // composer below does not outrank it and the manifest's reading
            // stands. Only a label ending in a completion word is a finished
            // summary (review N1).
            if reading.is_some() && !status.is_some_and(finished_summary) {
                return (state.into(), rule.into());
            }
        }
    }
    if id == "codex" {
        // Only a fresh, empty composer with a recognized footer can refine
        // the default fallback. A normal shell prompt or hostname is insufficient.
        if state == "unknown"
            && matches!(
                rule,
                "osc_title_idle" | "no_match" | "ambiguous_elapsed_summary"
            )
        {
            // Modern Codex draws a rule beneath the composer and wraps its
            // model/status lines in narrow panes. Match only the live footer.
            let tail: Vec<_> = screen
                .lines()
                .rev()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(6)
                .collect();
            if let Some(pos) = tail.iter().position(|l| l.starts_with('›')) {
                let side = side_placeholder(tail[pos]);
                let footer = tail[0].trim_end_matches('│').trim_end();
                if !side && !matches!(tail[pos], "›" | "› Ask Codex to do anything") {
                    return (state.into(), rule.into());
                }
                // The compact UI omits the separator rule. Require the exact
                // untouched placeholder, a model marker and the shortcuts line.
                if (2..=5).contains(&pos)
                    && (tail[pos] == "› Ask Codex to do anything" || side)
                    && (footer.contains("? for shortcuts")
                        || (side && footer == "← for agents · ^/ for side"))
                    && tail[1..pos].iter().any(|line| {
                        line.contains('·')
                            && line.split_whitespace().any(|word| {
                                word.strip_prefix("GPT-").is_some_and(|rest| {
                                    rest.starts_with(|c: char| c.is_ascii_digit())
                                })
                            })
                    })
                    && !tail[..pos]
                        .iter()
                        .any(|line| line.contains("interrupt") || line.contains("queued"))
                {
                    if tail[0].contains("Goal achieved") {
                        return ("done".into(), "codex_goal_achieved".into());
                    }
                    return ("idle".into(), "codex_compact_ready".into());
                }
                if (3..=5).contains(&pos)
                    && tail[pos - 1].starts_with("────")
                    && tail[pos - 1].chars().all(|c| c == '─')
                    && tail[pos - 2]
                        .split_once('·')
                        .is_some_and(|(name, context)| {
                            !name.trim().is_empty() && !context.trim().is_empty()
                        })
                    && tail[0].contains("? for shortcuts")
                    && !tail[..pos]
                        .iter()
                        .any(|s| s.contains("interrupt") || s.contains("queued"))
                {
                    if tail[0].contains("Goal achieved") {
                        return ("done".into(), "codex_goal_achieved".into());
                    }
                    return ("idle".into(), "codex_footer_ready".into());
                }
            }
            let mut lines = screen
                .lines()
                .rev()
                .map(str::trim)
                .filter(|line| !line.is_empty());
            let footer = lines.next().unwrap_or_default();
            let prompt = lines.next().unwrap_or_default();
            if matches!(prompt, "›" | "› Ask Codex to do anything") {
                if footer.split_once(" · ").is_some_and(|(name, progress)| {
                    !name.trim().is_empty()
                        && progress.split_whitespace().any(|part| {
                            part.strip_suffix('%')
                                .and_then(|v| v.parse::<u8>().ok())
                                .is_some_and(|n| n <= 100)
                        })
                        && progress.contains(" left")
                }) {
                    return ("idle".into(), "codex_empty_composer".into());
                }
                if footer == "Goal achieved"
                    || (footer.starts_with("Goal achieved (") && footer.ends_with(')'))
                {
                    return ("done".into(), "codex_goal_achieved".into());
                }
            }
        }
    }
    (state.into(), rule.into())
}

// A line whose final timer has no interrupt hint and whose label ends in a
// completion word, as in "• Build finished (42s)" or "passed (12s)". Any other
// label above a bare duration may be a live status whose hint is hidden or did
// not fit ("• Running tests (12s)"), so only these lines are finished
// summaries that an empty composer may outrank from the status row.
fn finished_summary(line: &str) -> bool {
    static DONE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    manifest::final_timer_is_live(line) == Some(false)
        && !manifest::hintless_working_timer(line)
        && DONE
            .get_or_init(|| {
                regex::Regex::new(
                    r"(?i)^(?:.*[^A-Za-z0-9])?(?:finished|completed|succeeded|failed|passed) \((?:[0-9]+[hm] )*[0-9]+s\)(?: · [^\r\n]*)?[ \t\r]*$",
                )
                .unwrap()
            })
            .is_match(line)
}

#[cfg(test)]
mod tests {
    use super::classify;

    #[test]
    fn antigravity_idle_requires_empty_prompt_and_shortcuts_footer() {
        for (screen, expected) in [
            ("──────\n❯\n──────\n? for shortcuts", "idle"),
            (">\n? for shortcuts", "idle"),
            ("❯ draft\n──────\n? for shortcuts", "unknown"),
            ("? for shortcuts", "unknown"),
            ("❯\n──────\nesc to cancel", "working"),
            ("⠋ Thinking\n›\n──────\n? for shortcuts", "working"),
            (
                "↑/↓ Navigate · tab Amend · f full diff\nesc to cancel",
                "blocked",
            ),
        ] {
            assert_eq!(classify("agy", screen, "").0, expected, "{screen}");
        }
    }

    #[test]
    fn kiro_tool_approval_matches_each_dialog_variant() {
        let footer = "esc to close · ↑↓ to navigate";
        for (options, expected) in [
            // #55: a two-option dialog has no "always" rows; it was classified as not blocked.
            ("> Allow\n  Deny", "blocked"),
            ("  Allow\n❯ Deny", "blocked"),
            ("> Allow\n  Always allow\n  Deny\n  Always deny", "blocked"),
            (
                "> Yes, single permission\n  Trust, always allow in this session\n  No (tab to edit)",
                "blocked",
            ),
            ("> Trust entire tool\n  Entire tool (session)", "blocked"),
            // No selection marker, or no live footer: not a dialog.
            ("  Allow\n  Deny", "unknown"),
        ] {
            let screen = format!("{options}\n{footer}");
            assert_eq!(classify("kiro", &screen, "").0, expected, "{screen}");
        }
        // The same option rows in transcript text without the dialog footer.
        assert_ne!(
            classify("kiro", "> Allow\n  Deny\nI chose deny.", "").0,
            "blocked"
        );
    }

    #[test]
    fn screen_dialogs_and_transcripts_override_busy_titles() {
        for (agent, screen, title, rule) in [
            (
                "claude",
                "Enter to confirm · Esc to cancel",
                "◐ Writing",
                "live_blocked_form",
            ),
            (
                "qwen",
                "⠏ Waiting for user confirmation...",
                "◐ qwen",
                "waiting_for_confirmation",
            ),
            (
                "hermes",
                "1. Allow once\n2. Deny\nEnter to confirm",
                "⏳ Hermes",
                "dangerous_command_approval",
            ),
            ("amp", "Run this command?", "⠋ amp", "approval_footer"),
            ("codex", "Allow command?", "⠋ kovan", "live_strong_blocker"),
        ] {
            for observed in ["", title] {
                assert_eq!(
                    classify(agent, screen, observed),
                    ("blocked".into(), rule.into()),
                    "{agent}"
                );
            }
            assert_eq!(classify(agent, "writing", title).0, "working", "{agent}");
        }
        let transcript = "Showing detailed transcript · ctrl+o to toggle";
        assert_eq!(classify("claude", transcript, "◐ Writing").0, "unknown");
        for history in [
            "Run this command?\nCompleted.\nNow running",
            "I wrote Run this command? in the guide.",
        ] {
            assert_eq!(classify("amp", history, "⠋ amp").0, "working");
        }
    }

    #[test]
    fn amp_ignores_stale_approvals_without_a_busy_title() {
        let history = "I wrote Run this command? in the guide.\nCompleted.";
        let title = "project - amp - session";
        assert_eq!(
            classify("amp", history, title),
            ("idle".into(), "osc_title_idle".into())
        );
        assert_eq!(classify("amp", history, "").0, "unknown");
        assert_eq!(
            classify("amp", &format!("{history}\n╰ amp thinking ─"), title),
            ("working".into(), "status_footer_working".into())
        );
        assert_eq!(classify("amp", "Run this command?", title).0, "blocked");
        // Every live "approve" dialog the manifest names stays blocked without a busy title (review of #117).
        for screen in [
            "approve    allow file for every session",
            "approve\nallow all for this session",
            "approve\nallow all for every session",
            "approve\ndeny with feedback",
        ] {
            assert_eq!(classify("amp", screen, title).0, "blocked", "{screen}");
        }
        // Prose that only mentions an option is not a dialog (round-2 review of #117).
        for screen in [
            "The guide explains how to approve and allow file for every session.",
            "approve\nThe guide documents allow all for this session.",
        ] {
            assert_ne!(classify("amp", screen, title).0, "blocked", "{screen}");
        }
    }

    #[test]
    fn codex_result_timers_leave_live_footer_in_control() {
        for (footer, state) in [
            ("Goal achieved (1m)", "done"),
            ("gpt-example · 75% left", "idle"),
            (
                "──────────\nlocal · project\n· medium\n? for shortcuts",
                "idle",
            ),
            (
                "──────────\nlocal · project\n? for shortcuts · Goal achieved",
                "done",
            ),
        ] {
            for result in ["finished", "completed", "succeeded", "failed"] {
                let screen = format!("• Build {result} (42s)\n\n›\n{footer}");
                assert_eq!(classify("codex", &screen, "host").0, state, "{screen}");
            }
            let busy = format!("• Working (42s • esc to interrupt)\n›\n{footer}");
            assert_eq!(classify("codex", &busy, "host").0, "working");
        }
    }

    #[test]
    fn codex_duration_summary_without_live_chrome_is_not_working() {
        // #48: five completion verbs were exempt, each only after a label and a
        // space (" passed"), so a bare "passed (12s)" and any other finished
        // summary with a duration matched the active-timer rule.
        for summary in [
            "passed (12s)",
            "• Ran cargo test (12s)",
            "• 14 tests ok (1m 2s)",
            "• Explored the repository (3s)",
        ] {
            assert_eq!(
                classify("codex", &format!("{summary}\n\n› "), "host"),
                ("unknown".into(), "ambiguous_elapsed_summary".into()),
                "{summary}"
            );
            // The duration line sits in the status row. A fresh empty composer
            // with a live footer outranks it only under a completion word
            // (review N1): any other label may be a live status whose hint is
            // hidden or did not fit.
            let finished = summary == "passed (12s)";
            for (footer, state) in [
                ("gpt-example · 75% left", "idle"),
                (
                    "──────────\nlocal · project\n· medium\n? for shortcuts",
                    "idle",
                ),
                ("Goal achieved (1m)", "done"),
            ] {
                let screen = format!("{summary}\n\n›\n{footer}");
                let expected = if finished { state } else { "unknown" };
                assert_eq!(classify("codex", &screen, "host").0, expected, "{screen}");
                // Below other output it is transcript: the composer decides (#48).
                let screen = format!("{summary}\nsome output\n\n›\n{footer}");
                assert_eq!(classify("codex", &screen, "host").0, state, "{screen}");
            }
        }
        // The interrupt hint is the live chrome, whatever the label or key.
        for live in [
            "• Working (12s • esc to interrupt)",
            "• Running tests (1m 2s • ctrl+x to interrupt)",
        ] {
            for tail in ["› ", "›\ngpt-example · 75% left"] {
                assert_eq!(
                    classify("codex", &format!("{live}\n{tail}"), "host").0,
                    "working",
                    "{live}"
                );
            }
        }
    }

    #[test]
    fn codex_interrupt_hint_counts_only_inside_the_final_timer() {
        // Review of #48: the hint was searched on the whole line.
        for summary in [
            "• Read (esc to interrupt) passed (12s)",
            "• Read docs (5s • esc to interrupt) passed (12s)",
            "• Explained how (press esc to interrupt) works (1m 2s) · 2 files",
        ] {
            assert_eq!(
                classify("codex", &format!("{summary}\n\n› "), "host"),
                ("unknown".into(), "ambiguous_elapsed_summary".into()),
                "{summary}"
            );
            // In the status row only a completion word lets the composer
            // decide (review N1).
            let ready = format!("{summary}\n\n›\ngpt-example · 75% left");
            let state = if summary.contains(" passed (") {
                "idle"
            } else {
                "unknown"
            };
            assert_eq!(classify("codex", &ready, "host").0, state, "{ready}");
        }
        // The hint in the final timer is live, with or without a status suffix.
        for live in [
            "• Read (esc to interrupt) again (12s • esc to interrupt)",
            "• Working (1h 2m 3s • esc to interrupt) · 1 background terminal running",
            "Working (12s • ctrl+x to interrupt)\r",
        ] {
            assert_eq!(
                classify("codex", &format!("{live}\n\n› "), "host").0,
                "working",
                "{live}"
            );
        }
    }

    #[test]
    fn codex_hintless_timer_needs_other_live_chrome() {
        // #48 asks for live activity chrome. A timer without the interrupt hint is
        // not chrome on its own; the spinner Codex puts in the title still is.
        let screen = "• Working (12s)\n\n› ";
        assert_eq!(
            classify("codex", screen, "host"),
            ("unknown".into(), "codex_hintless_working_timer".into())
        );
        assert_eq!(
            classify("codex", screen, "⠋ project"),
            ("working".into(), "osc_title_working".into())
        );
    }

    #[test]
    fn codex_working_status_or_queued_message_is_never_idle() {
        // Independent read of #48: both screens read working on main and idle
        // (codex_empty_composer) on 8a8b363. The hint may not have fit, and a
        // queued message exists only while a turn runs.
        let footers = [
            "gpt-example · 75% left",
            "──────────\nlocal · project\n· medium\n? for shortcuts",
            "Goal achieved (1m)",
        ];
        for status in [
            "• Working (12s)",
            "Working (1m 2s)",
            "• Working (12s) · 1 background terminal running",
        ] {
            for footer in footers {
                let screen = format!("{status}\n\n›\n{footer}");
                assert_eq!(
                    classify("codex", &screen, "host"),
                    ("unknown".into(), "codex_hintless_working_timer".into()),
                    "{screen}"
                );
                // The title spinner agrees with the screen: no conflict.
                assert_eq!(
                    classify("codex", &screen, "⠋ project").0,
                    "working",
                    "{screen}"
                );
            }
        }
        // A queued message is never idle. It is working only under a live timer
        // or Codex's own Working status: a bare duration also ends finished
        // summaries (review N2). The rule id is pinned.
        for (status, expected) in [
            ("• Working (12s)", ("working", "codex_active_footer")),
            ("Working (1m 2s)", ("working", "codex_active_footer")),
            ("• Ran cargo test (12s)", ("unknown", "codex_queued_input")),
            ("• Build finished (42s)", ("unknown", "codex_queued_input")),
        ] {
            for footer in footers {
                for queued in ["↳ queued: next step", "↳ queued: one\n↳ queued: two"] {
                    let screen = format!("{status}\n{queued}\n\n›\n{footer}");
                    assert_eq!(
                        classify("codex", &screen, "host"),
                        (expected.0.into(), expected.1.into()),
                        "{screen}"
                    );
                }
            }
        }
        // A live timer above a queued message is working. Which rule reports it
        // depends on whether the bundled rule's match runs across the `↳` line.
        for footer in footers {
            let screen =
                format!("• Working (12s • esc to interrupt)\n↳ queued: next step\n\n›\n{footer}");
            let (state, rule) = classify("codex", &screen, "host");
            assert_eq!(state, "working", "{screen}");
            assert!(
                matches!(rule.as_str(), "screen_working_fallback" | "codex_active_footer"),
                "{rule} {screen}"
            );
        }
        // A queued message without a status timer above it is still not idle.
        for footer in footers {
            let screen = format!("• Reading files\n↳ queued: next step\n\n›\n{footer}");
            assert_eq!(
                classify("codex", &screen, "host"),
                ("unknown".into(), "codex_queued_input".into()),
                "{screen}"
            );
        }
        // A summary in the status row: unknown unless its label ends in a
        // completion word (review N1), and unknown above a bare prompt.
        assert_eq!(
            classify(
                "codex",
                "• Ran cargo test (12s)\n\n›\ngpt-example · 75% left",
                "host"
            ),
            ("unknown".into(), "ambiguous_elapsed_summary".into())
        );
        assert_eq!(
            classify(
                "codex",
                "• Build finished (42s)\n\n›\ngpt-example · 75% left",
                "host"
            ),
            ("idle".into(), "codex_empty_composer".into())
        );
        // Below other output the summary is transcript: the composer decides.
        assert_eq!(
            classify(
                "codex",
                "• Ran cargo test (12s)\nsome output\n\n›\ngpt-example · 75% left",
                "host"
            ),
            ("idle".into(), "codex_empty_composer".into())
        );
        assert_eq!(
            classify("codex", "• Ran cargo test (12s)\n\n› ", "host"),
            ("unknown".into(), "ambiguous_elapsed_summary".into())
        );
    }

    #[test]
    fn codex_two_timers_on_one_screen_never_read_idle() {
        // Claude API review of #48, D3: the first timer line of the matched block
        // decided, so a finished summary above a live status hid it.
        let footers = [
            "gpt-example · 75% left",
            "──────────\nlocal · project\n· medium\n? for shortcuts",
        ];
        for block in [
            // Reduced-motion status (no bullet) under a finished summary.
            "passed (12s)\nRunning tests (1m 2s • ctrl+x to interrupt)",
            "passed (12s)\nsome output\nRunning tests (1m 2s • ctrl+x to interrupt) · 1 job",
            // A live status with a later line that ends in a bare duration.
            "Working (12s • ctrl+x to interrupt)\nretry the build (3s)",
            "• Working (12s • esc to interrupt)\nretry the build (3s)",
        ] {
            for footer in footers {
                let screen = format!("{block}\n\n›\n{footer}");
                assert_eq!(
                    classify("codex", &screen, "host"),
                    ("working".into(), "screen_working_fallback".into()),
                    "{screen}"
                );
            }
            assert_eq!(
                classify("codex", &format!("{block}\n\n› "), "host").0,
                "working",
                "{block}"
            );
        }
        // A bulleted summary cannot continue into a later bulleted status: the
        // bundled rule matches the status alone.
        let screen = "• Ran cargo test (12s)\n• Running tests (1m 2s • ctrl+x to interrupt)\n\n›\ngpt-example · 75% left";
        assert_eq!(
            classify("codex", screen, "host"),
            ("working".into(), "screen_working_fallback".into())
        );
        // A hintless Working status anywhere in the block is never idle.
        for footer in footers {
            let screen = format!("passed (12s)\nWorking (1m 2s)\n\n›\n{footer}");
            assert_eq!(
                classify("codex", &screen, "host"),
                ("unknown".into(), "codex_hintless_working_timer".into()),
                "{screen}"
            );
        }
        // Two finished summaries stay a summary (#48). The composer decides
        // when the one in the status row ends in a completion word (N1).
        assert_eq!(
            classify("codex", "passed (12s)\nok (3s)\n\n› ", "host"),
            ("unknown".into(), "ambiguous_elapsed_summary".into())
        );
        assert_eq!(
            classify(
                "codex",
                "ok (3s)\npassed (12s)\n\n›\ngpt-example · 75% left",
                "host"
            ),
            ("idle".into(), "codex_empty_composer".into())
        );
        assert_eq!(
            classify(
                "codex",
                "passed (12s)\nok (3s)\n\n›\ngpt-example · 75% left",
                "host"
            ),
            ("unknown".into(), "ambiguous_elapsed_summary".into())
        );
    }

    #[test]
    fn codex_live_timer_survives_trailing_whitespace_and_names_its_rule() {
        // Review D4: a status row padded with spaces was not parsed, read
        // unknown and was then refined to idle. D5: the working path is pinned.
        for live in [
            "• Running tests (1m 2s • ctrl+x to interrupt)",
            "• Running tests (1m 2s • ctrl+x to interrupt)   ",
            "Working (12s • ctrl+x to interrupt) \t",
            "• Working (12s • esc to interrupt) · 1 background terminal running  ",
        ] {
            for tail in [
                "› ",
                "›\ngpt-example · 75% left",
                "›\n──────────\nlocal · project\n· medium\n? for shortcuts",
            ] {
                assert_eq!(
                    classify("codex", &format!("{live}\n\n{tail}"), "host"),
                    ("working".into(), "screen_working_fallback".into()),
                    "{live:?} {tail:?}"
                );
            }
        }
        // A padded summary is still a summary.
        assert_eq!(
            classify("codex", "passed (12s)   \n\n› ", "host"),
            ("unknown".into(), "ambiguous_elapsed_summary".into())
        );
    }

    #[test]
    fn codex_unsure_timer_readings_are_unknown_never_idle() {
        // Review D1: the hintless Working reading keeps a rule id that the
        // empty-composer refinement does not accept. The unparsed reading is
        // covered by codex_refinements_are_pinned_by_rule_id below.
        let footers = [
            "gpt-example · 75% left",
            "──────────\nlocal · project\n· medium\n? for shortcuts",
            "Goal achieved (1m)",
        ];
        for status in [
            "• Working (12s)",
            "◦ Working (2h 1m 3s)",
            "Working (12s)   ",
            "• Working (12s) · 1 background terminal running",
            "passed (12s)\nWorking (12s)",
        ] {
            for footer in footers {
                let screen = format!("{status}\n\n›\n{footer}");
                let (state, rule) = classify("codex", &screen, "host");
                assert_eq!(state, "unknown", "{screen}");
                assert_eq!(rule, "codex_hintless_working_timer", "{screen}");
            }
        }
    }

    #[test]
    fn codex_hintless_timer_in_the_status_row_is_never_idle() {
        // Claude API review N1: only the label `Working` was protected. A live
        // status with another label and a hidden hint read
        // ambiguous_elapsed_summary, and the composer below refined it to idle.
        let footers = [
            "gpt-example · 75% left",
            "──────────\nlocal · project\n· medium\n? for shortcuts",
            "Goal achieved (1m)",
        ];
        for status in [
            "• Running tests (1m 2s)",
            "Running tests (1m 2s)",
            "• Exploring (12s) · 1 background terminal running",
            "passed (12s)\n• Running tests (1m 2s)",
        ] {
            for footer in footers {
                let screen = format!("{status}\n\n›\n{footer}");
                assert_eq!(
                    classify("codex", &screen, "host"),
                    ("unknown".into(), "ambiguous_elapsed_summary".into()),
                    "{screen}"
                );
                // The title spinner agrees with the screen: no conflict.
                assert_eq!(
                    classify("codex", &screen, "⠋ project"),
                    ("working".into(), "osc_title_working".into()),
                    "{screen}"
                );
            }
        }
        // The status row is also found above the composer's separator rule,
        // whatever reading the bundled rules left.
        let boxed =
            "──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · project\n? for shortcuts";
        let refined = |status: &str, rule: &str| {
            super::refine("codex", &format!("{status}\n{boxed}"), "", "unknown", rule)
        };
        for rule in ["no_match", "osc_title_idle", "ambiguous_elapsed_summary"] {
            assert_eq!(
                refined("• Running tests (12s)", rule),
                ("unknown".into(), rule.into())
            );
            assert_eq!(
                refined("• Build finished (12s)", rule),
                ("idle".into(), "codex_compact_ready".into())
            );
        }
        // Only a completion word makes a hintless timer line a finished summary.
        for (line, finished) in [
            ("passed (12s)", true),
            ("• Build finished (42s)", true),
            ("• Build Failed (1m 2s) · 2 files", true),
            ("• Read docs (5s • esc to interrupt) passed (12s)", true),
            ("• Running tests (1m 2s)", false),
            ("• Ran cargo test (12s)", false),
            ("• unsurpassed (12s)", false),
            ("• Working (12s)", false),
            ("Working (12s) · job passed (3s)", false),
            ("• Tests passed (12s • esc to interrupt)", false),
            ("• Build finished", false),
        ] {
            assert_eq!(super::finished_summary(line), finished, "{line}");
        }
    }

    #[test]
    fn codex_refinements_are_pinned_by_rule_id() {
        // Reviews D5, N2 and N3. The bundled rules report most of these screens
        // themselves, so `refine` is given the reading they would leave behind
        // if they did not. Each branch is then pinned by its own rule id.
        let read = |above: &str, rule: &str| {
            let screen = format!("{above}\n\n›\ngpt-example · 75% left");
            super::refine("codex", &screen, "host", "unknown", rule)
        };
        let is = |state: &str, rule: &str| (state.to_string(), rule.to_string());
        // D5: the hinted timer in the status row, and the guard beside it.
        for live in [
            "• Working (12s • esc to interrupt)",
            "• Working (12s • esc to interrupt) · 1 background terminal running",
            // The hint without a timer keeps its working reading.
            "• Thinking (esc to interrupt)",
        ] {
            assert_eq!(
                read(live, "no_match"),
                is("working", "codex_active_footer"),
                "{live}"
            );
        }
        // A quoted hint before the line's own duration is not chrome (#48).
        assert_eq!(
            read("• Read docs (5s • esc to interrupt) passed (12s)", "no_match"),
            is("idle", "codex_empty_composer")
        );
        assert_eq!(
            read("• Read docs (5s • esc to interrupt) works (12s)", "no_match"),
            is("unknown", "no_match")
        );
        // N2: under a queued message only a live timer or Codex's own Working
        // status is working. A bare duration is not, whatever its label.
        for (status, expected) in [
            (
                "Running tests (1m 2s • ctrl+x to interrupt)",
                is("working", "codex_active_footer"),
            ),
            ("• Working (12s)", is("working", "codex_active_footer")),
            ("• Ran cargo test (12s)", is("unknown", "codex_queued_input")),
            ("passed (12s)", is("unknown", "codex_queued_input")),
            ("• Reading files", is("unknown", "codex_queued_input")),
        ] {
            let above = format!("{status}\n↳ queued: next step");
            assert_eq!(read(&above, "no_match"), expected, "{status}");
        }
        // N3: a reading the composer must not outrank stays what it is under
        // every recognized footer. The summary reading is the control: it is
        // refined on the same screens, so these assertions can fail.
        for (footer, ready) in [
            ("gpt-example · 75% left", is("idle", "codex_empty_composer")),
            (
                "──────────\nlocal · project\n· medium\n? for shortcuts",
                is("idle", "codex_footer_ready"),
            ),
            ("Goal achieved (1m)", is("done", "codex_goal_achieved")),
        ] {
            let screen = format!("• Done.\n\n›\n{footer}");
            for rule in ["codex_unparsed_timer", "codex_hintless_working_timer"] {
                assert_eq!(
                    super::refine("codex", &screen, "host", "unknown", rule),
                    is("unknown", rule),
                    "{screen}"
                );
            }
            assert_eq!(
                super::refine("codex", &screen, "host", "unknown", "ambiguous_elapsed_summary"),
                ready,
                "{screen}"
            );
        }
    }

    #[test]
    fn cline_fallback_and_gemini_drafts_are_inconclusive() {
        assert_eq!(
            classify("cline", "Error: configuration unavailable", "host").0,
            "unknown"
        );
        assert_eq!(
            classify("cline", "Thinking... (esc to cancel)", "host").0,
            "working"
        );
        for text in [
            "❯ summarize yesterday’s meeting",
            "❯ explain shallow copies",
            "❯ explain deep copies",
            "❯ allow more time",
        ] {
            assert_eq!(classify("gemini", text, "").0, "unknown", "{text}");
        }
        for text in [
            "❯ Yes, allow once",
            "❯ 1. Yes, allow once",
            "Do you want to proceed?\n❯ Yes",
        ] {
            assert_eq!(classify("gemini", text, "").0, "blocked", "{text}");
        }
    }

    #[test]
    fn direct_codex_binaries_require_full_names() {
        for name in [
            "/opt/bin/codex",
            "codex-cli",
            "codex-x86_64-unknown-linux-gnu",
            "codex-aarch64-unknown-linux-musl",
            "codex-x86_64-apple-darwin",
        ] {
            assert_eq!(classify(name, "Allow command?", "").0, "blocked", "{name}");
        }
        for name in ["codex-helper", "codex-x86_64-un", "codex-aarch64-u"] {
            assert_eq!(super::canonical_agent(name), None);
        }
    }

    #[test]
    fn codex_footer_without_a_model_prefix() {
        let frame =
            "› Ask Codex to do anything\n──────────\nlocal-model · project\n? for shortcuts";
        assert_eq!(classify("codex", frame, "host").0, "idle");
        assert_eq!(
            classify("codex", &format!("{frame} · Goal achieved"), "host").0,
            "done"
        );
        assert_eq!(classify("codex", "›\nsample · 72% left", "host").0, "idle");
        assert_eq!(
            classify("codex", "› draft\nsample · 72% left", "host").0,
            "unknown"
        );
    }
    #[test]
    fn codex_live_approval_precedes_a_busy_title_and_goal() {
        assert_eq!(
            classify(
                "codex",
                "Allow command?\n? for shortcuts · Pursuing goal (47s)",
                "⠋ kovan"
            )
            .0,
            "blocked"
        );
        let ready = "› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts";
        for title in ["Action Required", "⠋ kovan"] {
            assert_eq!(classify("codex", ready, title).1, "title_screen_conflict");
        }
        for header in [
            "• Running tests (12s • esc to interrupt)",
            "• Working (9s • esc to interrupt)\n↳ follow-up message",
        ] {
            assert_eq!(
                classify("codex", &format!("{header}\n{ready}"), "").0,
                "working"
            );
        }
    }

    #[test]
    fn wrapped_codex_footer_does_not_hide_goal_or_scroll() {
        let footer =
            "› Ask Codex to do anything\n──────────────\nGPT-6 · studio\n· medium\n? for shortcuts";
        for progress in ["Pursuing goal (47s)", "Pursuing goal\n(2m 1s)"] {
            assert_eq!(
                classify("codex", &format!("Goal achieved\n{progress}\n{footer}"), "").0,
                "working"
            );
        }
        for scroll in ["Earlier messages\navailable", "↓ Back to\nbottom · esc"] {
            assert_eq!(
                classify("codex", &format!("{scroll}\n{footer}"), "").0,
                "blocked"
            );
        }
        assert_eq!(
            classify(
                "codex",
                &format!("Pursuing goal (4s)\n• Completed work\n{footer}"),
                ""
            )
            .0,
            "idle"
        );
    }

    #[test]
    fn draft_composers_never_count_as_ready() {
        for (kind, screen) in [
            ("claude", "────────\n❯ review file\n────────"),
            ("claude", "────────\n❯\nwrapped draft\n────────"),
            ("qwen", "> please fix @path/to/file"),
            ("qwen", "> Type your message\n> my draft"),
        ] {
            assert_ne!(classify(kind, screen, "").0, "idle", "{screen}");
        }
        assert_eq!(
            classify("qwen", "> Type your message or @path/to/file", "").0,
            "idle"
        );
    }

    #[test]
    fn side_panel_requires_empty_input_and_a_live_footer() {
        let frame="› Ask Codex to do anything   │\nGPT-6.3-Astra medium · 36% left   │\n← for agents · ^/ for side   │";
        for title in ["", "host"] {
            assert_eq!(classify("codex", frame, title).0, "idle");
        }
        for changed in [
            frame.replace("anything", "anything draft"),
            frame.replace("GPT-6.3", "example"),
            frame.replace("medium", "queued"),
            frame.replace("^/ for side", "esc to interrupt"),
            format!("Earlier messages available    │\n{frame}"),
            format!("• Working (1m 4s • esc to interrupt)\n{frame}"),
        ] {
            assert_ne!(classify("codex", &changed, "").0, "idle", "{changed}");
        }
    }

    #[test]
    fn codex_compact_model_footer_needs_an_empty_live_composer() {
        let frame="› Ask Codex to do anything\nGPT-6.x Astra · demo · medium\n← to return · ? for shortcuts";
        assert_eq!(classify("codex", frame, "host").0, "idle");
        assert_eq!(
            classify("codex", &format!("{frame} · Goal achieved"), "host").0,
            "done"
        );
        assert_eq!(
            classify("codex", &frame.replace(" · medium", "\n· medium"), "host").0,
            "idle"
        );
        for invalid in [
            frame.replace("Ask Codex to do anything", "draft"),
            frame.replace("GPT-6.x", "example"),
            frame.replace("? for shortcuts", "unknown"),
            frame.replace("medium", "queued"),
            format!("• Working (1m 4s • esc to interrupt)\n{frame}"),
        ] {
            assert_ne!(classify("codex", &invalid, "host").0, "idle");
        }
    }

    #[test]
    fn codex_wrapped_footers_require_a_clean_composer() {
        let frame="› Ask Codex to do anything\n──────────────\nGPT-6 · project\n· medium\n? for shortcuts";
        assert_eq!(classify("codex", frame, "host").0, "idle");
        assert_eq!(
            classify("codex", &format!("{frame} · Goal achieved (2m)"), "host").0,
            "done"
        );
        assert_eq!(
            classify(
                "codex",
                &frame.replace("› Ask Codex to do anything", "› unfinished text"),
                "host"
            )
            .0,
            "unknown"
        );
        assert_ne!(
            classify(
                "codex",
                &format!("• Working (1m 4s • esc to interrupt)\n{frame}"),
                "host"
            )
            .0,
            "idle"
        );
    }
    #[test]
    fn no_fallback_to_idle_for_unrecognized_frames_or_generic_titles() {
        for (agent, screen, title) in [
            ("claude", "arbitrary output", ""),
            ("codex", "arbitrary output", "host"),
            ("codex", "", ""),
            ("bash", "Allow command?", "Action Required"),
        ] {
            assert_eq!(classify(agent, screen, title).0, "unknown");
        }
    }

    #[test]
    fn codex_working_and_blocked_signals_outrank_title_idle() {
        let screen = "• Working (1m 4s • esc to interrupt)\n› ";
        assert_eq!(
            classify("codex", screen, "host"),
            ("working".into(), "screen_working_fallback".into())
        );
        assert_eq!(
            classify("codex", screen, "Action Required"),
            ("blocked".into(), "osc_title_blocked".into())
        );
        assert_eq!(classify("codex", "Allow command?", "").0, "blocked");
    }

    #[test]
    fn codex_summaries_and_stale_titles() {
        assert_eq!(
            classify("codex", "• Build finished (42s)\n\n› ", "host").0,
            "unknown"
        );
        assert_eq!(classify("codex", "Allow command?", "⠋ kovan").0, "blocked");
        assert_eq!(
            classify("codex", "›\ngpt-example · 75% left", "host").0,
            "idle"
        );
        assert_eq!(
            classify("codex", "› draft\ngpt-example · 75% left", "host").0,
            "unknown"
        );
        assert_eq!(classify("codex", "›\nGoal achieved (1m)", "host").0, "done");
    }

    #[test]
    fn transcript_is_not_a_live_prompt() {
        let text = "Showing detailed transcript · ctrl+o to toggle";
        assert_eq!(
            classify("claude", text, "✳ waiting"),
            ("unknown".into(), "transcript_viewer".into())
        );
    }

    #[test]
    fn claude_prompt_recognizes_crlf_and_aliases() {
        let frame = "──────\r\n❯\r\n──────\r\n";
        assert_eq!(
            classify("/usr/bin/claude-code", frame, ""),
            ("idle".into(), "live_prompt_box".into())
        );
        assert_eq!(
            classify("claude", "Enter to confirm · Esc to cancel", "").0,
            "blocked"
        );
    }

    #[test]
    fn claude_background_counts_override_idle_only_in_the_footer() {
        for (footer, expected) in [
            ("1 background task", "working"),
            (
                "⏵⏵ accept edits on · 2 background tasks · ↓ to view",
                "working",
            ),
            ("1 background agent (22m)", "working"),
            ("12 background agents", "working"),
            // Footers captured from live HPZ Claude Code panes (2026-12-18).
            (
                "⏵⏵ bypass permissions on · 2 background tasks · ← 5 agents · ↓ to manage",
                "working",
            ),
            (
                "⏵⏵ bypass permissions on · 1 shell · ← 5 agents · ↓ to manage",
                "idle",
            ),
            ("0 background tasks", "idle"),
            ("I started 2 background agents", "idle"),
            (
                "Enter to confirm · Esc to cancel · 1 background task",
                "blocked",
            ),
        ] {
            let screen = format!("2 background tasks\n──────\n❯\n──────\n  {footer}\n");
            assert_eq!(
                classify("claude", &screen, "✳ waiting").0,
                expected,
                "{footer}"
            );
        }
    }

    #[test]
    fn claude_busy_title_conflicts_only_with_a_ready_composer() {
        let ready = "──────\r\n❯\r\n──────\r\n";
        assert_eq!(
            classify("claude", ready, "◐ Writing"),
            ("unknown".into(), "title_screen_conflict".into())
        );
        let draft = ready.replace('❯', "❯ draft");
        assert_eq!(classify("claude", &draft, "◐ Writing").0, "working");
    }

    #[test]
    fn gemini_confirmation_has_priority_over_working() {
        let screen = "│ Allow execution\nEsc to cancel";
        assert_eq!(classify("gemini", screen, "").0, "blocked");
    }
}

#[cfg(test)]
#[test]
fn active_scroll_marker_supersedes_a_ready_footer() {
    let composer =
        "› Ask Codex to do anything\n──────────────\nGPT-6 · project\n· medium\n? for shortcuts";
    let marker = "New activity · ↓ Back to bottom · esc";
    assert_eq!(classify("codex", composer, "").0, "idle");
    assert_eq!(
        classify("codex", &format!("  {marker}\n\n{composer}"), ""),
        ("blocked".into(), "codex_scrolled".into())
    );
    assert_eq!(
        classify(
            "codex",
            &format!("Documentation for {marker}\n{composer}"),
            ""
        )
        .0,
        "idle"
    );
}

#[cfg(test)]
#[test]
fn goal_progress_and_scroll_are_never_ready() {
    let base =
        "› Ask Codex to do anything\nGPT-6.x Astra · demo · medium\n← to return · ? for shortcuts";
    let current = format!("Goal achieved\n{base} · Pursuing goal (47s)");
    assert_eq!(classify("codex", &current, "").0, "working");
    for marker in [
        "Earlier messages available",
        "↓ Back to bottom",
        "Back to bottom",
    ] {
        assert_eq!(
            classify("codex", &format!("{marker}\n{base}"), "").0,
            "blocked"
        );
    }
    assert_eq!(
        classify("codex", &format!("Pursuing goal (47s)\n{base}"), "").0,
        "working"
    );
    assert_eq!(
        classify(
            "codex",
            &format!("Pursuing goal (47s)\n• Completed review\n{base}"),
            ""
        )
        .0,
        "idle"
    );
}

#[cfg(test)]
#[test]
fn codex_rule_separated_activity_without_a_title() {
    let base="──────────\n› Ask Codex to do anything\n──────────\nExample · GPT-6 high · medium\n← for agents · ? for shortcuts";
    let active = format!("• Working (4s • esc to interrupt)\n{base}");
    assert_eq!(classify("codex", &active, "").0, "working");
    assert_eq!(
        classify(
            "codex",
            &base.replace("? for shortcuts", "esc to interrupt"),
            ""
        )
        .0,
        "working"
    );
    assert_eq!(classify("codex", base, "").0, "idle");
}
