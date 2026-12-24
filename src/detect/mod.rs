// SPDX-License-Identifier: Apache-2.0
// Adapted from Herdr v0.9.5 src/detect/mod.rs (herdrdev/herdr).
// Kovan changes: normalize names without inspecting processes, omit agents
// without bundled screen rules, classify only the supplied tmux snapshot.

mod claude_capture;
pub mod launcher;
mod manifest;
pub mod question;
mod startup;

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

/// Whether a pane's foreground command is a recognised terminal program: an interactive shell or a
/// common terminal tool or dashboard (#69). The list is closed on purpose. Interpreters and wrappers
/// (`node`, `python`, `ssh`, `docker`, …) are left out because an agent may run behind them, so a
/// command that is neither an agent nor listed here stays unclassified.
pub fn terminal_command(command: &str) -> bool {
    let name = command.trim().to_lowercase();
    // A login shell reports itself as `-bash`.
    let name = path_basename(name.strip_prefix('-').unwrap_or(&name));
    matches!(
        name,
        // Shells.
        "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "mksh" | "tcsh" | "csh" | "ash"
            | "nu" | "pwsh" | "elvish" | "xonsh"
            // Monitors and dashboards.
            | "top" | "htop" | "btop" | "btm" | "atop" | "glances" | "nvtop" | "nvitop"
            | "iotop" | "iftop" | "bmon" | "watch" | "k9s" | "lazydocker" | "lazygit" | "tig"
            | "gitui" | "ncdu"
            // Pagers, viewers, editors and file managers.
            | "cat" | "less" | "more" | "most" | "tail" | "man" | "journalctl" | "vi" | "vim"
            | "nvim" | "nano" | "emacs" | "hx" | "micro" | "ranger" | "nnn" | "lf" | "yazi"
            | "mc"
    )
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
fn amp_option_text(line: &str) -> &str {
    line.trim_start_matches(|c: char| matches!(c, '>' | '❯' | '›' | '•' | '*') || c.is_whitespace())
}

fn amp_option_row(line: &str) -> bool {
    let row = amp_option_text(line);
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
                ) || amp_option_text(&s).starts_with("approve")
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

// What the last row under an empty prompt says. In a narrow pane Codex leaves "? for shortcuts" out first. "← for agents" it draws
// for an empty prompt alone, and what follows is another hint behind " · ", or a notice at the right end with one space or more.
fn resting_hint(row: &str) -> bool {
    row.contains("? for shortcuts")
        || row
            .strip_prefix("← for agents")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' ') && !rest.starts_with(" ·"))
}

// One word of the hidden-shortcuts footer: a model name, a project or a path, never prose.
fn footer_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '/' | '~'))
}

// With the shortcuts row hidden the model row is the only footer row, so the whole row
// must parse as `GPT-<version>[ <variant>] · <project> · <effort>`. A sentence that only
// mentions a model does not.
fn hidden_shortcuts_model_row(row: &str) -> bool {
    let mut fields = row.split(" · ");
    let (Some(model), Some(project), Some(effort), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return false;
    };
    let mut names = model.split(' ');
    let version = names.next().and_then(|name| name.strip_prefix("GPT-"));
    version.is_some_and(|v| {
        v.starts_with(|c: char| c.is_ascii_digit()) && v.is_ascii() && footer_word(v)
    }) && names
        .next()
        .is_none_or(|name| name.is_ascii() && footer_word(name))
        && names.next().is_none()
        && footer_word(project)
        && matches!(effort, "minimal" | "low" | "medium" | "high" | "xhigh")
}

// A narrow terminal can wrap the default branch badge onto its own
// line. Without a shortcuts hint, require a complete model/status row.
fn wrapped_default_model(row: &str) -> bool {
    let Some(model_row) = row.strip_suffix(" · Main") else {
        return false;
    };
    let Some((prefix, effort)) = model_row.rsplit_once(" · ") else {
        return false;
    };
    let Some((model, context)) = prefix.split_once(" · ") else {
        return false;
    };
    let mut fields = context.split(" · ");
    let Some(project) = fields.next() else {
        return false;
    };
    hidden_shortcuts_model_row(&format!("{model} · {project} · {effort}"))
        && !matches!(project, "queued" | "interrupt")
        && fields.all(|field| footer_word(field) && !matches!(field, "queued" | "interrupt"))
}

// Codex uses the same arrow for a recap and a queued message. Read
// bottom-up so a queue edit hint survives wrapped text, and check the
// preceding nonempty row for the queue heading before dropping the arrow.
fn codex_status_rows(screen: &str) -> impl Iterator<Item = &str> {
    let mut rows = screen
        .lines()
        .rev()
        .filter(|s| !s.trim().is_empty())
        .peekable();
    let mut edit_hint = false;
    std::iter::from_fn(move || {
        let row = rows.next()?;
        let text = row.trim();
        edit_hint |= text.ends_with("edit last queued message");
        if !edit_hint
            && row.starts_with("  ↳ Recap: ")
            && !rows.peek().is_some_and(|above| {
                let above = above.trim().trim_start_matches("• ");
                above.starts_with("Queued follow-up inputs")
                    || above.starts_with("Messages to be submitted")
                    || above.ends_with("send immediately)")
            })
        {
            return Some(text.trim_start_matches("↳ "));
        }
        Some(text)
    })
}

// A row Codex draws while a turn is pending: a queued follow-up (`↳ …`) or a row with the
// `esc to interrupt` hint, the markers `codex_active_footer` reads. The bare words "queued"
// or "interrupt" in an answer are not such a row.
fn codex_turn_row(row: &str) -> bool {
    // The hint counts only in the timer that ends the row, as in `refine` (#48): a finished
    // summary that quotes the hint earlier on its line is not a turn in progress.
    row.starts_with('↳')
        || match manifest::final_timer_is_live(row) {
            Some(live) => live || manifest::hintless_working_timer(row),
            None => row.contains("esc to interrupt"),
        }
}

// A pending turn in the eight non-empty rows above the composer. `below` counts the composer
// row and the footer rows under it; rows are trimmed and counted exactly as `tail` is.
fn codex_turn_above(screen: &str, below: usize) -> bool {
    codex_status_rows(screen)
        .skip(below)
        .take(8)
        .any(codex_turn_row)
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
/// Like a busy title, a busy bar does not hide a dialog: a `working` reading that only the
/// bar produced gives way to a blocking dialog or transcript viewer read without it.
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
    let capture = (id == "claude").then(|| claude_capture::screen(screen));
    let screen = capture.as_ref().map_or(screen, |c| c.text.as_str());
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
    if let Some(reason) = startup::blocked(id, screen) {
        return ("blocked".into(), reason.into());
    }
    let (state, rule) = manifest::evaluate(
        id,
        manifest::DetectionInput {
            screen,
            osc_title: title,
            osc_progress: progress,
        },
    );
    // A live turn, approval or transcript still wins over the retry hint.
    if rule == "live_prompt_box" && capture.as_ref().is_some_and(|c| c.retry) {
        return ("unknown".into(), "last_turn_failed".into());
    }
    let read = refine(id, screen, title, progress, state, rule);
    // The agent writes a part of its dialog, and a row of that can look like a turn that runs.
    if id == "claude" && read.0 != "blocked" && question::claude_waits(screen) {
        return ("blocked".into(), "known_dialog".into());
    }
    read
}

// Everything `classify` decides after the bundled rules have read the screen.
// Split out so a test can supply a reading the bundled rules do not produce.
fn refine(
    id: &str,
    screen: &str,
    title: &str,
    progress: &str,
    state: &str,
    rule: &str,
) -> (String, String) {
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
    // A progress bar can lag a dialog just as a title can, and a progress rule may outrank
    // the dialog's screen rule. If the reading is working only because of the bar, the
    // dialog or transcript viewer read without it stands.
    if state == "working" && !progress.is_empty() {
        let plain = classify_with_progress(id, screen, title, "");
        if plain.0 == "blocked" || plain.1 == "transcript_viewer" {
            return plain;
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
    if id == "claude" && state == "idle" && manifest::running_shells(screen) {
        return ("working".into(), "background_footer_working".into());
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
        let recent: Vec<_> = codex_status_rows(screen).take(9).collect();
        // Inspect the live footer and at most its adjacent status above the composer.
        let prompt_pos = recent.iter().position(|line| line.starts_with('›'));
        let limit = prompt_pos
            .map_or(3, |pos| {
                let ruled = recent
                    .get(pos + 1)
                    .is_some_and(|s| s.starts_with("────") && s.chars().all(|c| c == '─'));
                pos + 2 + usize::from(ruled)
            })
            .min(recent.len());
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
            let mut above = recent[prompt + 1..]
                .iter()
                .copied()
                .filter(|s| !(s.starts_with("────") && s.chars().all(|c| c == '─')))
                .peekable();
            let queued = above.peek().is_some_and(|s| s.starts_with('↳'));
            let status = above.find(|s| !s.starts_with('↳'));
            // A single Codex detail row can sit between the live timer and the input box.
            if status.is_some_and(|s| s.starts_with("└ "))
                && above.next().is_some_and(|s| {
                    s.starts_with("• ") && manifest::final_timer_is_live(s) == Some(true)
                })
            {
                return ("working".into(), "codex_active_footer".into());
            }
            // Ignore the right border only on a confirmed side-panel frame.
            let status = status.map(|line| {
                if side_placeholder(recent[prompt]) {
                    line.trim_end_matches('│').trim_end()
                } else {
                    line
                }
            });
            let reading = status.and_then(manifest::final_timer_is_live);
            // A finished summary may quote the hint before its own duration (#48).
            let timer = reading != Some(false)
                && status.is_some_and(|s| {
                    s.starts_with("• ") && s.contains(" (") && s.contains("esc to interrupt)")
                });
            if active_hint
                || timer
                || (reading == Some(true) && status.is_some_and(|s| s.starts_with("• ")))
            {
                return ("working".into(), "codex_active_footer".into());
            }
            // A queued message directly above the composer is never refined to
            // idle by the empty composer below. It does not prove on its own
            // that a turn runs: working only under a live timer or Codex's own
            // "Working (12s)" status, never under a bare duration, which also
            // ends finished summaries.
            if queued {
                if status.is_some_and(|s| {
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
                .take(9)
                .collect();
            if let Some(pos) = tail.iter().position(|l| l.starts_with('›')) {
                let side = side_placeholder(tail[pos]);
                let footer = tail[0].trim_end_matches('│').trim_end();
                if !side && !matches!(tail[pos], "›" | "› Ask Codex to do anything") {
                    // #44: a draft is never ready; name it so attention reports can list it.
                    return (state.into(), "composer_has_text".into());
                }
                // Preserve the existing single-row footer rules and their identifiers.
                if pos == 1 && !side {
                    let footer = tail[0];
                    let percent_left = footer.split_once(" · ").is_some_and(|(name, progress)| {
                        !name.trim().is_empty()
                            && progress.split_whitespace().any(|part| {
                                part.strip_suffix('%')
                                    .and_then(|v| v.parse::<u8>().ok())
                                    .is_some_and(|n| n <= 100)
                            })
                            && progress.contains(" left")
                    });
                    // A percent-left footer says nothing about a turn queued or running above.
                    if percent_left && !codex_turn_above(screen, pos + 1) {
                        return ("idle".into(), "codex_empty_composer".into());
                    }
                    if footer == "Goal achieved"
                        || (footer.starts_with("Goal achieved (") && footer.ends_with(')'))
                    {
                        return ("done".into(), "codex_goal_achieved".into());
                    }
                }

                if pos == 3
                    && tail[pos] == "› Ask Codex to do anything"
                    && tail
                        .get(4)
                        .is_some_and(|s| s.starts_with("────") && s.chars().all(|c| c == '─'))
                    && tail[2].starts_with("────")
                    && tail[2].chars().all(|c| c == '─')
                    && tail[0] == "[default]"
                    && wrapped_default_model(tail[1])
                    && !codex_turn_above(screen, pos + 1)
                {
                    return ("idle".into(), "codex_footer_ready".into());
                }
                // With shortcuts hidden the model row is the only footer row. Parse the whole
                // row and refuse a queued or active turn above the composer.
                if pos == 1
                    && tail[pos] == "› Ask Codex to do anything"
                    && hidden_shortcuts_model_row(tail[0])
                    && !codex_turn_above(screen, pos + 1)
                {
                    return ("idle".into(), "codex_compact_ready".into());
                }
                // The compact UI omits the separator rule. Require the exact
                // untouched placeholder, a model marker and the shortcuts line.
                if (2..=5).contains(&pos)
                    && (tail[pos] == "› Ask Codex to do anything" || side)
                    && (resting_hint(footer) || (side && footer == "← for agents · ^/ for side"))
                    && tail[1..pos].iter().any(|line| {
                        line.contains('·')
                            && line.split_whitespace().any(|word| {
                                word.strip_prefix("GPT-").is_some_and(|rest| {
                                    rest.starts_with(|c: char| c.is_ascii_digit())
                                })
                            })
                    })
                    && !codex_turn_above(screen, pos + 1)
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
                    && resting_hint(footer)
                    && !codex_turn_above(screen, pos + 1)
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
    fn a_question_that_esc_declines_waits_for_somebody() {
        // The screen of Claude Code 2.1.356 at its first start.
        let rule = "─".repeat(40);
        let asks = "  Make auto mode your default permission mode?\n\n  Auto mode lets Claude handle permission prompts\n  \
                    automatically.\n\n  ❯ Yes, set auto mode as my default permission mode\n    No, keep manual mode\n";
        let footer = "\n  enter to confirm · esc to decline\n";
        assert_eq!(
            classify("claude", &format!("{rule}\n{asks}{footer}"), ""),
            ("blocked".into(), "live_question_to_decline".into())
        );
        // The same words in an answer above the field, in a sentence, or without a marked answer.
        for quiet in [
            format!("⏺ It said:\n{asks}{footer}\n{rule}\n❯ \n{rule}\n  ? for shortcuts"),
            format!("{rule}\n{asks}\n  Press enter to confirm · esc to decline it."),
            format!("{rule}\n  Make it the default?{footer}"),
        ] {
            assert_ne!(classify("claude", &quiet, "").0, "blocked", "{quiet}");
        }
    }

    #[test]
    fn a_dialog_that_no_rule_knows_is_never_idle() {
        // Claude Code 2.1.356 asks this by itself after a turn, below its title of rest. The words above the frame are those
        // of the turn, and an answer can hold a line of its own there.
        let rule = "─".repeat(60);
        let turn = "❯ please ring\n\n⏺ Three tests pass.\n\n✻ Crunched for 0s · done 4:34 AM\n\n";
        let marked = "  Autocompact now defaults to 400k tokens\n\n  Quality should stay the same for most tasks.\n\n  \
                      ❯ Apply (all models)\n    Apply (Opus 5.6 only)\n    Keep 1M\n";
        let numbers = "  A question of tomorrow\n\n  ❯ 1. This\n    2. That\n";
        // `/autocompact` has no mark.
        let slider = "  Auto-compact window\n\n  Window: auto (400k tokens)\n  ─▲────────────\n  auto  100k  200k   1m\n";
        let is = |state: &str, rule: &str| (state.to_owned(), rule.to_owned());
        for title in ["", "✳ Claude Code"] {
            for turn in [turn.to_owned(), format!("{rule}\n{turn}")] {
                let said = |frame: char, body: &str, footer: &str| {
                    let frame = frame.to_string().repeat(60);
                    let screen = format!("{turn}{frame}\n{body}\n  {footer}\n");
                    classify("claude", &screen, title)
                };
                for body in [marked, numbers] {
                    // Enter takes the marked answer: somebody is asked, whatever Esc is called.
                    for esc in ["close", "skip", "go back to the list", "keep 1M"] {
                        let footer = format!("enter to confirm · esc to {esc}");
                        assert_eq!(
                            said('─', body, &footer),
                            is("blocked", "live_question_to_decline"),
                            "{esc} {title}"
                        );
                    }
                }
                // Any other last row: nobody can say what it is, but the agent does not stand at an empty prompt.
                for (body, footer) in [marked, numbers, slider].into_iter().flat_map(|body| {
                    [
                        "esc to close",
                        "↑/↓ to choose · enter to apply · esc to close",
                        "↵ to go on, ctrl+c to\n  close",
                        "1-2 to choose",
                    ]
                    .map(|footer| (body, footer))
                }) {
                    for frame in ['─', '▔'] {
                        let (state, detail) = said(frame, body, footer);
                        assert_eq!(state, "unknown", "{detail}: {frame} {footer} {title}");
                    }
                }
            }
            let field = |draft: &str, below: &str| {
                let screen = format!("{turn}{rule}\n❯ {draft}\n{rule}\n{below}\n");
                classify("claude", &screen, title)
            };
            // An empty prompt stays one, also above a status line that somebody has made with such a mark.
            for below in ["  ? for shortcuts", "  ❯ main · 3 files"] {
                assert_eq!(
                    field("", below),
                    is("idle", "live_prompt_box"),
                    "{below} {title}"
                );
            }
            // A draft stays a draft: a menu below it, and words like those of a dialog in it.
            for (draft, below) in [
                (
                    "/re",
                    "  ❯ /review   Review a pull request\n    /resume   Go on with a talk",
                ),
                ("enter to confirm · esc to close", "  ? for shortcuts"),
                ("say\n\n  esc to close", "  ? for shortcuts"),
                (
                    "keys:\n\n  enter to send · esc to stop",
                    "  ? for shortcuts",
                ),
            ] {
                assert_eq!(
                    field(draft, below),
                    is("unknown", "composer_has_text"),
                    "{draft} {title}"
                );
            }
            // The same words in an answer above the field.
            let told = format!("⏺ It said:\n{marked}\n  enter to confirm · esc to close\n{rule}\n❯ \n{rule}\n  ? for shortcuts");
            assert_eq!(
                classify("claude", &told, title),
                is("idle", "live_prompt_box")
            );
        }
    }

    #[test]
    fn the_menu_of_models_changes_no_state() {
        // Somebody has opened it by hand, also while a turn runs. The state of before stays.
        let menu = format!(
            "{}\n  Select model\n\n  ❯ 1. Default\n    2. Another\n\n  Enter to set as default · Esc to cancel\n",
            "─".repeat(60)
        );
        for title in ["", "✳ Claude Code"] {
            assert_eq!(classify("claude", &menu, title).1, "model_picker_menu");
        }
    }

    #[test]
    fn questions_without_the_usual_last_row_wait_for_somebody() {
        // Claude Code 2.1.354: several answers at once, a new server of the project, a pane of 40 columns.
        let rule = "─".repeat(40);
        let boxes = "  Ask · Checks\n\n  Which checks should run?\n  ❯ 1. [ ] Format\n           Fast\n    2. [✔] Tests\n       Submit\n";
        let server = "  New MCP server found in this project: lab\n\n    Use this MCP server\n  ❯ Continue without using this MCP server\n";
        let one = "  Ask · Store\n\n  Which store?\n  ❯ 1. SQLite\n    2. Redis\n";
        for (asks, footer, detail) in [
            (
                boxes,
                "↑/↓ to navigate · space to toggle · esc to cancel",
                "live_question_with_boxes",
            ),
            (
                boxes,
                "↑/↓ to navigate · ←/→ to switch · space to toggle · esc to cancel",
                "live_question_with_boxes",
            ),
            (
                boxes,
                "space to toggle · esc to cancel",
                "live_question_with_boxes",
            ),
            (
                server,
                "enter to confirm · esc to reject",
                "live_question_to_decline",
            ),
            (one, "enter to select · esc to cancel", "live_blocked_form"),
        ] {
            for title in ["", "✳ Claude Code", "⠂ Tidy the parser"] {
                assert_eq!(
                    classify("claude", &format!("{rule}\n{asks}\n  {footer}\n"), title),
                    ("blocked".into(), detail.into()),
                    "{footer} {title}"
                );
            }
            // In an answer above the field, and as a part of a sentence.
            for quiet in [
                format!("⏺ It said:\n{asks}\n  {footer}\n{rule}\n❯ \n{rule}\n  ? for shortcuts"),
                format!("{rule}\n{asks}\n  Press {footer} it."),
            ] {
                assert_ne!(classify("claude", &quiet, "").0, "blocked", "{quiet}");
            }
        }
        // The words of the last row without a list of boxes.
        let list = format!("{rule}\n  Plugins\n  ❯ garden\n\n  space to toggle · esc to cancel\n");
        assert_ne!(classify("claude", &list, "").0, "blocked");
    }

    #[test]
    fn a_row_like_a_turn_inside_a_dialog_hides_no_question() {
        // A dialog that is known already keeps its name, also below a busy title.
        let known = format!("{0}\n Bash command\n Install\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n tab to amend · esc to cancel", "─".repeat(80));
        for title in ["", "⠂ Tidy the parser"] {
            assert_eq!(
                classify("claude", &known, title).1,
                "bash_permission_prompt"
            );
        }
        let (line, cut) = ("─".repeat(80), "╌".repeat(80));
        let turn = "* Searching the tree…";
        let command = format!(" Bash command\n {turn}\n{cut}\n make install\n{cut}\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n tab to amend · esc to cancel");
        let plan = format!(" Ready to code?\n{cut}\n {turn}\n{cut}\n{line}\n Would you like to proceed?\n ❯ 1. Yes\n   2. No\n\n ctrl+g to edit in VS Code · esc to cancel");
        let ask = format!("  Ask · Store\n\n  Which one?\n  ❯ 1. SQLite\n       {turn}\n    2. Redis\n\n  space to toggle · esc to cancel");
        for dialog in [command, plan, ask] {
            for title in ["", "✳ Claude Code", "⠂ Tidy the parser"] {
                let screen = format!("● Look:\n{line}\n{dialog}\n");
                assert_eq!(
                    classify("claude", &screen, title).0,
                    "blocked",
                    "{title}\n{screen}"
                );
            }
            // The agent only prints it, and its own box or a turn that runs stands below.
            for below in [
                format!("{line}\n❯ \n{line}\n  ? for shortcuts"),
                format!("✻ Cooking… (3s · esc to interrupt)\n\n{line}\n❯ \n{line}\n  ⏵⏵ accept edits on · esc to interrupt"),
            ] {
                let screen = format!("● It looks like this:\n{line}\n{dialog}\n\n{below}");
                assert_ne!(classify("claude", &screen, "").0, "blocked", "{screen}");
            }
        }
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
                matches!(
                    rule.as_str(),
                    "screen_working_fallback" | "codex_active_footer"
                ),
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
            super::refine(
                "codex",
                &format!("{status}\n{boxed}"),
                "",
                "",
                "unknown",
                rule,
            )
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
            super::refine("codex", &screen, "host", "", "unknown", rule)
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
            read(
                "• Read docs (5s • esc to interrupt) passed (12s)",
                "no_match"
            ),
            is("idle", "codex_empty_composer")
        );
        assert_eq!(
            read(
                "• Read docs (5s • esc to interrupt) works (12s)",
                "no_match"
            ),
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
            (
                "• Ran cargo test (12s)",
                is("unknown", "codex_queued_input"),
            ),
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
                    super::refine("codex", &screen, "host", "", "unknown", rule),
                    is("unknown", rule),
                    "{screen}"
                );
            }
            assert_eq!(
                super::refine(
                    "codex",
                    &screen,
                    "host",
                    "",
                    "unknown",
                    "ambiguous_elapsed_summary"
                ),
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
    fn codex_draft_is_named_without_becoming_ready() {
        // #44: a draft stays unknown but carries a rule the inbox can surface.
        for screen in [
            "› draft\nsample · 72% left",
            "› unfinished text\n──────────────\nGPT-6 · project\n· medium\n? for shortcuts",
        ] {
            assert_eq!(
                classify("codex", screen, "host"),
                ("unknown".into(), "composer_has_text".into()),
                "{screen}"
            );
        }
        // An empty composer and a busy screen keep their own rules.
        for screen in [
            "›\nsample · 72% left",
            "› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts",
            "• Working (9s • esc to interrupt)\n› draft\nsample · 72% left",
        ] {
            assert_ne!(
                classify("codex", screen, "host").1,
                "composer_has_text",
                "{screen}"
            );
        }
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
    fn codex_compact_model_footer_without_shortcuts() {
        let frame = "› Ask Codex to do anything\nGPT-6.x Astra · demo · medium";
        assert_eq!(
            classify("codex", frame, "host"),
            ("idle".into(), "codex_compact_ready".into())
        );
        assert_eq!(
            classify("codex", "› Ask Codex to do anything\nGPT-6 · 75% left", "").1,
            "codex_empty_composer"
        );
        let busy = format!("• Working (4s • esc to interrupt)\n{frame}");
        assert_eq!(classify("codex", &busy, "").0, "working");
        let blocked = format!("{frame}\nAllow command?");
        assert_eq!(classify("codex", &blocked, "").0, "blocked");
        for invalid in [
            frame.replace("Ask Codex to do anything", "draft"),
            frame.replace("GPT-6.x", "example"),
            frame.replace("medium", "queued"),
            format!("{frame}\nunknown"),
        ] {
            assert_ne!(classify("codex", &invalid, "").0, "idle", "{invalid}");
        }
    }

    /// Frames of a resting Codex 0.179 with five warnings of its own, in panes of 53 and 30 columns: a window of 80 with the sidebar
    /// is the first of them.
    #[test]
    fn a_resting_codex_in_a_narrow_pane_without_the_shortcuts_hint() {
        let title = "garden | codex | /home/ada/projects/garden | Ready | 0.179.0 | Standard";
        let wide = "• Done\n\n  Worked for 4s • 6:53 AM\n\n─────────────────────────────────────────────────────\n› Ask Codex to do anything\n─────────────────────────────────────────────────────\n  GPT-6.3-Astra high · /home/ada/projects/garden/beds/\n  north-side-of-the-house · Water the beds ·\n  GPT-6.3-Astra · high\n  ← for agents              ⚠ 5 warnings · f2 to view";
        let small = "• Done\n\n  Worked for 4s • 6:53 AM\n\n──────────────────────────────\n› Ask Codex to do anything\n──────────────────────────────\n  GPT-6.3-Astra high · /home/\n  ada/projects/garden/beds/\n  north-side-of-the-house · GP…\n  ← for agents       ⚠ 5 · f2";
        for frame in [wide, small] {
            let hint = frame.lines().last().unwrap();
            for row in [hint, "  ← for agents", "  ← for agents ⚠ 5 · f2"] {
                let frame = frame.replace(hint, row);
                assert_eq!(classify("codex", &frame, title).0, "idle", "{frame}");
            }
            for changed in [
                frame.replace("• Done", "• Working (1m 4s • esc to interrupt)"),
                frame.replace(hint, "  esc to interrupt · ← for agents   ⚠ 5 · f2"),
                frame.replace(hint, "  ← for agents · esc to interrupt"),
                frame.replace(hint, "  ← for agents · something"),
                frame.replace(hint, "  ⚠ 5 warnings · f2 to view"),
                frame.replace("Ask Codex to do anything", "Water the be"),
            ] {
                assert_ne!(classify("codex", &changed, title).0, "idle", "{changed}");
            }
        }
    }

    #[test]
    fn codex_hidden_shortcuts_needs_a_whole_model_row_and_no_turn_above() {
        let composer = "› Ask Codex to do anything";
        let model = "GPT-6.x Astra · demo · medium";
        for footer in [model, "GPT-6 · demo · high"] {
            for title in ["", "host"] {
                assert_eq!(
                    classify("codex", &format!("{composer}\n{footer}"), title),
                    ("idle".into(), "codex_compact_ready".into()),
                    "{footer} {title:?}"
                );
            }
        }
        // The title can veto: when it says busy or blocked, neither the bare frame nor the
        // same frame under an answer reads idle.
        for screen in [
            format!("{composer}\n{model}"),
            format!("• Earlier answer\n{composer}\n{model}"),
        ] {
            for title in ["Action Required", "⠋ kovan"] {
                assert_ne!(classify("codex", &screen, title).0, "idle", "{screen}");
            }
        }
        // Review of #122: prose that mentions a model, a row that is not the whole footer, and
        // a queued or running turn above the composer. The first three read idle at dfb648fc.
        for screen in [
            format!("• I recommend GPT-6 · here is why\n{composer}\nGPT-6 · because"),
            format!("{composer}\nsee GPT-6 · notes"),
            format!("↳ queued: run the tests\n{composer}\n{model}"),
            format!("{composer}\nGPT-6 is fine · demo · medium"),
            format!("{composer}\nGPT-6.x Astra · two words · medium"),
            format!("{composer}\n{model} · extra"),
            format!("{composer}\n• {model}"),
            format!("↳ run the tests and\nthen report back\n{composer}\n{model}"),
            format!("• Working (9s • esc to interrupt)\n• Ran the tests\n{composer}\n{model}"),
        ] {
            for title in ["", "host"] {
                assert_ne!(classify("codex", &screen, title).0, "idle", "{screen}");
            }
        }
    }

    #[test]
    fn codex_percent_left_footer_refuses_a_pending_turn_above() {
        // The single-row rule, with the bare prompt and with the placeholder.
        for prompt in ["›", "› Ask Codex to do anything"] {
            let ready = format!("{prompt}\nGPT-6 · 75% left");
            assert_eq!(classify("codex", &ready, "host").0, "idle", "{prompt}");
            // The same composer and footer under a queued follow-up read idle before.
            for above in [
                "↳ queued: run the tests",
                "↳ run the tests and\nthen report back",
            ] {
                for title in ["", "host"] {
                    let screen = format!("{above}\n{ready}");
                    assert_ne!(classify("codex", &screen, title).0, "idle", "{screen}");
                }
            }
        }
    }

    #[test]
    fn codex_turn_above_reads_rows_codex_draws_and_not_words() {
        let live = "› Ask Codex to do anything\nGPT-6 · demo · high";
        let above = |rows: &str| super::codex_turn_above(&format!("{rows}\n{live}"), 2);
        // Each marker alone: neither screen carries the other one.
        assert!(above("↳ run the tests"));
        assert!(above("• Working (9s • esc to interrupt)\n• Ran the tests"));
        // The words in an answer are not a pending turn.
        for prose in [
            "• I queued the job and did not interrupt it",
            "The run was interrupted and queued again.",
        ] {
            assert!(!above(prose), "{prose}");
        }
        // The composer row and the footer rows under it are skipped: here that is every row.
        let under = "↳ run the tests\n• Working (1s • esc to interrupt)";
        assert!(!super::codex_turn_above(under, 2));
        // The eighth row above the composer is still read.
        let far = format!("↳ run the tests\n{}• last step", "• step\n".repeat(6));
        assert!(above(far.as_str()));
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
        // A hidden bar is also what a pane that never set one reports. This only shows that an
        // empty screen is not idle: that no bar can establish idle is pinned in
        // `no_bar_tmux_reports_can_establish_idle` below.
        for agent in ["claude", "grok", "kiro", "qwen", "letta"] {
            assert_ne!(with(agent, "hidden:0").0, "idle", "{agent}");
        }
        // A higher-priority screen rule still wins: Kiro's ready prompt outranks the bar.
        let ready = "> ask a question or describe a task";
        assert_eq!(
            classify_with_progress("kiro", ready, "host", "4;3"),
            ("idle".into(), "live_prompt_idle".into())
        );
    }

    #[test]
    fn no_bar_tmux_reports_can_establish_idle() {
        // tmux's side: every state it can hold, and some it cannot, with every percent.
        let percents: Vec<String> = (0..=101u8)
            .map(|n| n.to_string())
            .chain(["", "-1", "x", "0;0"].map(String::from))
            .collect();
        for state in [
            "hidden",
            "indeterminate",
            "normal",
            "error",
            "paused",
            "",
            "other",
        ] {
            let bars = percents
                .iter()
                .map(|percent| format!("{state}:{percent}"))
                .chain([state.to_owned()]);
            for bar in bars {
                let payload = osc_progress(&bar);
                // `4;0` is the cleared bar that the Claude and Grok idle rules match.
                assert!(!payload.starts_with("4;0"), "{bar}");
                if !matches!(state, "indeterminate" | "normal" | "error" | "paused") {
                    assert_eq!(payload, "", "{bar}");
                }
            }
        }
        // The classifier's side: whatever the bar says, the state stays as it was without
        // the bar or becomes working or blocked. One name per bundled manifest.
        let agents = [
            "pi", "claude", "codex", "gemini", "cursor", "devin", "agy", "cline", "opencode",
            "copilot", "kimi", "kiro", "droid", "amp", "grok", "hermes", "kilo", "qodercli",
            "qwen", "letta", "maki", "muse",
        ];
        let mut payloads = vec![osc_progress("indeterminate:0")];
        for state in ["normal", "error", "paused"] {
            for percent in [0, 1, 50, 99, 100] {
                payloads.push(osc_progress(&format!("{state}:{percent}")));
            }
        }
        for agent in agents {
            assert_eq!(super::canonical_agent(agent), Some(agent));
            for (screen, title) in [("", ""), ("", "host"), ("arbitrary output", "host")] {
                let plain = classify(agent, screen, title);
                for payload in &payloads {
                    assert!(!payload.is_empty());
                    let with = classify_with_progress(agent, screen, title, payload);
                    assert!(
                        with.0 == plain.0 || matches!(with.0.as_str(), "working" | "blocked"),
                        "{agent} {title:?} {payload}: {plain:?} became {with:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_cleared_bar_payload_would_be_an_implicit_idle() {
        // Why `osc_progress` must never emit `4;0`: handed that payload directly, Claude's
        // idle-progress rule calls a pane with nothing readable on it idle, and tmux
        // reports the same `hidden` for a pane that never set a bar.
        assert_ne!(classify("claude", "", "host").0, "idle");
        assert_eq!(
            classify_with_progress("claude", "", "host", "4;0;0").0,
            "idle",
            "claude's manifest no longer reads a cleared bar as idle"
        );
    }

    #[test]
    fn a_busy_progress_bar_does_not_hide_a_dialog() {
        let approval = "> Allow\n  Deny\nesc to close · ↑↓ to navigate";
        let waiting = "⠏ Waiting for user confirmation...";
        for (agent, screen, title) in [
            ("kiro", approval, ""),
            ("qwen", waiting, ""),
            ("qwen", waiting, "◐ qwen"),
        ] {
            // The bar alone reads working for this agent, so a blocked result below is
            // the dialog winning and not a missing progress rule.
            assert_eq!(
                classify_with_progress(agent, "", "host", "4;3").0,
                "working",
                "{agent}"
            );
            let plain = classify(agent, screen, title);
            assert_eq!(plain.0, "blocked", "{agent} {title:?}");
            for progress in ["4;3", "4;1;40"] {
                assert_eq!(
                    classify_with_progress(agent, screen, title, progress),
                    plain,
                    "{agent} {title:?} {progress}"
                );
            }
        }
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
            // Footers captured from live Claude Code panes on Linux (2026-12-18).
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

#[test]
fn hunt_codex_queue_above_box_stays_pending() {
    let frame =
        "──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · project\n? for shortcuts";
    assert_eq!(classify("codex", frame, "").0, "idle");
    let queued = format!("↳ next task\n{frame}");
    assert_eq!(
        classify("codex", &queued, ""),
        ("unknown".into(), "codex_queued_input".into())
    );
    assert_eq!(
        classify("codex", &format!("• Working (12s)\n{queued}"), "").0,
        "working"
    );
}

#[test]
fn hunt_side_panel_border_does_not_hide_a_turn_timer() {
    let footer = "› Ask Codex to do anything   │\nGPT-6.3-Astra medium · 36% left   │\n← for agents · ^/ for side   │";
    let read = |status| classify("codex", &format!("{status}   │\n{footer}"), "").0;
    assert_eq!(read("• Build finished (12s)"), "idle");
    assert_eq!(read("• Working (12s)"), "unknown");
    assert_eq!(
        read("• Running tests (12s • ctrl+x to interrupt)"),
        "working"
    );
}

#[test]
fn live_codex_tip_below_current_turn() {
    let frame = "• Working (52s • esc to interrupt) · 1 background terminal running · ↓ to view\n  └ Tip: Use the menu\n──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · project\n← for agents · ? for shortcuts";
    for title in ["⠋ project", ""] {
        assert_eq!(classify("codex", frame, title).0, "working");
    }
    // A later answer is not a live detail row. The earlier timer still
    // prevents readiness until it leaves the recent window.
    let answer = frame.replace("  └ Tip: Use the menu", "• Finished.");
    assert_eq!(classify("codex", &answer, "").0, "unknown");
    let (_, clear) = answer.split_once('\n').unwrap();
    assert_eq!(classify("codex", clear, "").0, "idle");
}

#[cfg(test)]
mod shell_summary_cases {
    use super::classify;

    const SUMMARY: &str = "✻ Brewed for 32s · done 7:05 am · 2 shells still running";
    const GOAL: &str = "                         ◎ /goal active (2h)";
    const CLEAR_HINT: &str =
        "                                        new task? /clear to save 648.9k tokens";
    const RECAP: &str =
        "※ Recap: the sample build finished. The next step is\n  to review the generated report.";
    const QUESTION: &str =
        "● How is Claude doing this session? (optional)\n  1: Bad   2: Fine   3: Good   0: Dismiss";
    const BOX: &str = "────────────────────────────\n❯ \n────────────────────────────\n  project\n  ⏵⏵ accept edits on · 2 shells · ← 5 agents · ↓ to manage";

    fn screen(rows: &str) -> String {
        format!("● Prepared the sample.\n{SUMMARY}\n{rows}\n{BOX}")
    }

    fn assert_background(rows: &str) {
        assert_eq!(
            classify("claude", &screen(rows), "✳ project"),
            ("working".into(), "background_footer_working".into())
        );
    }

    #[test]
    fn goal() {
        assert_background(GOAL);
    }

    #[test]
    fn clear_hint() {
        assert_background(CLEAR_HINT);
        assert_background(&CLEAR_HINT.replace("648.9k", "12k"));
        assert_background("");
    }

    #[test]
    fn clear_hint_token_units() {
        for amount in ["1.2m", "1M", "12K", "648.9k"] {
            assert_background(&CLEAR_HINT.replace("648.9k", amount));
        }
        for amount in ["1G", "12", "3.5mm"] {
            let frame = screen(&CLEAR_HINT.replace("648.9k", amount));
            assert_eq!(
                classify("claude", &frame, "✳ project").0,
                "idle",
                "{amount}"
            );
        }
    }

    #[test]
    fn clear_hint_does_not_cross_a_bulleted_question_without_choices() {
        let frame = concat!(
            "● Earlier answer.\n",
            "✻ Brewed for 3s · done 6:37 am · 2 shells still running\n",
            "● How is Claude doing this session?\n",
            "    new task? /clear to save 648.9k tokens\n",
            "────────────────────────────\n❯ \n────────────────────────────\n",
            "  user@host:/dir\n",
            "  ⏵⏵ bypass permissions on · 2 shells · ← 5 agents · ↓ to manage"
        );
        let question = QUESTION.lines().next().unwrap();
        for text in [
            frame.to_owned(),
            screen(&format!("{question}\n{GOAL}\n{CLEAR_HINT}")),
            screen(&format!("{CLEAR_HINT}\n{question}")),
        ] {
            assert_eq!(
                classify("claude", &text, "✳ w"),
                ("idle".into(), "live_prompt_box".into()),
                "{text}"
            );
        }
        assert_background(&format!("{QUESTION}\n{CLEAR_HINT}"));
        assert_background(&format!("{CLEAR_HINT}\n{QUESTION}"));
        assert_background(question); // unchanged without a clear hint
    }

    #[test]
    fn clear_hint_with_goal() {
        assert_background(&format!("{GOAL}\n{CLEAR_HINT}"));
        assert_background(&format!("{CLEAR_HINT}\n{GOAL}"));
    }

    #[test]
    fn clear_hint_with_recap() {
        assert_background(&format!("{CLEAR_HINT}\n{RECAP}"));
        assert_background(&format!("{RECAP}\n{CLEAR_HINT}"));
    }

    #[test]
    fn clear_hint_cannot_bridge_an_answer_or_replace_shell_evidence() {
        let text = CLEAR_HINT.trim_start();
        for frame in [
            screen(text),
            screen(&format!("  {text}")),
            screen(&format!("{CLEAR_HINT} in this example")),
            screen(&CLEAR_HINT.replace("648.9k", "several")),
            screen(&format!("● The hint says {text} here.")),
            screen(&format!("    The hint says {text} here.")),
            screen(&format!("{:>78}", "A right-aligned line of answer text")),
            screen(&format!("● A newer answer.\n{CLEAR_HINT}")),
            screen(&format!("✻ Finished in 1s\n{CLEAR_HINT}")),
            format!("{CLEAR_HINT}\n{BOX}"),
            screen(CLEAR_HINT).replace("2 shells · ←", "3 shells · ←"),
        ] {
            assert_eq!(
                classify("claude", &frame, "✳ project"),
                ("idle".into(), "live_prompt_box".into()),
                "{frame}"
            );
        }
        let frame = screen(CLEAR_HINT);
        let approval = frame.replace("  project\n", "Enter to confirm · Esc to cancel\n");
        assert_eq!(classify("claude", &approval, "").0, "blocked");
        let draft = frame.replace("❯ ", "❯ draft");
        assert_eq!(
            classify("claude", &draft, "✳ project").1,
            "composer_has_text"
        );
    }

    #[test]
    fn wrapped_recap() {
        assert_background(RECAP);
        assert_background("※ recap: prepared a sample\n※ recap: checked the result");
    }

    #[test]
    fn feedback_question() {
        assert_background(QUESTION);
        assert_background(QUESTION.strip_prefix("● ").unwrap());
        assert_background("How is Claude doing this session?");
        assert_background(&format!("{QUESTION}\n{GOAL}"));
    }

    #[test]
    fn all_three() {
        assert_background(&format!("{GOAL}\n\n{RECAP}\n{QUESTION}"));
    }

    #[test]
    fn older_turn_and_uncorroborated_footer_keep_the_prompt_decision() {
        for frame in [
            format!("{GOAL}\n{BOX}"),
            screen(&format!("✻ Finished in 1s\n{GOAL}")),
            screen(&format!("✻ Finished · 1 shell still running\n{RECAP}")),
            screen(&format!("❯ next request\n● New response\n{GOAL}")),
            screen(&format!("● New response\n{QUESTION}")),
            screen(&format!(
                "● How is Claude doing this session? is a quote\n{GOAL}"
            )),
            screen(&format!("{RECAP}\n  ✻ Finished in 1s\n{GOAL}")),
            screen(&format!("{RECAP}\n  ● A new response\n{GOAL}")),
            screen(&format!("  orphan continuation\n{GOAL}")),
            screen("1: Bad   2: Fine   3: Good   0: Dismiss"),
            screen("unrelated output"),
            screen(GOAL).replace("2 shells · ←", "12 shells · ←"),
        ] {
            assert_eq!(
                classify("claude", &frame, "✳ project"),
                ("idle".into(), "live_prompt_box".into()),
                "{frame}"
            );
        }
    }

    #[test]
    fn quoted_summary_above_a_goal_is_not_current() {
        let quoted = format!("● Example text\n  {SUMMARY}");
        let classify_box =
            |gap| classify("claude", &format!("{quoted}\n{gap}\n{BOX}"), "✳ project").1;
        assert_eq!(classify_box(GOAL), "live_prompt_box");
        // Preserve the pre-existing decision immediately beside the box.
        assert_eq!(classify_box(""), "background_footer_working");
    }

    #[test]
    fn active_approval_and_draft_still_win() {
        let frame = screen(&format!("{GOAL}\n{RECAP}\n{QUESTION}"));
        let approval = format!(
            "{frame}\nDo you want to proceed?\n❯ 1. Yes\n  2. No\nEnter to confirm · Esc to cancel"
        );
        assert_eq!(classify("claude", &approval, "✳ project").0, "blocked");
        let approval_footer = frame.replace("  project\n", "Enter to confirm · Esc to cancel\n");
        assert_eq!(classify("claude", &approval_footer, "").0, "blocked");
        assert_eq!(
            classify(
                "claude",
                &frame.replace("❯ ", "❯ pending input"),
                "✳ project"
            )
            .1,
            "composer_has_text"
        );
    }
}

#[test]
fn live_claude_running_shell_count() {
    let frame = "✻ Finished · 3 shells still running\n─────────\n❯\n─────────\n  session\n  ⏵⏵ accept edits on · 3 shells · ← 2 agents · ↓ to manage";
    assert_eq!(
        classify("claude", frame, "✳ ready"),
        ("working".into(), "background_footer_working".into())
    );
    assert_eq!(
        classify(
            "claude",
            &frame.replace("3 shells still", "2 shells still"),
            "✳ ready"
        )
        .0,
        "idle"
    );
    assert_eq!(
        classify("claude", &frame.replace("3 shells", "0 shells"), "✳ ready").0,
        "idle"
    );
    assert_eq!(
        classify("claude", &frame.replace("3 shells", "1 shell"), "✳ ready").0,
        "working"
    );
    assert_eq!(
        classify(
            "claude",
            &format!("{frame}\nEnter to confirm · Esc to cancel"),
            ""
        )
        .0,
        "blocked"
    );
}

#[test]
fn live_nested_title_in_claude_prompt_rule() {
    let frame = " Project notes ─\n❯ \n──────────\n? shortcuts";
    assert_eq!(classify("claude", frame, "").0, "idle");
    assert_eq!(
        classify("claude", &frame.replace('❯', "❯ draft"), "").1,
        "composer_has_text"
    );
    assert_ne!(
        classify("claude", &frame.replace(" ─\n", "\n"), "").0,
        "idle"
    );
}

#[test]
fn packet_quoted_timer_is_not_live() {
    for prose in [
        "It showed Working (12s • esc to interrupt)",
        "  Working (12s • esc to interrupt)",
    ] {
        let screen = format!("{prose}\n──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · studio\n? for shortcuts");
        assert_eq!(classify("codex", &screen, "host").0, "unknown");
    }
}

#[test]
fn packet_corner_detail_below_live_status() {
    let box_rows =
        "──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · studio\n? for shortcuts";
    for label in [
        "Working",
        "Running tests",
        "Waiting for background terminal",
    ] {
        for detail in ["cargo test", "Tip: check help"] {
            let screen=format!("• {label} (3m 53s • esc to interrupt) · 2 background terminals running …\n  └ {detail}\n{box_rows}");
            for title in ["", "⠋ project"] {
                assert_eq!(classify("codex", &screen, title).0, "working");
            }
        }
    }
    for summary in [
        "• Build passed (12s)",
        "It showed Working (12s • esc to interrupt)",
    ] {
        assert_ne!(
            classify("codex", &format!("{summary}\n  └ details\n{box_rows}"), "").0,
            "working"
        );
    }
}

#[test]
fn claude_retry_after_provider_errors_in_full_and_spare_rows() {
    let hint = "\x1b[7mS\x1b[0;2mend a message to try again\x1b[0m";
    let focus = "tmux focus-events off · add 'set -g focus-events on' to ~/.tmux.conf and reattach for focus tracking";
    for width in [96, 140, 200] {
        let rule = "─".repeat(width);
        let notice = format!("{focus:>w$}\n", w = width - 2);
        for (error, continuation) in [
            ("500 Temporary failure.", "try again later."),
            (
                "Repeated 529 Overloaded errors. Service busy.",
                "please try later.",
            ),
            ("Request rejected (429) · Request limit reached.", ""),
        ] {
            let mut above =
                format!("❯ Example\n\n\x1b[38;5;211m∷\x1b[39m \x1b[3mAPI Error: {error}\x1b[0m\n");
            if width < 200 && !continuation.is_empty() {
                above.push_str(&format!("  \x1b[3m{continuation}\x1b[0m\n"));
            }
            for gap in [1, 26, 27, 28] {
                let banner = if width == 140 && gap > 1 {
                    &notice[..]
                } else {
                    ""
                };
                let padding = "\n".repeat(gap);
                let misplaced = format!("    {focus}\n");
                for (extra, body, detail) in [
                    ("", hint, "last_turn_failed"),
                    ("", "Send a message to try again", "composer_has_text"),
                    (
                        "",
                        "\x1b[7mS\x1b[0mend a message to try again",
                        "composer_has_text",
                    ),
                    ("● New answer\n\n", hint, "composer_has_text"),
                    ("❯ Another request\n", hint, "composer_has_text"),
                    ("  another line\n", hint, "composer_has_text"),
                    (misplaced.as_str(), hint, "composer_has_text"),
                    (
                        "    tmux focus-events off · other text\n",
                        hint,
                        "composer_has_text",
                    ),
                ] {
                    let frame = format!(
                        "{above}{padding}{extra}{banner}{rule}\n\x1b[39m❯\u{a0}{body}\n{rule}\n  ⏵⏵ auto mode on"
                    );
                    assert_eq!(
                        classify("claude", &frame, ""),
                        ("unknown".into(), detail.into()),
                        "{width} columns, {gap} blank rows, {error} {extra:?} {body:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn claude_retry_with_clipped_notice_or_punctuation_at_96_columns() {
    let rule = "─".repeat(96);
    let clipped = "  Focus tracking is disabled. Enable tracking in the terminal settings then reconnect to this…";
    let paste = format!("{:>94}", "ctrl+y to paste deleted text");
    let overloaded =
        "∷ API Error: Repeated 529 Overloaded errors. Try again later.\n  (service.example).";
    let error = "∷ API Error: 500 Temporary failure.";
    let hint = "\x1b[7mS\x1b[0;2mend a message to try again\x1b[0m";
    let check = |above: &str, body: &str, detail: &str| {
        let screen = format!("{above}\n{rule}\n❯\u{a0}{body}\n{rule}");
        assert_eq!(
            classify("claude", &screen, ""),
            ("unknown".into(), detail.into()),
            "{screen:?}"
        );
    };
    assert_eq!(clipped.chars().count(), 94);
    for above in [
        format!("{error}\n\n{clipped}"),
        format!("{overloaded}\n"),
        format!("{overloaded}\n\n{clipped}"),
        format!("{error}\n\n{paste}"),
        format!("{error}\n  123\n  more text"),
        format!("{error}\n\n{}界", " ".repeat(92)),
    ] {
        check(&above, hint, "last_turn_failed");
        check(&above, "Send a message to try again", "composer_has_text");
        check(
            &above,
            "\x1b[7mS\x1b[0mend a message to try again",
            "composer_has_text",
        );
        check(
            &above,
            "draft\n  Send a message to try again",
            "composer_has_text",
        );
    }
    for boundary in ["● Answer", "❯ Prompt", "────", "✻ Worked for 1s"] {
        check(
            &format!("{error}\n  {boundary}\n  continued"),
            hint,
            "composer_has_text",
        );
        check(
            &format!("{error}\n\n{boundary:>94}"),
            hint,
            "composer_has_text",
        );
    }
    check(
        &format!("{error}\n\n{paste}\n{paste}"),
        hint,
        "composer_has_text",
    );
}

#[test]
fn claude_says_what_has_to_be_fixed_before_a_new_try() {
    // Claude Code 2.1.356 in a pane of 53 columns.
    let hint = "\x1b[39m❯\u{a0}\x1b[7mO\x1b[0;2mnce fixed, send a message\x1b[0m";
    let rule = "\x1b[38;5;244m─────────────────────────────────────────────────────";
    let frame = |error: &str, body: &str| {
        format!("\x1b[38;5;211m∷\x1b[39m \x1b[3m\x1b[38;5;211m{error}\x1b[0m\n\n                                 \x1b[38;5;248m◐ medium · /effort\x1b[39m\n{rule}\n{body}\n{rule}\n\x1b[39m  \x1b[38;5;220m⏵⏵ auto mode on")
    };
    for error in [
        "Please run /login · API Error: 401 made on \x1b[0m\n  \x1b[3m\x1b[38;5;211mpurpose",
        "API Error: 403 made on purpose",
    ] {
        assert_eq!(
            classify("claude", &frame(error, hint), ""),
            ("unknown".into(), "last_turn_failed".into()),
            "{error}"
        );
        // Typed by a person, or with more behind it: a draft, and never a failed turn.
        for typed in [
            "❯ Once fixed, send a message",
            "❯ \x1b[7mO\x1b[0;2mnce fixed, send a message to all\x1b[0m",
        ] {
            assert_ne!(
                classify("claude", &frame(error, typed), "").1,
                "last_turn_failed"
            );
        }
    }
    let answer = frame("API Error: 403 made on purpose", hint).replace('∷', "●");
    assert_ne!(classify("claude", &answer, "").1, "last_turn_failed");
}

#[test]
fn claude_retry_hint_needs_the_error_box_and_style() {
    let hint = "\x1b[2mSend a message to try again\x1b[0m";
    let frame = |above: &str, body: &str| format!("{above}\n──────────\n❯ {body}\n──────────");
    for code in [429, 500, 529] {
        let screen = frame(&format!("∷ API Error: {code} temporary failure"), hint);
        assert_eq!(
            classify("claude", &screen, ""),
            ("unknown".into(), "last_turn_failed".into())
        );
    }
    let error = "∷ API Error: 500";
    let wrapped = format!("{error} temporary\n  issue, try again\n  in a moment.");
    assert_eq!(
        classify("claude", &frame(&wrapped, hint), "").1,
        "last_turn_failed"
    );
    for boundary in [
        "",
        " ● Answer",
        "  ✻ Worked for 1s",
        "  ❯ input",
        "────",
        " next",
        "   next",
    ] {
        let screen = frame(&format!("{wrapped}\n{boundary}\n  more text"), hint);
        assert_eq!(
            classify("claude", &screen, "").1,
            "composer_has_text",
            "{screen:?}"
        );
    }
    for screen in [
        frame(error, "Send a message to try again"),
        frame(error, "Send a message to try again later"),
        frame(error, &format!("Send a message to try again ❯ {hint}")),
        frame(error, &format!("draft\n  {hint}")),
        frame("old answer", hint),
        frame("∷ API Error: 500\nnew answer", hint),
        frame(error, "\x1b[7mS\x1b[0mend a message to try again"),
    ] {
        assert_eq!(
            classify("claude", &screen, ""),
            ("unknown".into(), "composer_has_text".into()),
            "{screen:?}"
        );
    }
    assert_eq!(classify("claude", &frame(error, ""), "").0, "idle");
    assert_eq!(
        classify("claude", &frame(error, "\x1b[2mNext suggestion\x1b[0m"), "").0,
        "idle"
    );
    let approval = format!("{}\nEnter to confirm · Esc to cancel", frame(error, hint));
    assert_eq!(classify("claude", &approval, "").0, "blocked");
    assert_eq!(
        classify("claude", &frame(error, hint), "◐ Retrying").0,
        "working"
    );
}

#[test]
fn packet_claude_capture_keeps_link_labels_only() {
    let plain="✻ Finished · 3 shells still running\n──────────\n❯\n──────────\n⏵⏵ accept edits on · 3 shells · ↓ to manage";
    for end in ["\x1b\\", "\x07"] {
        let linked = plain.replace(
            "3 shells still running",
            &format!("\x1b]8;id=x;https://example.org{end}3 shells still running\x1b]8;;{end}"),
        );
        let clean = claude_capture::screen(&linked).text;
        assert_eq!(clean, plain);
        assert_eq!(
            classify("claude", &clean, "").1,
            "background_footer_working"
        );
    }
}

#[test]
fn packet_shortcuts_never_clear_a_pending_turn() {
    for footer in [
        "› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts",
        "›\n──────────\nlocal · studio\n? for shortcuts",
    ] {
        assert_eq!(classify("codex", footer, "host").0, "idle");
        for status in [
            "↳ run tests and\nthen report back",
            "• Working (9s • esc to interrupt)\n• Ran the tests",
            "• Queued follow-up inputs\n  ↳ next\n    shift+← edit last queued message",
        ] {
            assert_ne!(
                classify("codex", &format!("{status}\n{footer}"), "host").0,
                "idle"
            );
        }
    }
}

#[test]
fn packet_amp_selected_approval_is_blocked() {
    for marker in ["❯", ">", "›", "•", "*"] {
        assert_eq!(
            classify(
                "amp",
                &format!("{marker} Approve\n  Deny with feedback"),
                "project - amp - session"
            )
            .0,
            "blocked"
        );
    }
    assert_ne!(
        classify(
            "amp",
            "Example: Approve\nDeny with feedback",
            "project - amp - session"
        )
        .0,
        "blocked"
    );
}

#[test]
fn packet_goal_immediately_above_box_rule_is_live() {
    let frame="Pursuing goal (2m)\n──────────\n› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts";
    assert_eq!(classify("codex", frame, "host").0, "working");
    assert_eq!(
        classify("codex", &frame.replace("(2m)", "(2m)\n• Completed"), "host").0,
        "idle"
    );
}

#[test]
fn packet_turkish_project_in_compact_footer() {
    let frame = "› Ask Codex to do anything\nGPT-6 · çalışma · medium";
    assert_eq!(classify("codex", frame, "host").0, "idle");
    assert_ne!(
        classify("codex", &frame.replace("çalışma", "iki sözcük"), "host").0,
        "idle"
    );
}

#[test]
fn packet_multiline_draft_is_named() {
    let frame = "› one\n  two\n  three\n──────────────\nGPT-6 · project\n· medium\n? for shortcuts";
    assert_eq!(
        classify("codex", frame, "host"),
        ("unknown".into(), "composer_has_text".into())
    );
    assert_ne!(
        classify(
            "codex",
            &frame.replace("› one", "› Ask Codex to do anything"),
            "host"
        )
        .0,
        "idle"
    );
}

#[test]
fn titled_claude_box_keeps_multiline_drafts_unavailable() {
    for body in [
        "❯ fix the parser\n  and add a test",
        "❯\n  unfinished",
        "❯ one\n  two\n  three",
    ] {
        let frame =
            format!("✻ Finished\n Project summary ─\n{body}\n──────────\n  ? for shortcuts");
        let styled = frame.replace("Project summary", "\x1b[36mProject summary\x1b[0m");
        for screen in [&frame, &claude_capture::screen(&styled).text] {
            assert_eq!(
                classify("claude", screen, "✳ ready"),
                ("unknown".into(), "composer_has_text".into())
            );
        }
    }
    let empty = " Project summary ─\n❯\n──────────\n? for shortcuts";
    assert_eq!(classify("claude", empty, "✳ ready").0, "idle");
    assert_eq!(
        classify(
            "claude",
            &format!("{empty}\nEnter to confirm · Esc to cancel"),
            "✳ ready"
        )
        .0,
        "blocked"
    );
}

#[test]
fn wrapped_default_codex_footer_requires_an_empty_box() {
    let frame = "──────────\n› Ask Codex to do anything\n──────────\n  GPT-6.3-Astra high · ~/project · editor · GPT-6.3-Astra · high · Main\n  [default]";
    for title in ["", "host"] {
        assert_eq!(
            classify("codex", frame, title),
            ("idle".into(), "codex_footer_ready".into())
        );
    }
    for changed in [
        frame.replace("Ask Codex to do anything", "draft"),
        frame.replace("[default]", "[other]"),
        frame.replace("Main", "Other"),
        frame.replace("GPT-6.3-Astra", "example"),
        frame.replace(" · high ·", " · queued ·"),
        frame.replacen("──────────", "text", 1),
        format!("↳ pending\n{frame}"),
        format!("• Working (12s • esc to interrupt)\n{frame}"),
        format!("{frame}\nextra"),
    ] {
        assert_ne!(classify("codex", &changed, "host").0, "idle", "{changed}");
    }
    for title in ["Action Required", "⠋ project"] {
        assert_ne!(classify("codex", frame, title).0, "idle");
    }
}

#[test]
fn old_titled_prompt_does_not_hide_an_edit_confirmation() {
    let screen = " Project summary ─\n❯ old question\n● Edit\n──────────────\nDo you want to make this edit to a.rs?\n❯ 1. Yes\n  2. No\n\nEsc to cancel · Tab to amend";
    assert_eq!(
        classify("claude", screen, "✳ ready"),
        ("blocked".into(), "legacy_no_prompt_blocker".into())
    );
}

#[test]
fn old_titled_prompt_does_not_hide_three_numbered_options() {
    let screen = " Project summary ─\n❯ old question\n  continued\n● Bash command\n──────────────\nDo you want to proceed?\n❯ 1. Yes\n  2. Yes, and don't ask again for this command\n  3. No\n\nEsc to cancel · Tab to amend";
    assert_eq!(
        classify("claude", screen, "✳ ready"),
        ("blocked".into(), "bash_permission_prompt".into())
    );
}

#[cfg(test)]
fn assert_edit_dialog_after_prompt(history: &str) {
    for border in [" Project summary ─", "──────────────"] {
        let frame = format!("{border}\n{history}\n──────────────\nDo you want to make this edit to a.rs?\n❯ 1. Yes\n  2. No\n\nEsc to cancel · Tab to amend");
        assert_eq!(
            classify("claude", &frame, "✳ ready"),
            ("blocked".into(), "legacy_no_prompt_blocker".into()),
            "{frame}"
        );
    }
}

#[test]
fn edit_dialog_directly_below_prompt() {
    assert_edit_dialog_after_prompt("❯ old question\n");
}

#[test]
fn edit_dialog_below_wrapped_prompt() {
    assert_edit_dialog_after_prompt("❯ old question\n  continued");
}

#[test]
fn edit_dialog_below_indented_output() {
    assert_edit_dialog_after_prompt("❯ old question\n  ⎿  Running…");
}

#[test]
fn claude_menu_below_box_preserves_draft() {
    for top in ["──────────", " Project summary ─"] {
        let frame = format!("{top}\n❯ /com\n──────────\n❯ /compact\n  /compare");
        assert_eq!(
            classify("claude", &frame, "✳ ready"),
            ("unknown".into(), "composer_has_text".into()),
            "{frame}"
        );
    }
}

#[test]
fn claude_status_below_box_preserves_draft() {
    for status in ["❯ project  main", "❯ main", "❯ . project", "❯ 1.project"] {
        let frame = format!(" Project summary ─\n❯ unfinished\n──────────\n{status}");
        assert_eq!(
            classify("claude", &frame, "✳ ready"),
            ("unknown".into(), "composer_has_text".into()),
            "{frame}"
        );
    }
}

#[test]
fn codex_idle_recap_is_not_a_queued_follow_up() {
    for footer in [
        "› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts",
        "──────────\n› Ask Codex to do anything\n──────────\nGPT-6 · studio\n? for shortcuts",
    ] {
        for recap in [
            "  ↳ Recap: Tests passed.",
            "  ↳ Recap: Fixed the parser and\n    checked the result.",
        ] {
            let screen = format!("• Finished.\n{recap}\n{footer}");
            assert_eq!(
                classify("codex", &screen, "host"),
                ("idle".into(), "codex_compact_ready".into()),
                "{screen}"
            );
            assert_ne!(
                classify(
                    "codex",
                    &screen.replace("Ask Codex to do anything", "draft"),
                    "host"
                )
                .0,
                "idle"
            );
        }
    }
}

#[test]
fn codex_queue_markers_override_recap_text() {
    let footer = "› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts";
    for above in [
        "• Queued follow-up inputs\n  ↳ Recap: continue",
        "Queued follow-up inputs\n  ↳ Recap: continue\n    with the tests",
        "  ↳ Recap: continue\n    shift+← edit last queued message",
        "  ↳ Recap: continue\n    with the tests\n    shift+← edit last queued message",
        "• Working (9s • esc to interrupt)\n  ↳ Recap: continue",
        "  ↳ ordinary queue item",
        "↳ Recap: unindented",
    ] {
        assert_ne!(
            classify("codex", &format!("{above}\n{footer}"), "host").0,
            "idle",
            "{above}"
        );
    }
}

#[test]
fn codex_recap_queued_until_turn_end() {
    let screen = "• Messages to be submitted at end of turn\n  ↳ Recap: continue\n› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts";
    assert_eq!(
        classify("codex", screen, "host"),
        ("unknown".into(), "codex_queued_input".into())
    );
}

#[test]
fn codex_recap_queued_after_tool_call_with_wrapped_hint() {
    let screen = "• Messages to be submitted after next tool call (press esc to\n  interrupt and send immediately)\n  ↳ Recap: continue\n› Ask Codex to do anything\nGPT-6 · studio\n? for shortcuts";
    assert_eq!(
        classify("codex", screen, "host"),
        ("unknown".into(), "codex_queued_input".into())
    );
}
