// SPDX-License-Identifier: Apache-2.0
// Adapted from Herdr v0.9.5 src/detect/manifest.rs (herdrdev/herdr).
// Kovan changes: bundled manifests only, lazy compilation, no disk or network
// lookups, no screen evidence in results, and no implicit idle state.

use regex::Regex;
use serde::Deserialize;
use std::sync::OnceLock;

/// Input to the detection engine, carrying the screen snapshot plus any
/// OSC-derived strings captured from the terminal title / progress sequences.
/// Pass empty strings for `osc_title` and `osc_progress` when the data is not
/// available — behavior is identical to the pre-OSC engine in that case.
#[derive(Debug, Clone, Copy)]
pub struct DetectionInput<'a> {
    pub screen: &'a str,
    pub osc_title: &'a str,
    pub osc_progress: &'a str,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct AgentManifest {
    id: String,
    #[serde(rename = "version")]
    _version: Option<String>,
    min_engine_version: Option<u32>,
    #[serde(rename = "updated_at")]
    _updated_at: Option<String>,
    #[serde(default, rename = "aliases")]
    _aliases: Vec<String>,
    #[serde(default)]
    rules: Vec<ManifestRule>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct ManifestRule {
    id: String,
    state: Option<ManifestState>,
    #[serde(default)]
    priority: i32,
    #[serde(default = "default_region")]
    region: String,
    #[serde(default)]
    visible_idle: bool,
    #[serde(default)]
    visible_blocker: bool,
    #[serde(default)]
    visible_working: bool,
    #[serde(default)]
    skip_state_update: bool,
    #[serde(default)]
    all: Vec<ManifestGate>,
    #[serde(default)]
    any: Vec<ManifestGate>,
    #[serde(default, rename = "not")]
    not_gate: Vec<ManifestGate>,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    regex: Vec<String>,
    #[serde(default)]
    line_regex: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct ManifestGate {
    #[serde(default)]
    all: Vec<ManifestGate>,
    #[serde(default)]
    any: Vec<ManifestGate>,
    #[serde(default, rename = "not")]
    not_gate: Vec<ManifestGate>,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    regex: Vec<String>,
    #[serde(default)]
    line_regex: Vec<String>,
}

#[derive(Debug, Clone)]
struct CompiledRule {
    gate: CompiledGate,
}

#[derive(Debug, Clone)]
struct CompiledGate {
    all: Vec<CompiledGate>,
    any: Vec<CompiledGate>,
    not_gate: Vec<CompiledGate>,
    contains: Vec<String>,
    regex: Vec<Regex>,
    line_regex: Vec<Regex>,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ManifestState {
    Idle,
    Working,
    Blocked,
    Unknown,
}

fn default_region() -> String {
    "whole_recent".to_string()
}

const BUNDLED_MANIFESTS: &[(&str, &str)] = &[
    ("amp", include_str!("manifests/amp.toml")),
    ("agy", include_str!("manifests/antigravity.toml")),
    ("claude", include_str!("manifests/claude.toml")),
    ("cline", include_str!("manifests/cline.toml")),
    ("codex", include_str!("manifests/codex.toml")),
    ("cursor", include_str!("manifests/cursor.toml")),
    ("devin", include_str!("manifests/devin.toml")),
    ("droid", include_str!("manifests/droid.toml")),
    ("gemini", include_str!("manifests/gemini.toml")),
    ("grok", include_str!("manifests/grok.toml")),
    ("hermes", include_str!("manifests/hermes.toml")),
    ("kilo", include_str!("manifests/kilo.toml")),
    ("kimi", include_str!("manifests/kimi.toml")),
    ("kiro", include_str!("manifests/kiro.toml")),
    ("letta", include_str!("manifests/letta.toml")),
    ("maki", include_str!("manifests/maki.toml")),
    ("muse", include_str!("manifests/muse.toml")),
    ("opencode", include_str!("manifests/opencode.toml")),
    ("pi", include_str!("manifests/pi.toml")),
    ("qodercli", include_str!("manifests/qodercli.toml")),
    ("qwen", include_str!("manifests/qwen.toml")),
    ("copilot", include_str!("manifests/github-copilot.toml")),
];

const MAX_RULES_PER_MANIFEST: usize = 128;
const MAX_GATE_DEPTH: usize = 8;
const MAX_TOTAL_GATES: usize = 512;
const MAX_MATCHERS_PER_GATE: usize = 32;
const MAX_TOTAL_MATCHERS: usize = 1024;
const MAX_MATCHER_CHARS: usize = 512;

struct Engine {
    rules: Vec<(ManifestRule, CompiledRule)>,
}

static ENGINES: [OnceLock<Result<Engine, String>>; BUNDLED_MANIFESTS.len()] =
    [const { OnceLock::new() }; BUNDLED_MANIFESTS.len()];

fn load(id: &str, content: &str) -> Result<Engine, String> {
    let mut manifest: AgentManifest = toml::from_str(content).map_err(|e| e.to_string())?;
    if manifest.id != id || manifest.min_engine_version.is_some_and(|v| v > 3) {
        return Err(format!("incompatible bundled manifest for {id}"));
    }
    // The bundled Gemini selector would match "yesterday" and "shallow"
    // anywhere in a draft. Keep the explicit dialog branches and tighten
    // only the standalone selection branch before compiling its regex.
    if id == "gemini" {
        for rule in &mut manifest.rules {
            if rule.id == "apply_or_allow_change" {
                for gate in &mut rule.any {
                    for pattern in &mut gate.line_regex {
                        if pattern == r"(?i)^\s*❯.*(yes|allow)" {
                            *pattern = r"(?i)^\s*❯\s*(?:\d+[.)]\s*)?(?:yes,\s*)?allow\s+(?:once|always|for this session)\s*$".into();
                        }
                    }
                }
            }
        }
    }
    validate_manifest(&manifest)?;
    let compiled = compile_manifest(&manifest)?;
    let mut rules: Vec<_> = manifest.rules.into_iter().zip(compiled).collect();
    // Herdr keeps the first rule on ties. A stable sort preserves that order
    // and lets the hot path stop on the first match.
    rules.sort_by_key(|(rule, _)| std::cmp::Reverse(rule.priority));
    Ok(Engine { rules })
}

#[cfg(test)]
pub(super) fn bundled_ids() -> Vec<&'static str> {
    BUNDLED_MANIFESTS.iter().map(|(id, _)| *id).collect()
}

// For a line that ends in a Codex timer: whether that timer carries the
// interrupt hint. None when the line has no such timer. The hint counts only
// inside a timer that ends the line or is followed by a " · " status suffix:
// text earlier on the line, as in "Read (esc to interrupt) passed (12s)", is
// not chrome. Where both readings fit, as in
// "Working (12s • esc to interrupt) · job (3s)", the live one is taken.
pub(super) fn final_timer_is_live(line: &str) -> Option<bool> {
    static TIMER: OnceLock<[Regex; 2]> = OnceLock::new();
    // The same timer and suffix as the bundled rule. Trailing blanks are
    // allowed after it, as the rule's own `\s*` allows them.
    let [live, any] = TIMER.get_or_init(|| {
        let timer = |hint| {
            Regex::new(&format!(
                r"^.* \((?:[0-9]+[hm] )*[0-9]+s{hint}\)(?: · [^\r\n]*)?[ \t\r]*$"
            ))
            .unwrap()
        };
        [
            timer(r" • [^\r\n]+? to interrupt"),
            timer(r"(?: • [^\r\n]+? to interrupt)?"),
        ]
    });
    if live.is_match(line) {
        Some(true)
    } else {
        any.is_match(line).then_some(false)
    }
}

// What the text matched by Codex's `screen_working_fallback` rule shows.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CodexTimer {
    // A line whose final timer carries the interrupt hint.
    Live,
    // No live line, and a "Working (12s)" status without the hint.
    HintlessWorking,
    // Only durations without the hint: finished summaries.
    Summary,
    // The rule matched, but no line parsed as a timer line. Not a summary.
    Unparsed,
}

// Reads every line of the matched block, not only its first: the block starts
// at the earliest line that can reach the end of the region, so a finished
// summary can sit above the live status. Any live timer wins; a reading that
// is not a confirmed summary must never be refined to idle.
pub(super) fn codex_timer(block: &str) -> CodexTimer {
    let mut reading = CodexTimer::Unparsed;
    for line in block.lines() {
        match final_timer_is_live(line) {
            Some(true) => return CodexTimer::Live,
            Some(false) if hintless_working_timer(line) => reading = CodexTimer::HintlessWorking,
            Some(false) if reading == CodexTimer::Unparsed => reading = CodexTimer::Summary,
            _ => {}
        }
    }
    reading
}

// Codex's own live status label with a timer and no interrupt hint, as in
// "• Working (12s)". The hint may be hidden or may not have fit, so this line
// is never a finished summary that an empty composer could outrank.
pub(super) fn hintless_working_timer(line: &str) -> bool {
    static WORKING: OnceLock<Regex> = OnceLock::new();
    WORKING
        .get_or_init(|| {
            Regex::new(r"^(?:[•◦][ \t]+)?Working \((?:[0-9]+[hm] )*[0-9]+s\)(?: · [^\r\n]*)?$")
                .unwrap()
        })
        .is_match(line.trim().trim_end_matches('\r'))
}

pub(super) fn evaluate(id: &str, input: DetectionInput<'_>) -> (&'static str, &'static str) {
    let Some(index) = BUNDLED_MANIFESTS.iter().position(|(name, _)| *name == id) else {
        return ("unknown", "no_manifest");
    };
    let Ok(engine) = ENGINES[index].get_or_init(|| load(id, BUNDLED_MANIFESTS[index].1)) else {
        return ("unknown", "invalid_manifest");
    };
    for (rule, compiled) in &engine.rules {
        let text = region(input, &rule.region);
        if !compiled_rule_matches(compiled, text) {
            continue;
        }
        if id == "amp" && rule.id == "approval_footer" && !super::amp_approval_live(input.screen) {
            continue;
        }
        // Inspect the actual timer match above the current composer. The
        // last line of the full screen is usually an unrelated status footer.
        // A duration alone also ends finished summaries ("passed (12s)"), so
        // only the interrupt hint of the live status line counts as working (#48).
        if id == "codex" && rule.id == "screen_working_fallback" {
            let block = compiled
                .gate
                .regex
                .first()
                .and_then(|re| re.find(text))
                .map_or("", |m| m.as_str());
            match codex_timer(block) {
                CodexTimer::Live => {}
                // "Working (12s)" may be a live status whose hint is hidden or
                // did not fit: not confirmed working, and never refined to idle.
                CodexTimer::HintlessWorking => {
                    return ("unknown", "codex_hintless_working_timer");
                }
                CodexTimer::Summary => return ("unknown", "ambiguous_elapsed_summary"),
                // Not understood: neither working nor a summary an empty
                // composer may outrank.
                CodexTimer::Unparsed => return ("unknown", "codex_unparsed_timer"),
            }
        }
        let state = match rule.state {
            _ if rule.skip_state_update => "unknown",
            _ if id == "cline" && rule.id == "default_cline_working" => "unknown",
            // Codex's default idle title rule matches any non-empty title.
            // tmux may supply a hostname even if the app emitted no OSC.
            // Claude Code keeps its title of rest while a dialog or a panel
            // stands there. Only an empty prompt shows that nobody is asked.
            Some(ManifestState::Idle)
                if matches!(id, "claude" | "codex") && rule.id == "osc_title_idle" =>
            {
                "unknown"
            }
            Some(ManifestState::Idle) => "idle",
            Some(ManifestState::Working) => "working",
            Some(ManifestState::Blocked) => "blocked",
            Some(ManifestState::Unknown) | None => "unknown",
        };
        return (state, rule.id.as_str());
    }
    ("unknown", "no_match")
}

#[test]
fn bundled_rules_are_compatible() {
    for &(id, content) in BUNDLED_MANIFESTS {
        assert_eq!(super::canonical_agent(id), Some(id));
        load(id, content).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(
            super::classify(id, "Unrecognized UI v99", "host").0,
            "unknown",
            "{id}"
        );
    }
}

// The timer of Codex's bundled `screen_working_fallback` rule and the copy in
// `final_timer_is_live` must agree: whatever the rule matches, the helper parses.
#[test]
fn codex_timer_helper_agrees_with_the_bundled_rule() {
    let content = BUNDLED_MANIFESTS
        .iter()
        .find(|(id, _)| *id == "codex")
        .unwrap()
        .1;
    let engine = load("codex", content).unwrap();
    let (rule, compiled) = engine
        .rules
        .iter()
        .find(|(rule, _)| rule.id == "screen_working_fallback")
        .unwrap();
    // The helper copies this part of the rule's source. An upstream change of
    // the timer or its suffix fails here before it can disagree on a screen.
    let timer = r"\((?:[0-9]+[hm] )*[0-9]+s(?: • [^\r\n]+? to interrupt)?\)(?: · [^\r\n]*)?";
    assert_eq!(rule.regex.len(), 1);
    assert_eq!(rule.regex[0].matches(timer).count(), 1, "{}", rule.regex[0]);
    let bundled = compiled.gate.regex.first().unwrap();

    let prefixes = ["", "• ", "◦ ", "  "];
    let labels = [
        "Working",
        "Running tests",
        "passed",
        "Ran cargo test",
        "Read (esc to interrupt) again",
        "Read docs (5s • esc to interrupt) passed",
        "Build finished (3s) then",
        "x",
    ];
    let timers = [
        "0s", "12s", "1m 2s", "1h 2m 3s", "2h 5s", "12", "1m", "12 s", "1.5s",
    ];
    let hints = [
        "",
        " • esc to interrupt",
        " • ctrl+x to interrupt",
        " • press any key to interrupt",
        " - esc to interrupt",
        " • esc to cancel",
    ];
    let suffixes = [
        "",
        " · 1 background terminal running",
        " · a (3s)",
        " ·",
        " extra",
    ];
    let ends = ["", "   ", "\t", "\r"];
    let tails = [
        "",
        "\n",
        "\n\n",
        "\nplain continuation",
        "\n↳ queued: next step",
        "\n• Queued follow-up inputs\n  more",
        "\npassed (3s)",
        "\nRunning (1m 2s • ctrl+x to interrupt)",
        "\n• Done.",
    ];
    let (mut matched, mut live, mut summaries) = (0, 0, 0);
    for prefix in prefixes {
        for label in labels {
            for time in timers {
                for hint in hints {
                    for suffix in suffixes {
                        for end in ends {
                            for tail in tails {
                                let text =
                                    format!("{prefix}{label} ({time}{hint}){suffix}{end}{tail}");
                                let Some(found) = bundled.find(&text) else {
                                    continue;
                                };
                                matched += 1;
                                // Every line the rule starts its match on is a
                                // timer line for the helper as well.
                                let first = found.as_str().lines().next().unwrap_or_default();
                                assert!(
                                    final_timer_is_live(first).is_some(),
                                    "rule matched, helper did not: {first:?} in {text:?}"
                                );
                                let reading = codex_timer(found.as_str());
                                assert_ne!(reading, CodexTimer::Unparsed, "{text:?}");
                                match reading {
                                    CodexTimer::Live => live += 1,
                                    CodexTimer::Summary => summaries += 1,
                                    _ => {}
                                }
                                // Live exactly when a line of the block was
                                // generated with a valid timer and the hint.
                                let valid_time =
                                    matches!(time, "0s" | "12s" | "1m 2s" | "1h 2m 3s" | "2h 5s");
                                let ends_hint = hint.ends_with(" to interrupt");
                                let own = valid_time && hint.starts_with(" • ") && ends_hint;
                                // The rule's lazy hint may run from an earlier
                                // timer on the line to the end of this one.
                                let earlier =
                                    label.contains("(5s • esc to interrupt)") && ends_hint;
                                let first_live = found.start() == 0 && (own || earlier);
                                let hinted = first_live || tail.contains(" to interrupt)");
                                assert_eq!(reading == CodexTimer::Live, hinted, "{text:?}");
                            }
                        }
                    }
                }
            }
        }
    }
    // The corpus exercises both readings; an empty loop would prove nothing.
    assert!(
        matched > 5_000 && live > 1_000 && summaries > 1_000,
        "{matched} {live} {summaries}"
    );

    // Fixed points of the agreement.
    for (line, reading) in [
        ("• Working (12s • esc to interrupt)", Some(true)),
        ("• Working (12s • esc to interrupt)   ", Some(true)),
        (
            "Working (1h 2m 3s • ctrl+x to interrupt) · 1 job\r",
            Some(true),
        ),
        ("passed (12s)", Some(false)),
        (
            "• Read docs (5s • esc to interrupt) passed (12s)",
            Some(false),
        ),
        ("• Working (12s • esc to interrupt) · job (3s)", Some(true)),
        ("• Working (12s) · job (3s • esc to interrupt)", Some(true)),
        ("Working (0s) · ", Some(false)),
        ("• Working (12s • esc to cancel)", None),
        ("• Working (12 seconds)", None),
        ("• Working", None),
    ] {
        assert_eq!(final_timer_is_live(line), reading, "{line:?}");
        // What the helper cannot parse, the rule does not match either.
        if reading.is_none() {
            assert!(bundled.find(line).is_none(), "{line:?}");
        }
    }
    assert_eq!(codex_timer(""), CodexTimer::Unparsed);
    assert_eq!(codex_timer("no timer here"), CodexTimer::Unparsed);
    assert_eq!(
        codex_timer("passed (1s)\nWorking (2s)"),
        CodexTimer::HintlessWorking
    );
    assert_eq!(
        codex_timer("Working (2s)\npassed (1s)"),
        CodexTimer::HintlessWorking
    );
    assert_eq!(
        codex_timer("passed (1s)\nok (2s • esc to interrupt)"),
        CodexTimer::Live
    );
}

#[test]
fn empty_literals_cannot_match_every_screen() {
    let input = "id='example'\n[[rules]]\nid='prompt'\nstate='blocked'\ncontains=['']";
    assert!(load("example", input).is_err());
    assert!(load("example", &input.replace("['']", "['Approve?']")).is_ok());
}

fn validate_manifest(manifest: &AgentManifest) -> Result<(), String> {
    if manifest.rules.is_empty() {
        return Err("manifest must contain at least one rule".to_string());
    }
    if manifest.rules.len() > MAX_RULES_PER_MANIFEST {
        return Err(format!(
            "manifest contains {} rules, max is {MAX_RULES_PER_MANIFEST}",
            manifest.rules.len()
        ));
    }

    let mut complexity = ManifestComplexity::default();
    for rule in &manifest.rules {
        if rule.id.trim().is_empty() {
            return Err("manifest rule id must not be empty".to_string());
        }
        if rule.skip_state_update {
            if rule.state != Some(ManifestState::Unknown) {
                return Err(format!(
                    "rule {} uses skip_state_update without state = \"unknown\"",
                    rule.id
                ));
            }
            if rule.visible_idle || rule.visible_blocker || rule.visible_working {
                return Err(format!(
                    "rule {} uses skip_state_update with visible state evidence",
                    rule.id
                ));
            }
        }
        validate_region_name(&rule.region)
            .map_err(|err| format!("rule {} uses invalid region: {err}", rule.id))?;
        if rule.region.trim().starts_with("top_non_empty_lines(")
            && manifest
                .min_engine_version
                .is_some_and(|version| version < TOP_NON_EMPTY_LINES_ENGINE_VERSION)
        {
            return Err(format!(
                "rule {} uses top_non_empty_lines but min_engine_version is below {}",
                rule.id, TOP_NON_EMPTY_LINES_ENGINE_VERSION
            ));
        }
        validate_rule_gate(rule, &mut complexity)
            .map_err(|err| format!("rule {} has invalid matcher gates: {err}", rule.id))?;
    }

    Ok(())
}

#[derive(Default)]
struct ManifestComplexity {
    total_gates: usize,
    total_matchers: usize,
}

fn validate_rule_gate(
    rule: &ManifestRule,
    complexity: &mut ManifestComplexity,
) -> Result<(), String> {
    validate_gate(&manifest_gate_from_rule(rule), "rule", 0, complexity)
}

fn validate_gate(
    gate: &ManifestGate,
    context: &str,
    depth: usize,
    complexity: &mut ManifestComplexity,
) -> Result<(), String> {
    if depth > MAX_GATE_DEPTH {
        return Err(format!("{context} exceeds max gate depth {MAX_GATE_DEPTH}"));
    }
    complexity.total_gates += 1;
    if complexity.total_gates > MAX_TOTAL_GATES {
        return Err(format!("manifest exceeds max gate count {MAX_TOTAL_GATES}"));
    }
    validate_matcher_limits(gate, context, complexity)?;
    if !gate_has_positive_matcher(gate) {
        return Err(format!("{context} must contain a positive matcher"));
    }
    validate_regex_patterns(&gate.regex, context, "regex")?;
    validate_regex_patterns(&gate.line_regex, context, "line_regex")?;
    for nested in &gate.all {
        validate_gate(nested, "all gate", depth + 1, complexity)?;
    }
    for nested in &gate.any {
        validate_gate(nested, "any gate", depth + 1, complexity)?;
    }
    for nested in &gate.not_gate {
        if !gate_has_any_matcher(nested) {
            return Err(format!("{context} contains an empty not gate"));
        }
        validate_not_gate(nested, depth + 1, complexity)?;
    }
    Ok(())
}

fn validate_not_gate(
    gate: &ManifestGate,
    depth: usize,
    complexity: &mut ManifestComplexity,
) -> Result<(), String> {
    if depth > MAX_GATE_DEPTH {
        return Err(format!("not gate exceeds max gate depth {MAX_GATE_DEPTH}"));
    }
    complexity.total_gates += 1;
    if complexity.total_gates > MAX_TOTAL_GATES {
        return Err(format!("manifest exceeds max gate count {MAX_TOTAL_GATES}"));
    }
    validate_matcher_limits(gate, "not gate", complexity)?;
    if !gate_has_any_matcher(gate) {
        return Err("not gate must contain a matcher".to_string());
    }
    validate_regex_patterns(&gate.regex, "not gate", "regex")?;
    validate_regex_patterns(&gate.line_regex, "not gate", "line_regex")?;
    for nested in &gate.all {
        validate_gate(nested, "not all gate", depth + 1, complexity)?;
    }
    for nested in &gate.any {
        validate_gate(nested, "not any gate", depth + 1, complexity)?;
    }
    for nested in &gate.not_gate {
        validate_not_gate(nested, depth + 1, complexity)?;
    }
    Ok(())
}

fn validate_matcher_limits(
    gate: &ManifestGate,
    context: &str,
    complexity: &mut ManifestComplexity,
) -> Result<(), String> {
    let matcher_count = gate.contains.len() + gate.regex.len() + gate.line_regex.len();
    if gate.contains.iter().any(String::is_empty) {
        return Err(format!("{context} contains an empty literal"));
    }
    if matcher_count > MAX_MATCHERS_PER_GATE {
        return Err(format!(
            "{context} has {matcher_count} direct matchers, max is {MAX_MATCHERS_PER_GATE}"
        ));
    }
    complexity.total_matchers += matcher_count;
    if complexity.total_matchers > MAX_TOTAL_MATCHERS {
        return Err(format!(
            "manifest exceeds max matcher count {MAX_TOTAL_MATCHERS}"
        ));
    }
    for value in gate
        .contains
        .iter()
        .chain(gate.regex.iter())
        .chain(gate.line_regex.iter())
    {
        if value.chars().count() > MAX_MATCHER_CHARS {
            return Err(format!(
                "{context} matcher exceeds max length {MAX_MATCHER_CHARS}"
            ));
        }
    }
    Ok(())
}

fn validate_regex_patterns(patterns: &[String], context: &str, field: &str) -> Result<(), String> {
    for pattern in patterns {
        Regex::new(pattern).map_err(|err| {
            format!("{context} contains invalid {field} pattern {pattern:?}: {err}")
        })?;
    }
    Ok(())
}

fn gate_has_positive_matcher(gate: &ManifestGate) -> bool {
    !gate.contains.is_empty()
        || !gate.regex.is_empty()
        || !gate.line_regex.is_empty()
        || !gate.all.is_empty()
        || !gate.any.is_empty()
}

fn gate_has_any_matcher(gate: &ManifestGate) -> bool {
    gate_has_positive_matcher(gate) || !gate.not_gate.is_empty()
}

fn validate_region_name(spec: &str) -> Result<(), String> {
    let trimmed = spec.trim();
    match trimmed {
        "whole_recent"
        | "after_last_prompt_marker"
        | "before_current_prompt_marker"
        | "whole_recent_without_current_prompt_marker"
        | "current_prompt_block_marker"
        | "after_current_prompt_block_marker"
        | "prompt_box_body"
        | "above_prompt_box"
        | "last_non_empty_above_prompt_box"
        | "after_last_horizontal_rule"
        | "osc_title"
        | "osc_progress" => Ok(()),
        _ if region_count(trimmed, "bottom_lines").is_some()
            || region_count(trimmed, "bottom_non_empty_lines").is_some()
            || top_region_count(trimmed).is_some() =>
        {
            Ok(())
        }
        _ => Err(trimmed.to_string()),
    }
}

fn manifest_gate_from_rule(rule: &ManifestRule) -> ManifestGate {
    ManifestGate {
        all: rule.all.clone(),
        any: rule.any.clone(),
        not_gate: rule.not_gate.clone(),
        contains: rule.contains.clone(),
        regex: rule.regex.clone(),
        line_regex: rule.line_regex.clone(),
    }
}

fn compile_manifest(manifest: &AgentManifest) -> Result<Vec<CompiledRule>, String> {
    manifest
        .rules
        .iter()
        .map(|rule| {
            compile_gate(&manifest_gate_from_rule(rule))
                .map(|gate| CompiledRule { gate })
                .map_err(|err| format!("rule {} could not be compiled: {err}", rule.id))
        })
        .collect()
}

fn compile_gate(gate: &ManifestGate) -> Result<CompiledGate, String> {
    Ok(CompiledGate {
        all: gate
            .all
            .iter()
            .map(compile_gate)
            .collect::<Result<_, _>>()?,
        any: gate
            .any
            .iter()
            .map(compile_gate)
            .collect::<Result<_, _>>()?,
        not_gate: gate
            .not_gate
            .iter()
            .map(compile_gate)
            .collect::<Result<_, _>>()?,
        contains: gate
            .contains
            .iter()
            .map(|needle| needle.to_lowercase())
            .collect(),
        regex: gate
            .regex
            .iter()
            .map(|pattern| Regex::new(pattern).map_err(|err| err.to_string()))
            .collect::<Result<_, _>>()?,
        line_regex: gate
            .line_regex
            .iter()
            .map(|pattern| Regex::new(pattern).map_err(|err| err.to_string()))
            .collect::<Result<_, _>>()?,
    })
}

fn compiled_rule_matches(rule: &CompiledRule, text: &str) -> bool {
    let lower_text = text.to_lowercase();
    compiled_gate_matches(&rule.gate, text, &lower_text)
}

fn compiled_gate_matches(gate: &CompiledGate, text: &str, lower_text: &str) -> bool {
    if !gate
        .contains
        .iter()
        .all(|needle| lower_text.contains(needle))
    {
        return false;
    }

    if !gate.regex.iter().all(|regex| regex.is_match(text)) {
        return false;
    }

    if !gate
        .line_regex
        .iter()
        .all(|regex| text.lines().any(|line| regex.is_match(line)))
    {
        return false;
    }

    if !gate
        .all
        .iter()
        .all(|nested| compiled_gate_matches(nested, text, lower_text))
    {
        return false;
    }

    if !gate.any.is_empty()
        && !gate
            .any
            .iter()
            .any(|nested| compiled_gate_matches(nested, text, lower_text))
    {
        return false;
    }

    if gate
        .not_gate
        .iter()
        .any(|nested| compiled_gate_matches(nested, text, lower_text))
    {
        return false;
    }

    true
}

fn region<'a>(input: DetectionInput<'a>, spec: &str) -> &'a str {
    let trimmed = spec.trim();
    // OSC regions source from their dedicated fields, not the screen.
    match trimmed {
        "osc_title" => return input.osc_title,
        "osc_progress" => return input.osc_progress,
        _ => {}
    }
    // All other regions operate on the screen content as before.
    let content = input.screen;
    match trimmed {
        "whole_recent" => content,
        "after_last_prompt_marker" => after_last_prompt_marker(content),
        "before_current_prompt_marker" => before_current_prompt_marker(content),
        "whole_recent_without_current_prompt_marker" => {
            whole_recent_without_current_prompt_marker(content)
        }
        "current_prompt_block_marker" => current_prompt_block_marker(content).unwrap_or(""),
        "after_current_prompt_block_marker" => {
            after_current_prompt_block_marker(content).unwrap_or("")
        }
        "prompt_box_body" => prompt_box_body(content).unwrap_or(""),
        "above_prompt_box" => above_prompt_box(content),
        "last_non_empty_above_prompt_box" => last_non_empty_line(above_prompt_box(content)),
        "after_last_horizontal_rule" => after_last_horizontal_rule(content),
        _ => {
            if let Some(count) = region_count(trimmed, "bottom_lines") {
                return bottom_lines(content, count);
            }
            if let Some(count) = region_count(trimmed, "bottom_non_empty_lines") {
                return bottom_non_empty_lines(content, count);
            }
            if let Some(count) = top_region_count(trimmed) {
                return top_non_empty_lines(content, count);
            }
            ""
        }
    }
}

fn region_count(spec: &str, name: &str) -> Option<usize> {
    spec.strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('('))
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|count| count.parse::<usize>().ok())
}

const TOP_NON_EMPTY_LINES_ENGINE_VERSION: u32 = 3;
const MAX_TOP_REGION_LINE_COUNT: usize = u16::MAX as usize;

fn top_region_count(spec: &str) -> Option<usize> {
    let count = spec
        .strip_prefix("top_non_empty_lines")?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    if count.starts_with('0') || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    count
        .parse::<usize>()
        .ok()
        .filter(|count| *count <= MAX_TOP_REGION_LINE_COUNT)
}

fn bottom_lines(content: &str, count: usize) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(count);
    slice_from_line_index(content, &lines, start)
}

fn bottom_non_empty_lines(content: &str, count: usize) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let Some(start_index) = lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, line)| !line.trim().is_empty())
        .take(count)
        .last()
        .map(|(index, _)| index)
    else {
        return "";
    };
    slice_from_line_index(content, &lines, start_index)
}

fn top_non_empty_lines(content: &str, count: usize) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let Some(end_index) = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .take(count)
        .last()
        .map(|(index, _)| index)
    else {
        return "";
    };
    let byte_offset = line_start_offset(content, &lines, end_index + 1);
    &content[..byte_offset]
}

fn after_last_prompt_marker(content: &str) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let Some(index) = lines.iter().rposition(|line| codex_prompt_line(line)) else {
        return content;
    };
    slice_from_line_index(content, &lines, index + 1)
}

fn before_current_prompt_marker(content: &str) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let Some(index) = current_codex_prompt_index(&lines) else {
        return content;
    };
    let byte_offset = lines[..index]
        .iter()
        .map(|line| line.len() + 1)
        .sum::<usize>();
    &content[..byte_offset.min(content.len())]
}

fn whole_recent_without_current_prompt_marker(content: &str) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    if current_codex_prompt_index(&lines).is_some() {
        ""
    } else {
        content
    }
}

fn current_prompt_block_marker(content: &str) -> Option<&str> {
    let lines: Vec<&str> = content.lines().collect();
    let prompt_index = current_codex_prompt_index(&lines)?;
    lines[..prompt_index]
        .iter()
        .rev()
        .find(|line| codex_block_marker_line(line))
        .copied()
}

fn after_current_prompt_block_marker(content: &str) -> Option<&str> {
    let lines: Vec<&str> = content.lines().collect();
    let prompt_index = current_codex_prompt_index(&lines)?;
    let block_index = lines[..prompt_index]
        .iter()
        .rposition(|line| codex_block_marker_line(line))?;
    Some(slice_from_line_index(content, &lines, block_index))
}

fn current_codex_prompt_index(lines: &[&str]) -> Option<usize> {
    let prompt_index = lines.iter().rposition(|line| codex_prompt_line(line))?;
    if lines[prompt_index + 1..]
        .iter()
        .any(|line| codex_block_marker_line(line))
    {
        return None;
    }
    Some(prompt_index)
}

fn codex_prompt_line(line: &str) -> bool {
    line == "›" || line.starts_with("› ")
}

fn codex_block_marker_line(line: &str) -> bool {
    line.starts_with('•') || line.starts_with('■') || line.starts_with('✗') || line.starts_with('✓')
}

pub(super) fn prompt_box_body(content: &str) -> Option<&str> {
    let lines: Vec<&str> = content.lines().collect();
    let top = prompt_box_top_border_index(&lines)?;
    let start = line_start_offset(content, &lines, top + 1);
    let end_index = lines[top + 1..]
        .iter()
        .position(|line| is_horizontal_rule(line))
        .map(|relative| top + 1 + relative)
        .unwrap_or(lines.len());
    let end = line_start_offset(content, &lines, end_index);
    Some(&content[start.min(content.len())..end.min(content.len())])
}

fn above_prompt_box(content: &str) -> &str {
    let lines: Vec<&str> = content.lines().collect();
    let Some(top) = prompt_box_top_border_index(&lines) else {
        return content;
    };
    let end = line_start_offset(content, &lines, top);
    &content[..end.min(content.len())]
}

// A padded answer can end at the same column as a UI hint. Require the
// whole hint as well as padding beyond a normal two-space continuation.
fn claude_clear_hint(raw: &str) -> bool {
    static HINT: OnceLock<Regex> = OnceLock::new();
    HINT.get_or_init(|| {
        Regex::new(r"^ {4,}new task\? /clear to save [0-9]+(?:\.[0-9]+)?(?i:[km]) tokens$").unwrap()
    })
    .is_match(raw)
}

// A shell count alone can describe an idle shell. Require the current turn
// summary to corroborate the live footer with the same positive count.
pub(super) fn running_shells(screen: &str) -> bool {
    static SUMMARY: OnceLock<Regex> = OnceLock::new();
    let summary = SUMMARY.get_or_init(|| {
        Regex::new(r"^[✻✳✽✢✶*·] .+ · ([1-9][0-9]* shells?) still running$").unwrap()
    });
    // Keep indentation until we have identified wrapped recap text.
    let mut rows = screen
        .lines()
        .rev()
        .map(str::trim_end)
        .filter(|s| !s.is_empty());
    let Some(footer) = rows.next() else {
        return false;
    };
    if !rows.by_ref().take(2).any(is_horizontal_rule) {
        return false;
    }
    if !rows
        .next()
        .is_some_and(|line| line.trim_start().starts_with('❯'))
    {
        return false;
    }
    if !rows
        .next()
        .is_some_and(|s| is_horizontal_rule(s) || s.ends_with('─'))
    {
        return false;
    }
    // Walk upward from the box, never past a turn boundary. A wrapped line
    // must belong to a recap, and survey answers must have their question.
    let mut needs_recap = false;
    let mut needs_question = false;
    let mut crossed_clear_hint = false;
    let mut unpaired_bullet = false;
    for (distance, raw) in rows.enumerate() {
        let line = raw.trim_start();
        // A response bullet is a boundary except on the feedback prompt.
        let question = line.strip_prefix("● ").unwrap_or(line);
        if matches!(
            question,
            "How is Claude doing this session?" | "How is Claude doing this session? (optional)"
        ) && !needs_recap
        {
            unpaired_bullet |= !needs_question && line.starts_with("● ");
            needs_question = false;
        } else if needs_question {
            return false;
        } else if line.starts_with("※ Recap:") || line.starts_with("※ recap:") {
            needs_recap = false;
        // Keep the adjacent case unchanged. Across status rows require a
        // column-zero summary, so an indented quote cannot supply evidence.
        } else if let Some(count) = summary.captures(if distance == 0 { line } else { raw }) {
            return !needs_recap && footer.split('·').any(|part| part.trim() == &count[1]);
        } else if !needs_recap && claude_clear_hint(raw) {
            crossed_clear_hint = true;
        } else if !needs_recap && line.starts_with("◎ /goal ") {
            continue;
        } else if line.starts_with("1: Bad")
            && line.contains("2: Fine")
            && line.contains("3: Good")
            && !needs_recap
        {
            needs_question = true;
        } else if raw != line
            && !line.starts_with(['❯', '●', '✻', '✳', '✽', '✢', '✶', '*', '·', '─', '◎', '※'])
        {
            needs_recap = true;
        } else {
            return false;
        }
        // The hint can appear on either side of a survey. Without choices
        // the bullet may instead start a new answer quoting the question.
        if crossed_clear_hint && unpaired_bullet {
            return false;
        }
    }
    false
}

fn after_last_horizontal_rule(content: &str) -> &str {
    let mut last_rule_end = 0usize;
    let mut offset = 0usize;
    for line in content.lines() {
        let next_offset = offset + line.len() + 1;
        if is_horizontal_rule(line) {
            last_rule_end = next_offset.min(content.len());
        }
        offset = next_offset;
    }
    &content[last_rule_end..]
}

fn last_non_empty_line(content: &str) -> &str {
    content
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
}

fn prompt_box_top_border_index(lines: &[&str]) -> Option<usize> {
    // A long title can leave only the trailing rule glyph. Accept that
    // shape only directly above a composer with a full lower rule.
    let bottom = lines.iter().rposition(|line| is_horizontal_rule(line))?;
    // Only a numbered choice identifies a dialog here. Completion menus
    // and status rows can also start with ❯ below a real draft.
    if lines[bottom + 1..].iter().any(|line| {
        line.trim_start().strip_prefix('❯').is_some_and(|rest| {
            let rest = rest.trim_start();
            let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            digits.len() < rest.len() && digits.starts_with(". ")
        })
    }) {
        return None;
    }
    // Only blank or indented rows continue a draft. A flush-left answer
    // above a dialog rule separates that dialog from the old composer.
    for prompt in (1..bottom).rev() {
        let line = lines[prompt];
        if is_horizontal_rule(line) {
            break;
        }
        if line.trim_start().starts_with('❯') {
            let title = lines[prompt - 1];
            if title.trim_end().ends_with(" ─") && !title.trim_start().starts_with('❯') {
                return Some(prompt - 1);
            }
        }
        if !line.is_empty() && !line.starts_with(char::is_whitespace) {
            break;
        }
    }
    let mut border_count = 0;
    for index in (0..lines.len()).rev() {
        if is_horizontal_rule(lines[index]) {
            border_count += 1;
            if border_count == 2 {
                // The same between two lines: with a second row in the first column it is no composer but a part of the
                // talk, and the message that somebody sent there must not be read as a prompt or a draft.
                let mut flush = lines[index + 1..bottom]
                    .iter()
                    .filter(|line| !line.is_empty() && !line.starts_with(char::is_whitespace));
                return (flush.nth(1).is_none()).then_some(index);
            }
        }
    }
    None
}

fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    let rule_chars = trimmed.chars().take_while(|&ch| ch == '─').count();
    if rule_chars == 0 {
        return false;
    }

    let rule_bytes = trimmed
        .char_indices()
        .nth(rule_chars)
        .map(|(index, _)| index)
        .unwrap_or(trimmed.len());
    let suffix = trimmed[rule_bytes..].trim_start();

    suffix.is_empty() || rule_chars >= 3
}

fn slice_from_line_index<'a>(content: &'a str, lines: &[&str], index: usize) -> &'a str {
    let byte_offset = line_start_offset(content, lines, index);
    &content[byte_offset.min(content.len())..]
}

fn line_start_offset(content: &str, lines: &[&str], index: usize) -> usize {
    lines[..index.min(lines.len())]
        .iter()
        .map(|line| line.len() + 1)
        .sum::<usize>()
        .min(content.len())
}

// Herdr v0.9.5, src/detect/manifest/tests.rs, Apache-2.0.
// Kovan retains the region fixtures, omits upstream remote/override tests,
// and adds one independent screen or OSC example per bundled TOML manifest.
#[cfg(test)]
mod fixtures {
    use super::*;

    #[test]
    fn every_bundled_agent_matches_a_positive_signal() {
        let cases = [
            (
                "amp",
                "Waiting for approval\nEsc to cancel",
                "",
                "blocked",
                "approval_footer",
            ),
            (
                "agy",
                "↑↓ Navigate · Esc Skip",
                "",
                "blocked",
                "question_prompt",
            ),
            ("claude", "─────\n❯\n─────", "", "idle", "live_prompt_box"),
            (
                "cline",
                "[ACT MODE] Execute command?\nYes",
                "",
                "blocked",
                "tool_permission",
            ),
            (
                "codex",
                "Updating…",
                "Action Required",
                "blocked",
                "osc_title_blocked",
            ),
            (
                "cursor",
                "Reading files · Ctrl+C to stop",
                "",
                "working",
                "stop_hint_working",
            ),
            (
                "devin",
                "Approve once\n↑↓ select · Enter confirm · Esc cancel",
                "",
                "blocked",
                "permission_prompt",
            ),
            (
                "droid",
                "Generating… Esc to stop",
                "",
                "working",
                "stop_hint_working",
            ),
            (
                "gemini",
                "│ Apply this change\nEsc to cancel",
                "",
                "blocked",
                "apply_or_allow_change",
            ),
            (
                "grok",
                "",
                "Action Required",
                "blocked",
                "osc_title_blocked",
            ),
            (
                "hermes",
                "",
                "⚠ Confirmation",
                "blocked",
                "osc_title_blocked",
            ),
            (
                "kilo",
                "Generating · Esc interrupt",
                "",
                "working",
                "esc_interrupt_working",
            ),
            (
                "kimi",
                "Thinking\n🌘",
                "",
                "working",
                "moon_spinner_working",
            ),
            (
                "kiro",
                "› Ask a question or describe a task",
                "",
                "idle",
                "live_prompt_idle",
            ),
            ("letta", "", "⠋ writing", "working", "osc_title_working"),
            (
                "maki",
                " ⠹ [BUILD] Writing",
                "",
                "working",
                "status_bar_spinner_working",
            ),
            (
                "muse",
                "Enter to select · Tab for an optional note",
                "",
                "blocked",
                "pick_request_blocked",
            ),
            (
                "opencode",
                "△ Permission required\nEsc to interrupt",
                "",
                "blocked",
                "permission_required",
            ),
            ("pi", "⠋ Working", "", "working", "working_literal"),
            (
                "qodercli",
                "Awaiting approval\nAllow · Reject",
                "",
                "blocked",
                "confirmation_or_input_blocker",
            ),
            ("qwen", "", "✳ Pending", "blocked", "osc_title_blocked"),
            (
                "copilot",
                "◎ Waiting for background agents",
                "",
                "working",
                "background_agents_working",
            ),
        ];
        let mut expected = BUNDLED_MANIFESTS
            .iter()
            .map(|m| m.0)
            .collect::<std::collections::BTreeSet<_>>();
        for (agent, screen, osc_title, state, rule) in cases {
            assert!(
                expected.remove(agent),
                "duplicate or unknown fixture: {agent}"
            );
            let input = DetectionInput {
                screen,
                osc_title,
                osc_progress: "",
            };
            assert_eq!(evaluate(agent, input), (state, rule), "{agent}");
        }
        assert!(expected.is_empty(), "missing fixtures: {expected:?}");
    }

    #[test]
    fn screen_regions_extract_structure_without_classifying_agent_state() {
        for (screen, spec, expected) in [
            ("old\n\nnew\n", "bottom_lines(2)", "\nnew\n"),
            (
                "before\n› input\nafter\n",
                "after_last_prompt_marker",
                "after\n",
            ),
            (
                "before\n› input\nafter\n",
                "before_current_prompt_marker",
                "before\n",
            ),
            (
                "before\n› input\nafter\n",
                "whole_recent_without_current_prompt_marker",
                "",
            ),
            (
                "no marker\n",
                "whole_recent_without_current_prompt_marker",
                "no marker\n",
            ),
            (
                "• old\n■ latest\n› input\n",
                "current_prompt_block_marker",
                "■ latest",
            ),
            (
                "• old\n■ latest\n› input\n",
                "after_current_prompt_block_marker",
                "■ latest\n› input\n",
            ),
            ("› old\n• new\n", "current_prompt_block_marker", ""),
            (
                "above\n\n───\nbody\n───\nfooter\n",
                "above_prompt_box",
                "above\n\n",
            ),
            (
                "above\n\n───\nbody\n───\nfooter\n",
                "last_non_empty_above_prompt_box",
                "above",
            ),
            (
                "above\n───\nbody\n───\nfooter\n",
                "prompt_box_body",
                "body\n",
            ),
            (
                "above\n───\nbody\n───\nfooter\n",
                "after_last_horizontal_rule",
                "footer\n",
            ),
        ] {
            assert_eq!(
                region(
                    DetectionInput {
                        screen,
                        osc_title: "",
                        osc_progress: ""
                    },
                    spec
                ),
                expected,
                "region={spec}"
            );
        }
    }

    #[test]
    fn bottom_non_empty_lines_uses_bottom_occurrence_for_repeated_text() {
        let content = "marker\nold\n\nmiddle\nmarker\nnew\n";
        assert_eq!(
            region(
                DetectionInput {
                    screen: content,
                    osc_title: "",
                    osc_progress: ""
                },
                "bottom_non_empty_lines(2)"
            ),
            "marker\nnew\n"
        );
    }

    #[test]
    fn top_non_empty_lines_uses_top_occurrence_for_repeated_text() {
        let content = "\nmarker\nold\n\nmiddle\nmarker\nnew\n";
        assert_eq!(
            region(
                DetectionInput {
                    screen: content,
                    osc_title: "",
                    osc_progress: ""
                },
                "top_non_empty_lines(2)"
            ),
            "\nmarker\nold\n"
        );
    }

    #[test]
    fn top_non_empty_lines_requires_a_canonical_positive_bounded_count() {
        let name = "top_non_empty_lines";
        assert!(validate_region_name(&format!("{name}(1)")).is_ok());
        assert!(validate_region_name(&format!("{name}({})", u16::MAX)).is_ok());
        for count in ["0", "01", "+1", "65536", "999999999999999999999999"] {
            assert!(
                validate_region_name(&format!("{name}({count})")).is_err(),
                "{name} accepted invalid count {count}"
            );
        }
    }
}
