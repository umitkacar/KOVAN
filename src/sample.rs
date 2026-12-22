//! Interactive local examples. Only the session owner handles focus and shutdown.
use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use unicode_width::UnicodeWidthChar;

const NIGHT: u8 = 233;
const SLATE: u8 = 235;
const HONEY: u8 = 221;
const PAPER: u8 = 255;
const MUTED: u8 = 249;
const RULE: u8 = 241;
const MINT: u8 = 121;
const BLUE: u8 = 117;
const LILAC: u8 = 183;

struct Story {
    name: &'static str,
    agent: &'static str,
    request: &'static str,
    steps: [(&'static str, &'static str, &'static str); 4],
}

const STORIES: [Story; 3] = [
    Story {
        name: "design-system",
        agent: "Claude",
        request: "Make the sidebar easy to read.",
        steps: [
            (
                "The full words fit in 32 columns.",
                "Keep full labels?",
                "Show the full status label",
            ),
            (
                "I am testing the compact layout.",
                "Checking three widths",
                "24 cols   32 cols   40 cols",
            ),
            (
                "Every state now has a text label.",
                "Preview ready",
                "Labels work without color.",
            ),
            (
                "The label preview is saved.",
                "Ready for a new request",
                "Next up   ·   Focus markers",
            ),
        ],
    },
    Story {
        name: "api-tests",
        agent: "Codex",
        request: "Check the retry rules for the API.",
        steps: [
            (
                "One case needs a policy decision.",
                "Retry a rate limit?",
                "Wait for Retry-After.",
            ),
            (
                "The first six cases passed.",
                "Running test 07 of 12",
                "GET /jobs   ·   429 response",
            ),
            (
                "All twelve cases passed.",
                "12 passed   ·   0 failed",
                "Retries respect Retry-After.",
            ),
            (
                "The test report is saved.",
                "Ready for a new request",
                "Next up   ·   Timeouts",
            ),
        ],
    },
    Story {
        name: "release-notes",
        agent: "Gemini",
        request: "Draft a short release summary.",
        steps: [
            (
                "Two items are ready to announce.",
                "Lead with live search?",
                "Focus on finding panes.",
            ),
            (
                "I am drafting the highlights.",
                "Writing section 2 of 3",
                "New shortcuts   ·   / and a",
            ),
            (
                "The release draft is ready.",
                "Find any pane with /",
                "Press a to jump to an alert.",
            ),
            (
                "The draft is saved for review.",
                "Ready for a new request",
                "Next up   ·   Upgrade tips",
            ),
        ],
    },
];

const STEPS: [(&str, &str, u8); 4] = [
    ("blocked", "YOUR DECISION", 215),
    ("working", "IN PROGRESS", BLUE),
    ("done", "RESULT", LILAC),
    ("idle", "STANDBY", MINT),
];

// Each line contains runs of the same style. Limit even extreme terminal sizes,
// and truncate at cell boundaries before writing anything to the terminal.
type Line = Vec<(String, u8, u8, bool)>;

fn span(line: &mut Line, text: &str, width: usize, fg: u8, bg: u8, bold: bool) {
    let mut left = width;
    let mut content = String::new();
    for c in text.chars() {
        let n = c.width().unwrap_or(0);
        if n > left {
            break;
        }
        if n > 0 {
            content.push(c);
            left -= n;
        }
    }
    content.push_str(&" ".repeat(left));
    line.push((content, fg, bg, bold));
}

fn canvas(index: usize, step: usize, cols: u16, rows: u16) -> Vec<Line> {
    let story = &STORIES[index];
    let (state, section, color) = STEPS[step];
    let lang = crate::i18n::Lang::from_env();
    let label = crate::i18n::pane_label(state, lang, usize::MAX)
        .map(str::to_owned)
        .unwrap_or_else(|| state.to_uppercase());
    let (reply, headline, detail) = story.steps[step];
    let w = usize::from(cols.clamp(1, 512));
    let h = usize::from(rows.clamp(1, 256));
    let mut lines = vec![Line::new(); h];
    let mut full = |y: usize, text: &str, fg: u8, bg: u8, bold: bool| {
        if y < h {
            span(&mut lines[y], text, w, fg, bg, bold);
        }
    };
    if w < 38 || h < 18 {
        let title = format!(" LOCAL DEMO  {}", story.name);
        full(0, &title, HONEY, SLATE, true);
        full(
            1,
            &format!(" {}  {}", story.agent, label),
            color,
            NIGHT,
            true,
        );
        full(2, &format!(" {headline}"), PAPER, SLATE, true);
        if h >= 5 {
            full(3, &format!(" {detail}"), MUTED, SLATE, false);
        }
        if h >= 8 {
            full(h - 4, " Enter  Cycle", HONEY, NIGHT, false);
            full(h - 3, " Tab    Sidebar ↔", HONEY, NIGHT, false);
            full(h - 2, " Ctrl-b d  Detach", MUTED, NIGHT, false);
            full(h - 1, " q  Close demo", MUTED, NIGHT, false);
        } else if h >= 4 {
            full(h - 1, " Enter  Tab  q", HONEY, NIGHT, false);
        }
    } else {
        let pad = 2.max(w.saturating_sub(66) / 2);
        let inner = w - 2 * pad;
        let left = |line: &mut Line| span(line, "", pad, MUTED, NIGHT, false);
        let right = |line: &mut Line| span(line, "", pad, MUTED, NIGHT, false);
        let title = &mut lines[0];
        span(title, "  ⬢  LOCAL DEMO", 17, HONEY, SLATE, true);
        let counter = if w >= 42 { 8 } else { 0 };
        span(title, story.name, w - 17 - counter, PAPER, SLATE, false);
        if counter > 0 {
            span(
                title,
                &format!("0{} / 03", index + 1),
                counter,
                MUTED,
                SLATE,
                false,
            );
        }

        let tall = h >= 22;
        let top = if tall { 2 } else { 1 };
        let agent = &mut lines[top];
        left(agent);
        let badge = (label.chars().count() + 2).max(10);
        span(agent, story.agent, inner - badge, PAPER, NIGHT, true);
        span(agent, &format!("● {label}"), badge, color, NIGHT, true);
        right(agent);
        let rule = &mut lines[top + 1];
        left(rule);
        span(rule, &"─".repeat(inner), inner, RULE, NIGHT, false);
        right(rule);

        let request = top + 2 + usize::from(tall) + (h.saturating_sub(24) / 5);
        let response = request + 2 + usize::from(tall);
        let card = response + 2 + usize::from(tall) + (h.saturating_sub(24) / 5);
        for (y, label, message, tint) in [
            (request, "YOU", story.request, HONEY),
            (response, &story.agent.to_uppercase(), reply, BLUE),
        ] {
            for (n, text, fg, bold) in [(y, label, tint, true), (y + 1, message, PAPER, false)] {
                let line = &mut lines[n];
                left(line);
                span(line, text, inner, fg, NIGHT, bold);
                right(line);
            }
        }

        let heading = format!("╭─ {section} ");
        let border = format!("{heading}{}╮", "─".repeat(inner - 5 - section.len()));
        let bottom = format!("╰{}╯", "─".repeat(inner - 2));
        let roomy = h >= 26;
        let gap = usize::from(roomy);
        let end = card + 3 + gap * 2;
        for (y, line) in lines.iter_mut().enumerate().take(end + 1).skip(card) {
            left(line);
            if y == card || y == end {
                span(
                    line,
                    if y == card { &border } else { &bottom },
                    inner,
                    color,
                    NIGHT,
                    false,
                );
            } else {
                span(line, "│ ", 2, color, SLATE, false);
                let primary = y == card + 1 + gap;
                let text = if primary {
                    headline
                } else if y == card + 2 + gap {
                    detail
                } else {
                    ""
                };
                span(
                    line,
                    text,
                    inner - 4,
                    if primary { PAPER } else { MUTED },
                    SLATE,
                    primary,
                );
                span(line, " │", 2, color, SLATE, false);
            }
            right(line);
        }

        if h >= 21 {
            let trail = &mut lines[h - 5];
            left(trail);
            for (i, (name, _, tint)) in STEPS.iter().enumerate() {
                let active = i == step;
                let label = if inner >= 42 {
                    format!("{} {name}", if active { "●" } else { "○" })
                } else {
                    name.to_string()
                };
                let n = inner * (i + 1) / 4 - inner * i / 4;
                span(
                    trail,
                    &label,
                    n,
                    if active { *tint } else { MUTED },
                    NIGHT,
                    active,
                );
            }
            right(trail);
        }

        for (i, (key, action, key2, action2)) in [
            ("Enter", "Cycle", "Tab", "Sidebar ↔"),
            ("Ctrl-b d", "Detach", "q", "Close demo"),
        ]
        .into_iter()
        .enumerate()
        {
            let line = &mut lines[h - 2 + i];
            let split = (inner / 2).max(17);
            span(line, "", pad, MUTED, SLATE, false);
            span(line, key, key.len() + 2, HONEY, SLATE, true);
            span(line, action, split - key.len() - 2, PAPER, SLATE, false);
            span(line, key2, key2.len() + 2, HONEY, SLATE, true);
            span(
                line,
                action2,
                inner - split - key2.len() - 2,
                PAPER,
                SLATE,
                false,
            );
            span(line, "", pad, MUTED, SLATE, false);
        }
    }
    for line in &mut lines {
        if line.is_empty() {
            span(line, "", w, MUTED, NIGHT, false);
        }
    }
    lines
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn draw(index: usize, step: usize) -> io::Result<()> {
    let (w, h) = terminal::size()?;
    let mut buf = Vec::new();
    for (y, line) in canvas(index, step, w, h).into_iter().enumerate() {
        queue!(buf, MoveTo(0, y as u16))?;
        for (text, fg, bg, bold) in line {
            let style = text.with(Color::AnsiValue(fg)).on(Color::AnsiValue(bg));
            queue!(buf, Print(if bold { style.bold() } else { style }))?;
        }
    }
    let mut out = io::stdout().lock();
    out.write_all(&buf)?;
    out.flush()
}

pub fn run(
    index: usize,
    mut report: impl FnMut(&str) -> io::Result<()>,
    mut focus_sidebar: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    if index >= STORIES.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown demo pane",
        ));
    }
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    execute!(io::stdout(), EnterAlternateScreen, Hide)?;
    let close = |result: io::Result<()>| match result {
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
        result => result,
    };
    let mut step = index;
    let mut next = Instant::now();
    draw(index, step)?;
    loop {
        if Instant::now() >= next {
            match report(STEPS[step].0) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(()),
                result => result?,
            }
            next = Instant::now() + Duration::from_secs(1);
        }
        if !event::poll(next.saturating_duration_since(Instant::now()))? {
            continue;
        }
        match event::read()? {
            Event::Resize(..) => draw(index, step)?,
            Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Enter => {
                    step = (step + 1) % STEPS.len();
                    draw(index, step)?;
                    next = Instant::now();
                }
                KeyCode::Tab => focus_sidebar()?,
                KeyCode::Char('q') => return close(report("exit-demo")),
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    return close(report("exit-demo"))
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    fn plain(lines: Vec<Line>) -> Vec<String> {
        lines
            .into_iter()
            .map(|line| line.into_iter().map(|(text, _, _, _)| text).collect())
            .collect()
    }

    #[test]
    fn initial_cards_and_controls_fit_the_smallest_standard_pane() {
        for (index, headline) in [
            "Keep full labels?",
            "Running test 07 of 12",
            "Find any pane with /",
        ]
        .iter()
        .enumerate()
        {
            let text = plain(canvas(index, index, 49, 23)).join("\n");
            for label in [
                "LOCAL DEMO",
                STORIES[index].agent,
                STORIES[index].name,
                headline,
                "Enter  Cycle",
                "Tab  Sidebar",
                "Ctrl-b d  Detach",
                "q  Close demo",
            ] {
                assert!(text.contains(label), "{label} missing in {text}");
            }
            let question = match crate::i18n::Lang::from_env() {
                crate::i18n::Lang::En => "NEEDS YOU",
                crate::i18n::Lang::Tr => "SİZİ BEKLİYOR",
            };
            assert!(text.contains([question, "WORKING", "DONE"][index]));
        }
    }

    #[test]
    fn each_row_fits_after_resizing() {
        for (cols, rows) in [
            (1, 1),
            (12, 4),
            (25, 20),
            (38, 18),
            (49, 23),
            (90, 31),
            (104, 47),
        ] {
            for index in 0..STORIES.len() {
                for step in 0..STEPS.len() {
                    let lines = plain(canvas(index, step, cols, rows));
                    assert_eq!(lines.len(), usize::from(rows));
                    for line in lines {
                        assert_eq!(line.width(), usize::from(cols), "{line:?}");
                    }
                }
            }
        }
    }
}
