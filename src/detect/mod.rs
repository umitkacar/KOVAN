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

/// The OSC 9;4 payload the manifests match, from tmux's `pane_pb_state:pane_pb_progress`.
/// tmux reports `hidden` both for a cleared bar and for a pane that never set one, so a
/// hidden bar is no evidence: progress can add working or blocked, never establish idle.
pub fn osc_progress(bar: &str) -> String {
    let (state, percent) = bar.split_once(':').unwrap_or((bar, ""));
    let percent = percent.parse::<u8>().ok().filter(|n| *n <= 100);
    match (state, percent) {
        ("indeterminate", _) => "4;3".into(),
        ("normal", Some(n)) => format!("4;1;{n}"),
        ("error", Some(n)) => format!("4;2;{n}"),
        ("paused", Some(n)) => format!("4;4;{n}"),
        _ => String::new(),
    }
}

/// Return state and a rule identifier, never the pane's text or title.
pub fn classify(agent: &str, screen: &str, title: &str) -> (String, String) {
    classify_with_progress(agent, screen, title, "")
}

/// `progress` is an OSC 9;4 payload from [`osc_progress`], or empty. It enters the manifest
/// at each progress rule's own priority, like the title. The screen-only checks below
/// (a lagging title, a title and screen conflict) deliberately leave it out.
pub fn classify_with_progress(
    agent: &str,
    screen: &str,
    title: &str,
    progress: &str,
) -> (String, String) {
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
            osc_progress: progress,
        },
    );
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
            let timer = recent[prompt + 1..]
                .iter()
                .find(|s| {
                    !s.starts_with('↳') && !(s.starts_with("────") && s.chars().all(|c| c == '─'))
                })
                .is_some_and(|s| {
                    s.starts_with("• ") && s.contains(" (") && s.contains("esc to interrupt)")
                });
            if active_hint || timer {
                return ("working".into(), "codex_active_footer".into());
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

#[cfg(test)]
mod tests {
    use super::{classify, classify_with_progress, osc_progress};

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
    fn progress_bar_reaches_the_manifest_rules_and_never_implies_idle() {
        // #57: the progress region was always empty, so these rules could not fire.
        for (bar, payload) in [
            ("indeterminate:0", "4;3"),
            ("indeterminate:40", "4;3"),
            ("normal:40", "4;1;40"),
            ("error:100", "4;2;100"),
            ("paused:7", "4;4;7"),
            ("hidden:0", ""),
            ("hidden:40", ""),
            ("normal:101", ""),
            ("normal:", ""),
            ("", ""),
            (":", ""),
            ("other:1", ""),
        ] {
            assert_eq!(osc_progress(bar), payload, "{bar}");
        }
        let with = |agent, bar| classify_with_progress(agent, "", "host", &osc_progress(bar));
        for (agent, state, rule) in [
            ("kiro", "working", "osc_progress_working"),
            ("qwen", "working", "osc_tool_progress_working"),
            ("letta", "blocked", "osc_progress_blocked"),
        ] {
            assert_eq!(
                with(agent, "indeterminate:0"),
                (state.into(), rule.into()),
                "{agent}"
            );
        }
        // A hidden bar is also what a pane that never set one reports: it yields no
        // payload at all (table above), so no progress rule can see it. That no emitted
        // payload reads idle is proved in progress_never_establishes_idle.
        // A higher-priority screen rule still wins: Kiro's ready prompt outranks the bar.
        let ready = "> ask a question or describe a task";
        assert_eq!(
            classify_with_progress("kiro", ready, "host", "4;3"),
            ("idle".into(), "live_prompt_idle".into())
        );
    }

    /// Every payload `osc_progress` can emit.
    fn emitted_payloads() -> Vec<String> {
        let mut payloads = vec!["4;3".to_owned()];
        for state in [1, 2, 4] {
            payloads.extend((0..=100).map(|n| format!("4;{state};{n}")));
        }
        payloads
    }

    #[test]
    fn progress_never_establishes_idle() {
        // Review of #57, D1. Two manifests carry an idle progress rule (Claude `^4;0`,
        // Grok `^4;0;0$`). A cleared bar and a pane without a bar are the same to tmux,
        // so `osc_progress` must never emit a payload those rules accept.
        let payloads = emitted_payloads();
        assert_eq!(payloads.len(), 304);
        // The emitter produces exactly this set, for every state tmux can name and
        // every percent, valid or not.
        let mut emitted = std::collections::BTreeSet::new();
        for state in [
            "hidden",
            "normal",
            "error",
            "indeterminate",
            "paused",
            "",
            "idle",
            "0",
            "4;0",
        ] {
            for percent in (-1..=101).map(|n: i32| n.to_string()).chain([
                "".into(),
                "0;0".into(),
                " 0".into(),
                "+0".into(),
                "x".into(),
            ]) {
                let payload = osc_progress(&format!("{state}:{percent}"));
                assert!(
                    !payload.starts_with("4;0"),
                    "{state}:{percent} -> {payload}"
                );
                if state == "hidden" {
                    assert_eq!(payload, "", "{percent}");
                }
                if !payload.is_empty() {
                    emitted.insert(payload);
                }
            }
            // Without a separator only the indeterminate bar, which has no percent, reads.
            let bare = if state == "indeterminate" { "4;3" } else { "" };
            assert_eq!(osc_progress(state), bare, "{state}");
        }
        let expected: std::collections::BTreeSet<String> = payloads.iter().cloned().collect();
        // `+0` parses as 0 and is one of the expected payloads.
        assert_eq!(emitted, expected);

        // On screens and titles that are not idle by themselves, no agent becomes idle
        // through any payload, and none matches an idle progress rule.
        let agents = super::manifest::bundled_ids();
        assert_eq!(agents.len(), 22);
        let mut progress_readings = 0;
        for &agent in &agents {
            for (screen, title) in [
                ("", ""),
                ("", "host"),
                ("Unrecognized UI v99", "host"),
                ("building the project", ""),
            ] {
                let without = classify(agent, screen, title);
                assert_ne!(without.0, "idle", "{agent} {screen:?} {title:?}");
                for payload in &payloads {
                    let with = classify_with_progress(agent, screen, title, payload);
                    assert_ne!(with.0, "idle", "{agent} {payload} {screen:?} {title:?}");
                    assert_ne!(with.1, "osc_progress_idle", "{agent} {payload} {with:?}");
                    if with != without {
                        // Only the indeterminate bar changes a reading, only for the
                        // three agents that define it, and only to working or blocked.
                        progress_readings += 1;
                        assert_eq!(payload, "4;3", "{agent} {with:?}");
                        let expected = match agent {
                            "kiro" => ("working", "osc_progress_working"),
                            "qwen" => ("working", "osc_tool_progress_working"),
                            "letta" => ("blocked", "osc_progress_blocked"),
                            other => panic!("{other} reads progress: {with:?}"),
                        };
                        assert_eq!(with, (expected.0.into(), expected.1.into()), "{agent}");
                    }
                }
            }
        }
        assert_eq!(progress_readings, 3 * 4);

        // Paused and error bars whose percent is 3 are not the indeterminate bar, and a
        // percent of 0 is not the cleared bar.
        for agent in ["kiro", "qwen", "letta", "claude", "grok"] {
            let quiet = classify(agent, "", "host");
            for payload in [
                "4;4;3", "4;2;3", "4;1;3", "4;4;0", "4;2;0", "4;1;0", "4;4;30",
            ] {
                assert_eq!(
                    classify_with_progress(agent, "", "host", payload),
                    quiet,
                    "{agent} {payload}"
                );
            }
        }

        // The check above can fail: the payloads the emitter withholds do read idle.
        // An emitter that passed a cleared bar through would be a false idle.
        assert_eq!(
            classify_with_progress("claude", "", "", "4;0"),
            ("idle".into(), "osc_progress_idle".into())
        );
        assert_eq!(
            classify_with_progress("claude", "", "", "4;0;0"),
            ("idle".into(), "osc_progress_idle".into())
        );
        assert_eq!(
            classify_with_progress("grok", "", "", "4;0;0"),
            ("idle".into(), "osc_progress_idle".into())
        );
    }

    #[test]
    fn a_progress_bar_does_not_hide_a_dialog() {
        // Review of #57, D2. Qwen and Kiro read an indeterminate bar as working; a
        // visible dialog must still read blocked, with any bar and any title.
        let dialogs = [
            ("qwen", "⠏ Waiting for user confirmation..."),
            (
                "qwen",
                "Allow execution of: 'cargo test'?\n❯ 1. Yes, allow once\n  2. No (esc)",
            ),
            (
                "qwen",
                "Which file?\n❯ 1. src/main.rs\n  2. src/lib.rs\n↑/↓: Navigate  Enter: Select",
            ),
            (
                "qwen",
                "Do you trust this folder?\n❯ Trust folder (project)\n  Don't trust (esc)",
            ),
            (
                "kiro",
                "Pick one\n↑↓ to navigate · enter to submit · esc to cancel",
            ),
        ];
        let payloads = emitted_payloads();
        for (agent, screen) in dialogs {
            let alone = classify(agent, screen, "host");
            assert_eq!(alone.0, "blocked", "{agent} {screen:?} {alone:?}");
            // The bar alone, on an empty screen, does read working for this agent.
            assert_eq!(
                classify_with_progress(agent, "", "host", "4;3").0,
                "working"
            );
            for payload in &payloads {
                assert_eq!(
                    classify_with_progress(agent, screen, "host", payload),
                    alone,
                    "{agent} {payload} {screen:?}"
                );
            }
            // A busy title on top of the bar changes nothing either.
            for title in ["◐ qwen", "⠋ working", ""] {
                assert_eq!(
                    classify_with_progress(agent, screen, title, "4;3").0,
                    "blocked",
                    "{agent} {title:?} {screen:?}"
                );
            }
        }
        // Letta's bar is itself a blocker and outranks a working screen and title.
        assert_eq!(
            classify_with_progress("letta", "", "⠋ writing", "4;3"),
            ("blocked".into(), "osc_progress_blocked".into())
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
