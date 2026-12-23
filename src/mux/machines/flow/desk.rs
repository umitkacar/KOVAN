//! Read-only task monitor. Opening a thread never advances an inbox cursor.
use super::super::clean;
use crate::i18n::{fill, flow_state, Lang, Msg};
use crate::rail::fit;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode::*, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color::AnsiValue, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde_json::Value;
use std::io::{self, Write};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

const GOLD: u8 = 222;
const MUTED: u8 = 248;
const INK: u8 = 253;

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

/// Time to the next refresh: 2 s while reads succeed, then doubling per consecutive failure up
/// to 30 s.
fn refresh_delay(failures: u32) -> Duration {
    Duration::from_secs((2_u64 << failures.min(4)).min(30))
}

fn field(row: &Value, key: &str) -> String {
    clean(row[key].as_str().unwrap_or_default())
}

fn rows<'a>(data: &'a Value, key: &str) -> io::Result<&'a [Value]> {
    data[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| io::Error::other("invalid desk response"))
}

// Each segment is confined to its column even for wide characters.
fn cell(buf: &mut Vec<u8>, text: &str, w: usize, color: u8, selected: bool) -> io::Result<()> {
    let line = fit(text, w);
    let bg = if selected { 238 } else { 234 };
    queue!(buf, Print(line.with(AnsiValue(color)).on(AnsiValue(bg))))
}

fn recipient(job: &Value, lang: Lang) -> String {
    let name = field(job, "worker");
    if name.is_empty() {
        Msg::FlowNobody.text(lang).into()
    } else {
        name
    }
}

fn thread(job: &Value, width: usize, lang: Lang) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut push = |text: String| {
        let mut line = String::new();
        let mut n = 0;
        for c in text.chars() {
            let size = c.width().unwrap_or_default();
            if n + size > width && n > 0 {
                lines.push(std::mem::take(&mut line));
                n = 0;
            }
            line.push(c);
            n += size;
        }
        lines.push(line);
    };
    let info = |key| field(job, key);
    let mut state = flow_state(&super::state_word(job), false, lang);
    if job["review"] == super::NO_VERSION {
        state.push_str(Msg::FlowNoVersion.text(lang));
    }
    push(format!("{state}   {}", info("title")));
    if let Some(subject) = job["subject"].as_str() {
        push(fill(Msg::FlowVersion.text(lang), &[&clean(subject)]));
    }
    let (origin, worker) = (info("origin"), recipient(job, lang));
    let attempt = job["attempt"].as_u64().unwrap_or_default().to_string();
    push(fill(
        Msg::FlowRoute.text(lang),
        &[&origin, &worker, &attempt],
    ));
    if let Some(server) = job["pin"]["server"].as_u64() {
        push(fill(Msg::FlowServer.text(lang), &[&server.to_string()]));
    }
    for (i, e) in rows(job, "events")?.iter().enumerate() {
        super::check(e["seq"] == i + 1, "thread sequence gap")?;
        let sec = e["at_ms"].as_u64().unwrap_or_default() / 1000;
        let (hour, min, seq) = (sec / 3600 % 24, sec / 60 % 60, i + 1);
        let actor = field(e, "actor");
        let kind = field(e, "kind");
        push(format!("{seq}  {hour:02}:{min:02}Z  {actor} · {kind}"));
        if let Some(body) = e["body"].as_str().filter(|s| !s.is_empty()) {
            push(format!("   {}", clean(body)));
        }
    }
    if let Some(outcome) = job["outcome"].as_str().filter(|s| !s.is_empty()) {
        push(format!("{} · {}", clean(outcome), field(job, "evidence")));
    }
    Ok(lines)
}

fn item(row: &Value, worker: bool, lang: Lang) -> (String, u8) {
    let state = if row["stale"] == true {
        "stale".into()
    } else if row["enabled"] == false {
        "paused".into()
    } else if row["overdue"] == true {
        "overdue".into()
    } else {
        super::state_word(row)
    };
    let color = match state.as_str() {
        "stale" | "overdue" | "uncertain" | "needs_input" | "blocked" => 210,
        "verified" | "idle" if !worker || row["eligible"] == true => 114,
        "running" | "working" => 110,
        _ => INK,
    };
    let label = flow_state(&state, worker, lang);
    let label = if worker {
        let mail = row["unread"].as_u64().unwrap_or_default();
        let mark = if row["eligible"] == true { "+" } else { " " };
        let name = field(row, "name");
        let skill = field(row, "skill");
        let server = row["server"]
            .as_u64()
            .map_or_else(|| "?".into(), |n| n.to_string());
        format!("{mark}{mail:>2} {label:<8} {name}@{server} · {skill}")
    } else {
        let id = field(row, "id");
        let owner = recipient(row, lang);
        let title = field(row, "title");
        format!("{label:<11} {id}  {owner}  {title}")
    };
    (label, color)
}

/// The bottom line. With no room for a list row (three rows or fewer) the lists show
/// only their headings and Enter does nothing, so the line asks for a taller terminal (#67).
fn key_hint(focus: usize, no_jobs: bool, page: usize, lang: Lang) -> &'static str {
    match focus {
        0 | 1 if page < 2 => Msg::FlowSmall,
        0 => Msg::FlowWorkerKeys,
        1 if no_jobs => Msg::FlowNoTaskKeys,
        1 => Msg::FlowTaskKeys,
        _ => Msg::FlowThreadKeys,
    }
    .text(lang)
}

fn empty_hint(column: usize, row: usize, lang: Lang) -> &'static str {
    match (column, row) {
        // The command lines are typed as they stand, in every language.
        (0 | 1, 2) => return "kovan flow PROJECT",
        (0, 3) => return "  enroll NAME SKILL %PANE",
        (1, 3) => return "  submit ID FROM SKILL TITLE",
        (0, 1) => Msg::FlowEnroll,
        (0, 5) => Msg::FlowSameServer,
        (1, 1) => Msg::FlowStart,
        (1, 5) => Msg::FlowApart,
        (1, 6) => Msg::FlowSeparate,
        (1, 7) => Msg::FlowHandoffs,
        _ => return "",
    }
    .text(lang)
}

pub(super) fn run(
    project: &str,
    mut request: impl FnMut(&[&str]) -> io::Result<Value>,
) -> io::Result<()> {
    super::session_name(project)?;
    let lang = Lang::from_env();
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    let mut out = io::stdout().lock();
    execute!(out, EnterAlternateScreen, Hide)?;
    let mut data = Value::Null;
    let mut next = Instant::now();
    let mut job: Option<String> = None;
    // The view whose data is on screen, the count of failed reads in a row and the last error.
    let mut shown: Option<String> = None;
    let mut failures = 0_u32;
    let mut stale: Option<String> = None;
    let mut column = 1;
    let mut cursor = [0_usize; 3];
    let mut last = Vec::new();
    loop {
        if Instant::now() >= next {
            let reply = match &job {
                Some(id) => request(&["show", id]),
                None => request(&["status"]),
            };
            match reply {
                Ok(reply) => {
                    // Identity checks stay fatal: a different thread or project is not a glitch.
                    if let Some(id) = &job {
                        super::check(reply["id"] == *id, "thread identity changed")?;
                    }
                    super::check(reply["project"] == project, "project changed")?;
                    data = reply;
                    shown.clone_from(&job);
                    failures = 0;
                    stale = None;
                }
                // The first read may still fail out; later ones keep the last good view (#35).
                Err(e) if data.is_null() => return Err(e),
                Err(e) => {
                    failures = failures.saturating_add(1);
                    // Keep asking for the view the user chose; the screen keeps the last good one.
                    stale = Some(clean(&e.to_string()));
                }
            }
            next = Instant::now() + refresh_delay(failures);
        }
        let (cols, h) = terminal::size()?;
        let width = usize::from(cols.saturating_sub(1)).max(1);
        let height = usize::from(h.max(1));
        let page = height.saturating_sub(2);
        let mut frame = Vec::new();
        let mut jobs: &[Value] = &[];
        let limit;
        let mut heading = format!(" KOVAN / {project}");
        // Draw what the data holds (`shown`); `job` is the view requested from the next read.
        let detail = shown.is_some();
        let focus = if detail { 2 } else { column };
        let mut pos = cursor[focus];
        if let Some(id) = &shown {
            let lines = thread(&data, width, lang)?;
            limit = lines.len().saturating_sub(page.max(1));
            pos = pos.min(limit);
            heading = fill(Msg::FlowThread.text(lang), &[id, project]);
            for i in 0..page {
                queue!(frame, MoveTo(0, (i + 1) as u16))?;
                let line = lines.get(pos + i).map_or("", String::as_str);
                cell(&mut frame, line, width, INK, false)?;
            }
        } else {
            let workers = rows(&data, "workers")?;
            jobs = rows(&data, "jobs")?;
            let lists = [workers, jobs];
            limit = lists[column].len().saturating_sub(1);
            pos = pos.min(limit);
            let unread: u64 = workers
                .iter()
                .map(|w| w["unread"].as_u64().unwrap_or_default())
                .fold(0, u64::saturating_add);
            heading.push_str(&fill(Msg::FlowUnread.text(lang), &[&unread.to_string()]));
            let left = match (width, column) {
                (75.., _) => (width / 3).clamp(32, 45),
                (_, 0) => width,
                _ => 0,
            };
            for i in 0..page {
                queue!(frame, MoveTo(0, (i + 1) as u16))?;
                for (c, w) in [left, width - left].into_iter().enumerate() {
                    if w == 0 {
                        continue;
                    }
                    let list = lists[c];
                    if i == 0 {
                        let (name, suffix) = if c == 0 {
                            (Msg::FlowWorkers, Msg::FlowMail.text(lang))
                        } else {
                            (Msg::FlowTasks, "")
                        };
                        let name = name.text(lang);
                        let text = format!(" {name}  {}{suffix}", list.len());
                        let color = if c == column { GOLD } else { MUTED };
                        cell(&mut frame, &text, w, color, true)?;
                        continue;
                    }
                    let selected = cursor[c].min(list.len().saturating_sub(1));
                    let index = selected.saturating_add(2).saturating_sub(page) + i - 1;
                    let picked = index == selected && c == column && !list.is_empty();
                    let (text, color) = match list.get(index) {
                        Some(row) => item(row, c == 0, lang),
                        None if list.is_empty() => (empty_hint(c, i, lang).into(), MUTED),
                        _ => (String::new(), MUTED),
                    };
                    let mark = if picked { "▌" } else { " " };
                    cell(&mut frame, &format!("{mark}{text}"), w, color, picked)?;
                }
            }
        }
        if let Some(error) = &stale {
            // First, so a narrow terminal cannot clip the warning away.
            heading = fill(Msg::FlowStale.text(lang), &[error, &heading]);
        }
        queue!(frame, MoveTo(0, 0))?;
        cell(&mut frame, &heading, width, GOLD, false)?;
        if height > 1 {
            let keys = key_hint(focus, jobs.is_empty(), page, lang);
            queue!(frame, MoveTo(0, (height - 1) as u16))?;
            cell(&mut frame, keys, width, MUTED, false)?;
        }
        if frame != last {
            out.write_all(&frame)?;
            out.flush()?;
            last = frame;
        }
        cursor[focus] = pos;
        if !event::poll(next.saturating_duration_since(Instant::now()))? {
            continue;
        }
        match event::read()? {
            Event::Resize(..) => last.clear(),
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                Char('q') => return Ok(()),
                Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                Up | Char('k') => cursor[focus] = pos.saturating_sub(1),
                Down | Char('j') => cursor[focus] = (pos + 1).min(limit),
                PageUp => cursor[focus] = pos.saturating_sub(page.saturating_sub(1).max(1)),
                PageDown => cursor[focus] = (pos + page.saturating_sub(1).max(1)).min(limit),
                Home => cursor[focus] = 0,
                End => cursor[focus] = limit,
                Tab if !detail && k.kind == KeyEventKind::Press => column = 1 - column,
                Enter if focus == 1 && page > 1 && !jobs.is_empty() => {
                    let id = field(&jobs[pos], "id");
                    super::session_name(&id)?;
                    job = Some(id);
                    cursor[2] = 0;
                    next = Instant::now();
                }
                Esc if detail || job.is_some() => {
                    job = None;
                    next = Instant::now();
                }
                Char('r') => next = Instant::now(),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refresh_backs_off_to_thirty_seconds() {
        let secs: Vec<_> = (0..8).map(|f| refresh_delay(f).as_secs()).collect();
        assert_eq!(secs, [2, 4, 8, 16, 30, 30, 30, 30]);
        assert_eq!(refresh_delay(u32::MAX).as_secs(), 30);
    }

    #[test]
    fn a_three_row_desk_asks_for_room_instead_of_offering_enter() {
        // #67: at three rows (page 1) no task row is drawn and Enter is ignored.
        let hint = |focus, page| key_hint(focus, false, page, Lang::En);
        assert!(!hint(1, 1).contains("Enter"));
        assert!(hint(1, 1).contains("Enlarge"));
        assert!(hint(0, 1).contains("Enlarge"));
        assert!(hint(1, 2).contains("Enter Open"));
        assert!(hint(2, 1).contains("Esc Back"));
        assert!(!key_hint(1, false, 1, Lang::Tr).contains("Enter"));
    }

    #[test]
    fn empty_flow_offers_distinct_actions() {
        for lang in [Lang::En, Lang::Tr] {
            assert!(empty_hint(0, 3, lang).contains("enroll"));
            assert!(empty_hint(1, 3, lang).contains("submit"));
            assert!(empty_hint(1, 7, lang).contains("inbox"));
        }
    }

    #[test]
    fn the_turkish_view_leaves_no_english_word() {
        let job = json!({"id":"a7","title":"Kart","origin":"ali","worker":"","state":"waiting","review":super::super::NO_VERSION,
            "subject":"9f","attempt":2,"events":[],"pin":{"server":419}});
        let all = |lang| {
            let mut text = thread(&job, 90, lang).unwrap();
            text.push(item(&job, false, lang).0);
            for state in ["idle", "working", "blocked", "unknown", "stale"] {
                let row = json!({"server":419,"name":"ali","skill":"kart","state":state,"stale":state == "stale"});
                text.push(item(&row, true, lang).0);
            }
            for page in [1, 9] {
                for (focus, none) in [(0, false), (1, false), (1, true), (2, false)] {
                    text.push(key_hint(focus, none, page, lang).into());
                }
            }
            for (column, row) in [(0, 1), (0, 5), (1, 1), (1, 5), (1, 6), (1, 7)] {
                text.push(empty_hint(column, row, lang).into());
            }
            for key in [
                Msg::FlowWorkers,
                Msg::FlowTasks,
                Msg::FlowMail,
                Msg::FlowUnread,
                Msg::FlowThread,
                Msg::FlowStale,
            ] {
                text.push(key.text(lang).into());
            }
            text.join("\n")
        };
        let left = crate::i18n::untranslated(
            &all(Lang::En),
            &all(Lang::Tr),
            &["Kart", "kart", "ali", "Flow", "inbox"],
        );
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn waiting_and_assigned_recipients_are_explicit() {
        let mut job = json!({"worker":"","state":"waiting","events":[],"pin":null});
        assert!(item(&job, false, Lang::En).0.contains("Unassigned"));
        assert!(thread(&job, 80, Lang::En).unwrap()[1].contains("To Unassigned"));
        job["worker"] = json!("alice");
        job["pin"] = json!({"server":419});
        let lines = thread(&job, 80, Lang::En).unwrap();
        assert!(lines[1].contains("To alice"));
        assert!(lines[2].contains("PID 419"));
        assert!(item(
            &json!({"server":419,"name":"alice","stale":true}),
            true,
            Lang::En
        )
        .0
        .contains("alice@419"));
    }
}
