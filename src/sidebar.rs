//! Local, read-only pane list. Only a click, Enter or Tab requests focus.
use crate::i18n::{self, Lang, Msg};
use crate::rail::fit;
use crate::zoom;
use std::io::{self, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use unicode_width::UnicodeWidthChar;

const NIGHT: u8 = 234;
const SLATE: u8 = 235;
const SELECTED: u8 = 236;
const INK: u8 = 252;
const MUTED: u8 = 248;
const GOLD: u8 = 222;
const CORAL: u8 = 210;
const BLUE: u8 = 110;

pub struct Row {
    pub id: String,
    pub name: String,
    pub agent: Option<String>,
    pub window: String,
    pub state: String,
    pub detail: String,
    pub active: bool,
}

fn alert(state: &str) -> bool {
    matches!(state, "blocked" | "down")
}

fn unread_candidate(state: &str, active: bool, has_agent: bool) -> bool {
    !active && has_agent && matches!(state, "idle" | "done")
}

fn newly_unseen(state: &str, previous: Option<&str>) -> bool {
    (previous == Some("working") && state == "idle")
        || (state == "done" && previous != Some("done"))
}

/// A one-shot reader has the same history as a newly opened sidebar.
pub(crate) fn snapshot_attention(state: &str, active: bool, has_agent: bool) -> bool {
    alert(state) || (unread_candidate(state, active, has_agent) && newly_unseen(state, None))
}

impl Row {
    fn badge(&self) -> (&'static str, u8) {
        match self.state.as_str() {
            "working" => ("WORKING", BLUE),
            "background" => ("BG", 183),
            "waiting" => ("WAIT", GOLD),
            "blocked" => ("BLOCKED", 222),
            "idle" => ("IDLE", 114),
            "done" => ("DONE", 146),
            "down" => ("DOWN", CORAL),
            "unknown" if self.agent.is_none() => ("SHELL", 247),
            _ => ("UNKNOWN", 249),
        }
    }

    fn shown(&self) -> &str {
        if self.state == "unknown" && self.agent.is_none() {
            return "shell";
        }
        i18n::shown(&self.state, i18n::is_permission(&self.state, &self.detail))
    }

    fn attention(&self) -> bool {
        alert(&self.state)
    }

    fn matches(&self, needle: &str, status_needle: &str, lang: Lang, unseen: bool) -> bool {
        // Match the visible label as well as the original state and badge.
        // Fold dotless i only for display words, never for a user's pane name.
        let status_matches = |code: &str| {
            [true, false].into_iter().any(|roomy| {
                i18n::state(code, roomy)
                    .is_some_and(|word| i18n::search_text(word.text(lang)).contains(status_needle))
            })
        };
        needle.is_empty()
            || [
                &self.name[..],
                &self.window,
                &self.id,
                self.agent.as_deref().unwrap_or_default(),
                self.badge().0,
                &self.state,
            ]
            .iter()
            .any(|s| crate::i18n::search_text(s).contains(needle))
            || status_matches(self.shown())
            || (unseen && ("unread".contains(needle) || status_matches("unread")))
    }
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

#[derive(Clone, Copy)]
struct Layout {
    width: usize,
    height: usize,
    first: usize,
    page: usize,
}

impl Layout {
    fn new(cols: u16, lines: u16) -> Self {
        let width = usize::from(cols.max(1));
        let height = usize::from(lines.max(1));
        // Short panes give all space to agents. Otherwise reserve a quiet
        // upper section for windows and use one line for controls.
        let first = match height {
            1 => 0,
            2..=5 => 1,
            _ => (height * 2 / 5).max(3),
        };
        let bottom = usize::from(height >= 3);
        Self {
            width,
            height,
            first,
            page: height - first - bottom,
        }
    }
}

#[derive(Default)]
struct List {
    lang: Lang,
    rows: Vec<Row>,
    // Held only to detect transitions across read failures, never displayed.
    history: Vec<Row>,
    visible: Vec<usize>,
    selected: usize,
    top: usize,
    error: Option<String>,
    resume_id: Option<String>,
    // Remember the last observed focus only to keep the selection aligned.
    last_active: Option<String>,
    // A key reaches this process only while its own pane holds the focus.
    // Its arrival time dates that proof against the scans that follow.
    keyed: Option<Instant>,
    zoom_hint: bool,
    query: String,
    editing: bool,
    help: bool,
    needs_you: bool,
    // This is a view-local review queue. Read-only list requests never acknowledge it.
    unseen: std::collections::HashSet<String>,
}

enum Action {
    Redraw,
    Quit,
    Focus,
    Previous,
    Refresh,
}

impl List {
    fn current(&self) -> Option<&Row> {
        self.visible.get(self.selected).map(|&i| &self.rows[i])
    }

    fn read_error(&mut self, message: String) {
        if let Some(old) = self.current() {
            self.resume_id = Some(old.id.clone());
        }
        if !self.rows.is_empty() {
            self.history = std::mem::take(&mut self.rows);
        }
        self.last_active = None;
        self.visible.clear();
        self.selected = 0;
        self.error = Some(message);
    }

    // `started` is when the scan that produced `rows` began.
    fn scanned(&mut self, started: Instant, rows: Vec<Row>) {
        // A scan begun after the last key reads the focus after the sidebar
        // held it. An active pane in it is a focus change, even back to the
        // same pane and even if no scan saw the sidebar focused (#45).
        // A scan begun before that key is stale and leaves the navigation alone.
        if self.keyed.is_some_and(|at| started > at) {
            self.keyed = None;
            self.last_active = None;
        }
        self.replace(rows);
    }

    fn replace(&mut self, rows: Vec<Row>) {
        self.error = None;
        let prior = if self.rows.is_empty() {
            &self.history
        } else {
            &self.rows
        };
        if let Some(row) = self.current() {
            self.resume_id = Some(row.id.clone());
        }
        // Follow a real focus change, without undoing manual navigation
        // when the next background snapshot still shows the same pane.
        if let Some(active) = rows.iter().find(|r| r.active) {
            if self.last_active.as_ref() != Some(&active.id)
                && !self.editing
                && !self.needs_you
                && self.query.is_empty()
            {
                self.resume_id = Some(active.id.clone());
            }
            self.last_active = Some(active.id.clone());
        } else {
            // No pane is marked while the sidebar itself holds the focus.
            // Leaving it is a focus change, even back to the same pane (#45).
            self.last_active = None;
        }
        self.unseen.retain(|id| {
            rows.iter().any(|r| {
                &r.id == id
                    && unread_candidate(&r.state, r.active, r.agent.is_some())
                    && prior
                        .iter()
                        .any(|old| &old.id == id && old.agent == r.agent)
            })
        });
        for row in &rows {
            if !unread_candidate(&row.state, row.active, row.agent.is_some()) {
                continue;
            }
            let previous = prior
                .iter()
                .find(|old| old.id == row.id && old.agent == row.agent)
                .map(|old| old.state.as_str());
            if newly_unseen(&row.state, previous) {
                self.unseen.insert(row.id.clone());
            }
        }
        self.history.clear();
        self.rows = rows;
        self.filter();
    }

    fn filter(&mut self) {
        let needle = crate::i18n::search_text(&self.query);
        let status_needle = needle.replace('ı', "i");
        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let unseen = self.unseen.contains(&row.id);
                ((!self.needs_you || row.attention() || unseen)
                    && row.matches(&needle, &status_needle, self.lang, unseen))
                .then_some(i)
            })
            .collect();
        let pos =
            |pred: &dyn Fn(&Row) -> bool| self.visible.iter().position(|&i| pred(&self.rows[i]));
        self.selected = self
            .resume_id
            .as_ref()
            .and_then(|id| pos(&|r| r.id == *id))
            .or_else(|| pos(&Row::attention))
            .or_else(|| pos(&|r| r.active))
            .unwrap_or(0);
        if !self.visible.is_empty() {
            self.resume_id = None;
        }
    }

    fn attention(&mut self) {
        let n = self.visible.len();
        for offset in 1..=n {
            let index = (self.selected + offset) % n;
            let row = &self.rows[self.visible[index]];
            if row.attention() || self.unseen.contains(&row.id) {
                self.selected = index;
                return;
            }
        }
    }

    fn key(&mut self, k: KeyEvent, page: usize) -> Action {
        use KeyCode::*;
        self.keyed = Some(Instant::now());
        if k.code == Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        if k.kind == KeyEventKind::Repeat && matches!(k.code, Enter | Esc | Tab) {
            return Action::Redraw;
        }
        if self.help {
            match k.code {
                Char('q') => return Action::Quit,
                Esc | Char('?') | Enter => self.help = false,
                _ => {}
            }
            return Action::Redraw;
        }
        // A failed focus can temporarily cover the only available row.
        // Dismiss it before accepting another focus attempt.
        if !self.rows.is_empty() && self.error.take().is_some() && matches!(k.code, Enter | Tab) {
            return Action::Redraw;
        }
        if k.code == Tab {
            return Action::Previous;
        }
        if self.editing || (k.code == Esc && !self.query.is_empty()) {
            if let Some(row) = self.current() {
                self.resume_id = Some(row.id.clone());
            }
            match k.code {
                Esc => {
                    self.query.clear();
                    self.editing = false;
                }
                Enter => {
                    if self.current().is_some() {
                        self.editing = false;
                        return Action::Focus;
                    }
                    return Action::Redraw;
                }
                Backspace => {
                    self.query.pop();
                }
                Char(c) if !c.is_control() && self.query.len() < 128 => self.query.push(c),
                _ => {}
            }
            self.filter();
            if !matches!(k.code, Up | Down) {
                return Action::Redraw;
            }
        }
        let end = self.visible.len().saturating_sub(1);
        match k.code {
            Char('q') | Esc if !self.needs_you || k.code == Char('q') => return Action::Quit,
            Up | Char('k') => self.selected = self.selected.saturating_sub(1),
            Down | Char('j') => self.selected = (self.selected + 1).min(end),
            Home => self.selected = 0,
            End => self.selected = end,
            PageUp => self.selected = self.selected.saturating_sub(page),
            PageDown => self.selected = (self.selected + page).min(end),
            Char('n') => {
                self.needs_you = !self.needs_you;
                self.filter();
                self.selected = 0;
                self.top = 0;
            }
            Esc if self.needs_you => {
                self.needs_you = false;
                self.filter();
            }
            Char('a') => self.attention(),
            Char('/') => self.editing = true,
            Char('?') => self.help = true,
            Enter if self.current().is_some() => return Action::Focus,
            Char('r') => return Action::Refresh,
            _ => {}
        }
        Action::Redraw
    }

    // Window labels start with the tmux window index. A click chooses the
    // active pane in that window, then the selected pane or the first match.
    fn window_rows(&self, l: Layout) -> Vec<usize> {
        let capacity = l.first.saturating_sub(2);
        if capacity == 0 {
            return Vec::new();
        }
        let mut windows = Vec::<usize>::new();
        let mut positions = std::collections::HashMap::new();
        let mut selected = 0;
        for (pos, &i) in self.visible.iter().enumerate() {
            let row = &self.rows[i];
            let slot = *positions.entry(&row.window).or_insert_with(|| {
                windows.push(pos);
                windows.len() - 1
            });
            let active = self.rows[self.visible[windows[slot]]].active;
            if row.active || (pos == self.selected && !active) {
                windows[slot] = pos;
            }
            if pos == self.selected {
                selected = slot;
            }
        }
        let top = (selected + 1).saturating_sub(capacity);
        windows.into_iter().skip(top).take(capacity).collect()
    }

    fn mouse(&mut self, kind: MouseEventKind, y: usize, l: Layout) -> Action {
        if self.help {
            return Action::Redraw;
        }
        match kind {
            MouseEventKind::ScrollUp => self.selected = self.selected.saturating_sub(1),
            MouseEventKind::ScrollDown => {
                self.selected = (self.selected + 1).min(self.visible.len().saturating_sub(1))
            }
            MouseEventKind::Down(MouseButton::Left) if y > 0 && y < l.first.saturating_sub(1) => {
                if let Some(&pos) = self.window_rows(l).get(y - 1) {
                    self.selected = pos;
                    return Action::Focus;
                }
            }
            MouseEventKind::Down(MouseButton::Left) if (l.first..l.first + l.page).contains(&y) => {
                let index = self.top + y - l.first;
                if (l.height < 7 && self.error.is_some() && index == self.selected)
                    || (self.editing && l.first == 0)
                {
                    return Action::Redraw;
                }
                if index < self.visible.len() {
                    self.selected = index;
                    return Action::Focus;
                }
            }
            _ => {}
        }
        if !self.rows.is_empty() {
            self.error = None;
        }
        Action::Redraw
    }

    fn draw(&mut self, out: &mut Vec<u8>, l: Layout) -> io::Result<()> {
        let Layout {
            width: w,
            height: h,
            first,
            page,
        } = l;
        let count = self.visible.len();
        self.top = self
            .top
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(page))
            .min(count.saturating_sub(page));
        let current = self.current();
        let windows = self.window_rows(l);
        let search = self.editing || !self.query.is_empty();
        let help = self.help.then(|| help_rows(self.lang));
        for y in 0..h {
            queue!(out, MoveTo(0, y as u16))?;
            let mut left = w;
            // A row always fills exactly its available cells. No terminal clears during refresh.
            let mut put = |text: &str, n: usize, fg: u8, bg: u8, bold: bool| -> io::Result<()> {
                let n = n.min(left);
                if n == 0 {
                    return Ok(());
                }
                left -= n;
                let segment = fit(text, n)
                    .with(Color::AnsiValue(fg))
                    .on(Color::AnsiValue(bg));
                queue!(out, Print(if bold { segment.bold() } else { segment }))
            };
            if let Some(help) = &help {
                let (key, label) = help.get(y).copied().unwrap_or_default();
                let bg = if y == 0 { SLATE } else { NIGHT };
                if y == help.len() + 1 && current.is_some() {
                    let rule = current.map_or("", |r| &r.detail);
                    put(&format!(" {}", rule.replace('_', " ")), w, MUTED, bg, false)?;
                } else {
                    put(key, 10, GOLD, bg, true)?;
                    put(label, w, INK, bg, false)?;
                }
            } else if let Some(error) = self
                .error
                .as_ref()
                .filter(|_| y + 1 == h && !self.rows.is_empty())
            {
                put(error, w, CORAL, SLATE, true)?;
            } else if search && (first > 0 || self.editing) && y == first.saturating_sub(1) {
                put(" / ", 3, GOLD, SELECTED, true)?;
                let budget = w.saturating_sub(4);
                let mut tail = 0;
                let mut offset = self.query.len();
                for (index, ch) in self.query.char_indices().rev() {
                    tail += ch.width().unwrap_or(0);
                    if tail > budget {
                        break;
                    }
                    offset = index;
                }
                let cursor = if self.editing { "▏" } else { "" };
                put(
                    &format!("{}{cursor}", &self.query[offset..]),
                    w,
                    INK,
                    SELECTED,
                    false,
                )?;
            } else if y == 0 && first >= 3 {
                if w >= 25 && zoom::available() {
                    let room = w - zoom::WIDTH;
                    let title = if room < 11 {
                        Msg::WindowsShort
                    } else {
                        Msg::Windows
                    };
                    put(title.text(self.lang), room, MUTED, NIGHT, true)?;
                    put(
                        i18n::zoom_buttons(self.lang),
                        zoom::WIDTH,
                        GOLD,
                        SLATE,
                        true,
                    )?;
                } else {
                    let windows = Msg::Windows.text(self.lang);
                    put(windows, windows.chars().count() + 2, MUTED, NIGHT, true)?;
                    put(&"─".repeat(w), w, 238, NIGHT, false)?;
                }
            } else if y + 1 < first {
                if let Some(&position) = windows.get(y - 1) {
                    let row = &self.rows[self.visible[position]];
                    let selected = current.is_some_and(|r| r.window == row.window);
                    let bg = if selected { SLATE } else { NIGHT };
                    put(if row.active { " ▸ " } else { "   " }, 3, BLUE, bg, true)?;
                    put(
                        &row.window,
                        w,
                        if selected { GOLD } else { MUTED },
                        bg,
                        selected,
                    )?;
                } else {
                    put("", w, MUTED, NIGHT, false)?;
                }
            } else if y < first {
                let heading = if self.needs_you {
                    Msg::Attention.text(self.lang)
                } else {
                    Msg::Agents.text(self.lang)
                };
                put(
                    heading,
                    heading.chars().count() + 2,
                    if self.needs_you { GOLD } else { MUTED },
                    NIGHT,
                    true,
                )?;
                if w >= heading.chars().count() + 16 {
                    put(Msg::Pick.text(self.lang), 7, GOLD, NIGHT, false)?;
                    put(Msg::Focus.text(self.lang), w, BLUE, NIGHT, false)?;
                } else {
                    put(&"─".repeat(w), w, 238, NIGHT, false)?;
                }
            } else if y < first + page {
                let i = self.top + y - first;
                if let Some(&r) = self.visible.get(i) {
                    let row = &self.rows[r];
                    let cells = if w < 14 {
                        3
                    } else {
                        w.saturating_sub(10).max(7)
                    };
                    let (label, color) = if self.unseen.contains(&row.id) {
                        (
                            i18n::panel_label("unread", self.lang, cells).unwrap_or("UNREAD"),
                            182,
                        )
                    } else {
                        let (raw, color) = row.badge();
                        (
                            i18n::panel_label(row.shown(), self.lang, cells).unwrap_or(raw),
                            color,
                        )
                    };
                    let selected = i == self.selected;
                    let bg = if selected { SELECTED } else { NIGHT };
                    let mark = if selected { "▌" } else { " " };
                    let active = if row.active { "▸" } else { " " };
                    put(mark, 1, GOLD, bg, true)?;
                    if w < 14 {
                        put(label, 3, color, bg, true)?;
                        put(" ", 1, color, bg, true)?;
                        put(&row.name, w, INK, bg, selected)?;
                    } else {
                        put(active, 1, BLUE, bg, true)?;
                        let status = label.chars().count().max(7);
                        put(
                            &row.name,
                            w - status - 4,
                            if selected { GOLD } else { INK },
                            bg,
                            selected,
                        )?;
                        put(&format!(" {label:>status$} "), status + 2, color, bg, false)?;
                    }
                } else if count == 0 && y == first {
                    let msg = if let Some(e) = &self.error {
                        e
                    } else if search {
                        Msg::NoMatches.text(self.lang)
                    } else if self.needs_you {
                        Msg::CaughtUp.text(self.lang)
                    } else {
                        Msg::EmptyList.text(self.lang)
                    };
                    put(
                        msg,
                        w,
                        if self.error.is_some() { CORAL } else { MUTED },
                        NIGHT,
                        false,
                    )?;
                } else {
                    put("", w, MUTED, NIGHT, false)?;
                }
            } else {
                let unsaved = UNSAVED.load(Ordering::Relaxed);
                let hint = if self.zoom_hint {
                    Msg::SidebarZoom.text(self.lang)
                } else if self.editing {
                    Msg::SidebarFind.text(self.lang)
                } else if unsaved {
                    Msg::SidebarUnsaved.text(self.lang)
                } else if w < 25 {
                    Msg::SidebarKeys.text(self.lang)
                } else {
                    Msg::SidebarFull.text(self.lang)
                };
                let color = if unsaved { CORAL } else { MUTED };
                put(hint, w, color, SLATE, unsaved)?;
            }
        }
        Ok(())
    }
}

fn help_rows(lang: Lang) -> [(&'static str, &'static str); 17] {
    [
        (" ⬢ KOVAN", Msg::KeysTitle.text(lang)),
        (" j/k  ↑↓", Msg::SelectPane.text(lang)),
        (" Enter", Msg::FocusPane.text(lang)),
        (" /", Msg::Search.text(lang)),
        (" Esc", Msg::ClearFilter.text(lang)),
        (" n", Msg::ShowWaiting.text(lang)),
        (" a", Msg::NextAlert.text(lang)),
        (" PgUp/Dn", Msg::PageMove.text(lang)),
        (" Home/End", Msg::FirstLast.text(lang)),
        (" r", Msg::RefreshNow.text(lang)),
        (Msg::Click.text(lang), Msg::FocusPane.text(lang)),
        (Msg::Scroll.text(lang), Msg::SelectPane.text(lang)),
        (" ▌", Msg::Cursor.text(lang)),
        (" ▸", Msg::FocusedPane.text(lang)),
        (" Tab", Msg::PreviousPane.text(lang)),
        (" + - =", Msg::ZoomReset.text(lang)),
        (" q", Msg::QuitSidebar.text(lang)),
    ]
}

enum Update {
    Input(Event),
    Rows(Instant, io::Result<Vec<Row>>),
}

// Only one thread reads crossterm. A timeout bounds cancellation, not
// keystroke latency: the OS wakes poll immediately when input arrives.
fn read_input() -> io::Result<Option<Event>> {
    if !event::poll(Duration::from_millis(100))? {
        return Ok(None);
    }
    Ok(Some(event::read()?))
}

fn useful(input: &Event) -> bool {
    match input {
        Event::Resize(..) => true,
        Event::Key(k) => k.kind != KeyEventKind::Release,
        Event::Mouse(m) => matches!(
            m.kind,
            MouseEventKind::ScrollUp
                | MouseEventKind::ScrollDown
                | MouseEventKind::Down(MouseButton::Left)
        ),
        _ => false,
    }
}

struct Updates {
    events: Option<mpsc::Receiver<io::Result<Update>>>,
    wake: mpsc::SyncSender<()>,
    stop: Arc<AtomicBool>,
    input: Option<thread::JoinHandle<()>>,
    scan: Option<thread::JoinHandle<()>>,
    finished: mpsc::Receiver<()>,
}

impl Updates {
    fn start(
        mut refresh: impl FnMut() -> io::Result<Vec<Row>> + Send + 'static,
        mut read: impl FnMut() -> io::Result<Option<Event>> + Send + 'static,
    ) -> io::Result<Self> {
        // A bounded FIFO applies backpressure to input without losing keys.
        // Ignore pointer motion before enqueueing to avoid starving scans.
        let (send, events) = mpsc::sync_channel(2);
        let (wake, requests) = mpsc::sync_channel(1);
        let (done, finished) = mpsc::sync_channel(1);
        let mut updates = Self {
            events: Some(events),
            wake,
            stop: Arc::new(AtomicBool::new(false)),
            input: None,
            scan: None,
            finished,
        };
        let stop = updates.stop.clone();
        let keys = send.clone();
        updates.input = Some(thread::Builder::new().name("sidebar-input".into()).spawn(
            move || {
                while !stop.load(Ordering::Acquire) {
                    match read() {
                        Ok(Some(input)) if useful(&input) => {
                            if keys.send(Ok(Update::Input(input))).is_err() {
                                break;
                            }
                        }
                        Ok(_) => {}
                        Err(e) => {
                            let _ = keys.send(Err(e));
                            break;
                        }
                    }
                }
            },
        )?);
        let stop = updates.stop.clone();
        updates.scan = Some(thread::Builder::new().name("sidebar-scan".into()).spawn(
            move || {
                while !stop.load(Ordering::Acquire) {
                    let start = Instant::now();
                    if send.send(Ok(Update::Rows(start, refresh()))).is_err() {
                        break;
                    }
                    if let Err(mpsc::RecvTimeoutError::Disconnected) =
                        requests.recv_timeout(Duration::from_millis(300))
                    {
                        break;
                    }
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    // Preserve the 20 scans/s ceiling even under continuous hints.
                    thread::sleep(Duration::from_millis(50).saturating_sub(start.elapsed()));
                    let _ = requests.try_recv();
                }
                let _ = done.send(());
            },
        )?);
        Ok(updates)
    }

    fn next(&self) -> io::Result<Update> {
        // The timeout is only a worker health check if a producer panics.
        // Under normal operation even a quiet terminal sends a scan every 300 ms.
        let events = self.events.as_ref().expect("active event receiver");
        loop {
            match events.recv_timeout(Duration::from_secs(2)) {
                Ok(Ok(Update::Rows(..)))
                    if self.input.as_ref().is_some_and(|t| t.is_finished()) =>
                {
                    return Err(io::Error::other("Input stopped"))
                }
                Ok(Ok(Update::Input(_))) if self.scan.as_ref().is_some_and(|t| t.is_finished()) => {
                    return Err(io::Error::other("Refresh stopped"))
                }
                Ok(message) => return message,
                Err(mpsc::RecvTimeoutError::Timeout)
                    if self.input.as_ref().is_some_and(|t| !t.is_finished())
                        && self.scan.as_ref().is_some_and(|t| !t.is_finished()) => {}
                Err(_) => return Err(io::Error::other("Sidebar worker stopped")),
            }
        }
    }
}

impl Drop for Updates {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Unblock both producers even if a key burst filled the queue.
        drop(self.events.take());
        let _ = self.wake.try_send(());
        // Finish the only terminal reader before restoring cooked mode.
        if let Some(input) = self.input.take() {
            let _ = input.join();
        }
        if let Some(scan) = self.scan.take() {
            // A pending read-only tmux query can take seconds. It owns no
            // terminal and cannot issue another scan after cancellation.
            if self
                .finished
                .recv_timeout(Duration::from_millis(100))
                .is_ok()
            {
                let _ = scan.join();
            }
        }
    }
}

/// Only the current window's focused sidebar can return to a target.
/// Never infer a previous terminal from the cursor or a cross-window scan.
pub fn previous(rows: &str, sidebar: &str) -> io::Result<String> {
    let mut focused = false;
    let mut previous = None;
    for line in rows.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        match fields.as_slice() {
            [id, "1", "1", _, "0", "1"] if *id == sidebar => focused = true,
            [id, "1", "0", "1", "0", "0"] if previous.is_none() => previous = Some(*id),
            [_, "1", "0", "0", _, _] => {}
            _ => return Err(io::Error::other("No previous pane")),
        }
    }
    previous
        .filter(|id| focused && *id != sidebar)
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("No previous pane"))
}

/// The layout of this session cannot be saved. Set beside the scans, shown in the last row.
pub static UNSAVED: AtomicBool = AtomicBool::new(false);

/// Why the sidebar stopped. Only a close the user asked for earns a hint.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Closed,
    Ended,
}

pub fn run(
    refresh: impl FnMut() -> io::Result<Vec<Row>> + Send + 'static,
    mut focus: impl FnMut(&str) -> io::Result<()>,
    mut previous: impl FnMut() -> io::Result<String>,
    mut on_resize: impl FnMut(),
    register_wake: impl FnOnce(mpsc::SyncSender<()>) -> crate::watch::Watch,
) -> io::Result<Exit> {
    let mut output = io::stdout();
    terminal::enable_raw_mode()?;
    let _guard = Screen;
    execute!(output, EnterAlternateScreen, Hide, EnableMouseCapture)?;
    let mut list = List {
        lang: Lang::from_env(),
        ..List::default()
    };
    let mut activated = None;
    let updates = Updates::start(refresh, read_input)?;
    let wake = &updates.wake;
    let _watch = register_wake(wake.clone());

    let (cols, lines) = terminal::size()?;
    let mut l = Layout::new(cols, lines);
    let mut frame = Vec::new();
    let mut last = Vec::new();
    let mut dirty = true;
    loop {
        if dirty {
            // crossterm drops a change of size that arrives together with a key, and nobody tells it again.
            let (cols, lines) = terminal::size()?;
            let now = Layout::new(cols, lines);
            if (l.width, l.height) != (now.width, now.height) {
                on_resize();
                l = now;
                last.clear();
            }
            frame.clear();
            list.draw(&mut frame, l)?;
            if frame != last {
                output.write_all(&frame)?;
                output.flush()?;
                std::mem::swap(&mut frame, &mut last);
            }
            dirty = false;
        }
        let input = match updates.next()? {
            Update::Input(input) => input,
            // A scan begun before the last successful focus can arrive late.
            Update::Rows(started, _) if activated.is_some_and(|at| started < at) => continue,
            Update::Rows(started, result) => {
                match result {
                    Ok(rows) => list.scanned(started, rows),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(Exit::Ended),
                    Err(e) => list.read_error(format!("{}: {e}", Msg::ReadError.text(list.lang))),
                }
                dirty = true;
                continue;
            }
        };
        list.zoom_hint = false;
        if !list.help && !list.editing {
            let change = match input {
                Event::Mouse(m)
                    if zoom::available()
                        && m.row == 0
                        && m.kind == MouseEventKind::Down(MouseButton::Left)
                        && l.first >= 3
                        && l.width >= 25 =>
                {
                    (m.column as usize)
                        .checked_sub(l.width - zoom::WIDTH)
                        .and_then(zoom::button)
                }
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    if let KeyCode::Char(c) = k.code {
                        zoom::shortcut(c)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(change) = change {
                list.zoom_hint = zoom::apply(change).is_err();
                dirty = true;
                continue;
            }
        }
        let action = match input {
            Event::Resize(w, h) => {
                on_resize();
                l = Layout::new(w, h);
                last.clear();
                Action::Redraw
            }
            Event::Key(k) if k.code == KeyCode::Enter && l.first == 0 && list.editing => continue,
            Event::Key(k) if k.kind != KeyEventKind::Release => list.key(k, l.page),
            Event::Mouse(m)
                if !matches!(
                    m.kind,
                    MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_)
                ) =>
            {
                list.mouse(m.kind, usize::from(m.row), l)
            }
            _ => continue,
        };
        dirty = true;
        match action {
            Action::Quit => return Ok(Exit::Closed),
            Action::Refresh => {
                let _ = wake.try_send(());
            }
            Action::Focus | Action::Previous => {
                let returning = matches!(action, Action::Previous);
                let id = if returning {
                    match previous() {
                        Ok(id) if list.rows.iter().any(|r| r.id == id) => id,
                        _ => {
                            list.error = Some(Msg::ChoosePane.text(list.lang).into());
                            let _ = wake.try_send(());
                            continue;
                        }
                    }
                } else if let Some(row) = list.current() {
                    row.id.clone()
                } else {
                    continue;
                };
                list.error = focus(&id)
                    .err()
                    .map(|err| format!("{}: {err}", Msg::FocusError.text(list.lang)));
                if list.error.is_none() {
                    activated = Some(Instant::now());
                    list.last_active = Some(id.clone());
                    // The sidebar moved the focus itself: no later scan has to notice it.
                    list.keyed = None;
                    for row in &mut list.rows {
                        row.active = row.id == id;
                    }
                    if returning {
                        list.query.clear();
                        list.needs_you = false;
                    }
                    list.editing = false;
                    list.unseen.remove(&id);
                    list.resume_id = Some(id);
                    list.filter();
                }
                let _ = wake.try_send(());
            }
            Action::Redraw => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;
    fn row(id: &str, state: &str, active: bool) -> Row {
        Row {
            id: id.into(),
            name: format!("demo {id}"),
            state: state.into(),
            agent: Some("codex".into()),
            window: "north".into(),
            detail: "a_rule".into(),
            active,
        }
    }
    fn key(l: &mut List, code: KeyCode) -> Action {
        l.key(KeyEvent::new(code, KeyModifiers::NONE), 2)
    }

    #[test]
    fn presentation_preserves_state_filters_in_both_languages() {
        for (lang, wide, compact) in [
            (
                Lang::En,
                ["NEEDS YOU", "STANDBY", "APPROVAL"],
                ["YOU", "STB", "APP"],
            ),
            (
                Lang::Tr,
                ["SİZİ BEKLİYOR", "BEKLEMEDE", "ONAY BEKLİYOR"],
                ["SİZ", "BKL", "ONY"],
            ),
        ] {
            let mut list = List {
                lang,
                ..List::default()
            };
            list.replace(vec![row("%1", "blocked", false), row("%2", "idle", true)]);
            for (i, state) in ["blocked", "idle"].iter().enumerate() {
                list.query = state.to_string();
                list.filter();
                assert_eq!(list.visible, [i]);
                for (cols, expected) in [(26, wide[i]), (12, compact[i])] {
                    let mut frame = Vec::new();
                    list.draw(&mut frame, Layout::new(cols, 1)).unwrap();
                    assert!(String::from_utf8_lossy(&frame).contains(expected));
                    assert_eq!(list.current().unwrap().state, *state);
                }
            }
            // A known permission is found under the same state and has its own word.
            let mut asks = row("%1", "blocked", false);
            asks.detail = "bash_permission_prompt".into();
            list.replace(vec![asks]);
            list.query = "blocked".into();
            list.filter();
            for (cols, expected) in [(26, wide[2]), (12, compact[2])] {
                let mut frame = Vec::new();
                list.draw(&mut frame, Layout::new(cols, 1)).unwrap();
                assert!(String::from_utf8_lossy(&frame).contains(expected));
            }
        }
    }

    #[test]
    fn narrow_background_badge_survives_resize() {
        let mut list = List::default();
        list.replace(vec![row("%1", "background", true)]);
        for cols in [14, 13, 3, 1, 9] {
            let mut frame = Vec::new();
            list.draw(&mut frame, Layout::new(cols, 1)).unwrap();
            if cols >= 3 {
                assert!(String::from_utf8_lossy(&frame).contains("BG"));
            }
        }
    }

    #[test]
    fn sidebar_search_matches_dotted_i() {
        let mut list = List::default();
        let mut target = row("%1", "working", false);
        target.name = "İnceleme".into();
        list.replace(vec![target, row("%2", "idle", true)]);
        for query in ["ince", "İNCE", "I\u{307}nce"] {
            list.query = query.into();
            list.filter();
            assert_eq!(list.visible, [0], "{query}");
        }
    }

    #[test]
    fn keyboard_wakes_the_ui_while_a_scan_is_pending() {
        // Hold a scan in progress until the event channel has delivered a key.
        let (begin, ready) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let (keys, read) = mpsc::channel();
        let updates = Updates::start(
            move || {
                begin.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
                Ok(Vec::new())
            },
            move || Ok(read.recv_timeout(Duration::from_millis(10)).ok()),
        )
        .unwrap();
        ready.recv_timeout(Duration::from_secs(1)).unwrap();
        keys.send(Event::Key(KeyEvent::from(Down))).unwrap();
        let message = updates
            .events
            .as_ref()
            .unwrap()
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap();
        assert!(matches!(message,Update::Input(Event::Key(k)) if k.code==Down));
        release.send(()).unwrap();
        assert!(matches!(updates.next().unwrap(), Update::Rows(_, Ok(_))));
    }

    #[test]
    fn mouse_motion_does_not_queue_and_full_channels_can_stop() {
        let mouse = |kind| {
            Event::Mouse(event::MouseEvent {
                kind,
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            })
        };
        assert!(!useful(&mouse(MouseEventKind::Moved)));
        assert!(!useful(&mouse(MouseEventKind::Drag(MouseButton::Left))));
        assert!(useful(&mouse(MouseEventKind::Down(MouseButton::Left))));
        assert!(useful(&mouse(MouseEventKind::ScrollDown)));

        let (sent, ready) = mpsc::channel();
        let updates = Updates::start(
            || Ok(Vec::new()),
            move || {
                sent.send(()).unwrap();
                Ok(Some(Event::Key(KeyEvent::from(Down))))
            },
        )
        .unwrap();
        // Two producers share two slots and the consumer never drains them.
        ready.recv_timeout(Duration::from_secs(1)).unwrap();
        ready.recv_timeout(Duration::from_secs(1)).unwrap();
        let (done, closed) = mpsc::channel();
        let worker = thread::spawn(move || {
            drop(updates);
            done.send(()).unwrap();
        });
        closed.recv_timeout(Duration::from_secs(1)).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn live_filter_then_enter_and_escape() {
        let mut list = List::default();
        list.replace(vec![row("%1", "working", true), row("%2", "idle", false)]);
        key(&mut list, Char('/'));
        for c in "IDLE".chars() {
            key(&mut list, Char(c));
        }
        assert_eq!(list.visible, vec![1]);
        key(&mut list, Char('q'));
        assert!(list.visible.is_empty());
        assert!(matches!(key(&mut list, Enter), Action::Redraw));
        assert!(list.editing);
        key(&mut list, Backspace);
        assert!(matches!(key(&mut list, Enter), Action::Focus));
        key(&mut list, Esc);
        assert_eq!(list.current().unwrap().id, "%2");
        assert_eq!(list.visible.len(), 2);
        key(&mut list, Char('?'));
        assert!(list.help);
        key(&mut list, Esc);
        assert!(!list.help);
    }

    #[test]
    fn attention_cycles_and_preserves_manual_navigation() {
        let mut list = List::default();
        list.replace(vec![
            row("%1", "idle", true),
            row("%2", "blocked", false),
            row("%3", "down", false),
        ]);
        assert_eq!(list.selected, 0);
        key(&mut list, Char('a'));
        assert_eq!(list.selected, 1);
        key(&mut list, Char('a'));
        assert_eq!(list.selected, 2);
        key(&mut list, Char('a'));
        assert_eq!(list.selected, 1);
        key(&mut list, Char('k'));
        assert_eq!(list.selected, 0);
        key(&mut list, Char('j'));
        assert_eq!(list.selected, 1);
        list.replace(vec![row("%3", "down", false), row("%2", "idle", false)]);
        assert_eq!(list.selected, 1);
    }

    #[test]
    fn read_errors_clear_stale_rows_and_restore_selection() {
        let rows = || vec![row("%1", "idle", false), row("%2", "idle", false)];
        let mut list = List::default();
        list.replace(rows());
        list.selected = 1;
        list.read_error("unavailable".into());
        list.read_error("retry".into());
        assert!(list.current().is_none());
        list.replace(rows());
        assert_eq!(list.selected, 1);
        list.error = Some("focus failed".into());
        let mut out = Vec::new();
        list.draw(&mut out, Layout::new(20, 4)).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("focus failed"));
    }

    #[test]
    fn read_failure_preserves_transitions_and_acknowledgements() {
        let mut l = List::default();
        l.replace(vec![row("%1", "working", false), row("%2", "done", true)]);
        l.read_error("temporary".into());
        l.read_error("temporary".into());
        key(&mut l, Char('n'));
        assert!(l.current().is_none());
        assert!(matches!(key(&mut l, Enter), Action::Redraw));
        l.replace(vec![row("%1", "idle", false), row("%2", "done", false)]);
        assert!(l.unseen.contains("%1"));
        assert!(!l.unseen.contains("%2"));
        assert_eq!(l.visible, vec![0]);
    }

    #[test]
    fn failed_focus_never_hides_a_new_target() {
        let mut l = List::default();
        l.replace(vec![row("%1", "idle", false), row("%2", "idle", false)]);
        l.error = Some("old target".into());
        assert!(matches!(key(&mut l, Enter), Action::Redraw));
        l.error = Some("old target".into());
        key(&mut l, Down);
        assert!(l.error.is_none());
        l.error = Some("old target".into());
        l.replace(vec![row("%3", "working", true)]);
        let mut frame = Vec::new();
        l.draw(&mut frame, Layout::new(26, 4)).unwrap();
        let text = String::from_utf8_lossy(&frame);
        assert!(!text.contains("old target"));
        assert!(text.contains("demo %3"));
        assert!(matches!(key(&mut l, Enter), Action::Focus));
    }

    #[test]
    fn compact_windows_are_unique_clickable_and_filtered() {
        let mut l = List::default();
        let mut other = row("%3", "blocked", false);
        other.window = "south".into();
        other.name = "design-system".into();
        l.replace(vec![
            row("%1", "working", false),
            row("%2", "idle", true),
            other,
        ]);
        let size = Layout::new(26, 23);
        assert_eq!(l.window_rows(size), vec![1, 2]);
        let mut frame = Vec::new();
        l.draw(&mut frame, size).unwrap();
        let text = String::from_utf8_lossy(&frame);
        for marker in [
            "windows",
            "agents",
            "design-system",
            "NEEDS YOU",
            "WORKING",
            "STANDBY",
        ] {
            assert!(text.contains(marker));
        }
        assert!(matches!(
            l.mouse(MouseEventKind::Down(MouseButton::Left), 1, size),
            Action::Focus
        ));
        assert_eq!(l.current().unwrap().id, "%2");
        key(&mut l, Char('n'));
        assert_eq!(l.window_rows(size), vec![0]);
        assert_eq!(l.current().unwrap().id, "%3");
    }

    #[test]
    fn needs_you_tracks_unseen_work_and_clears_on_focus() {
        let mut list = List::default();
        list.replace(vec![row("%1", "working", false), row("%2", "idle", true)]);
        list.replace(vec![row("%1", "idle", false), row("%2", "idle", true)]);
        key(&mut list, Char('n'));
        assert_eq!(list.visible, vec![0]);
        assert!(list.unseen.contains("%1"));
        list.replace(vec![row("%1", "idle", true), row("%2", "idle", false)]);
        assert!(list.visible.is_empty());
        key(&mut list, Esc);
        assert_eq!(list.visible.len(), 2);
        list.replace(vec![row("%2", "done", false)]);
        assert!(list.unseen.contains("%2"));
        list.replace(vec![]);
        assert!(list.unseen.is_empty());
    }

    #[test]
    fn sidebar_fits_decomposed_labels_at_the_edge() {
        assert_eq!(fit("I\u{307}stanbul", 1), "I\u{307}");
        assert_eq!(fit("c\u{327}ay", 4), "c\u{327}ay ");
        assert_eq!(fit("\u{301}x\u{200f}y", 2), "xy");
    }

    #[test]
    fn label_fits_cells_and_never_replays_terminal_controls() {
        assert_eq!(fit("北a", 1), " ");
        assert_eq!(fit("北ab", 3), "北a");
        assert_eq!(fit("\x1b[2J\n\u{202e}a", 6), " [2J a");
        assert_eq!(fit("anything", 0), "");
    }

    #[test]
    fn hidden_results_cannot_receive_clicks() {
        let mut l = List::default();
        l.replace(vec![row("%1", "active", true)]);
        l.error = Some("missing".into());
        let size = Layout::new(18, 4);
        assert!(matches!(
            l.mouse(MouseEventKind::Down(MouseButton::Left), size.first, size),
            Action::Redraw
        ));
        l.error = None;
        l.editing = true;
        let size = Layout::new(18, 1);
        assert!(matches!(
            l.mouse(MouseEventKind::Down(MouseButton::Left), 0, size),
            Action::Redraw
        ));
    }

    #[test]
    fn turkish_sidebar_translates_controls_and_keeps_state_search() {
        let mut list = List {
            lang: Lang::Tr,
            ..List::default()
        };
        list.replace(vec![row("%1", "working", true), row("%2", "done", false)]);
        list.unseen.insert("%2".into());
        let draw = |list: &mut List, width| {
            let mut frame = vec![];
            list.draw(&mut frame, Layout::new(width, 20)).unwrap();
            String::from_utf8(frame).unwrap()
        };
        let screen = draw(&mut list, 32);
        for word in [
            "pencereler",
            "ajanlar",
            "seçim",
            "odak",
            "ÇALIŞIYOR",
            "OKUNMADI",
            "Ara",
            "Tuşlar",
        ] {
            assert!(screen.contains(word), "{word} in {screen:?}");
        }
        let compact = draw(&mut list, 16);
        assert!(compact.contains("AKTİF") && compact.contains("YENİ"));
        for (query, index) in [
            ("working", 0),
            ("çalışıyor", 0),
            ("aktif", 0),
            ("unread", 1),
            ("okunmadı", 1),
            ("yeni", 1),
        ] {
            list.query = query.into();
            list.filter();
            assert_eq!(list.visible, [index], "{query}");
        }
        assert_eq!(list.rows[0].state, "working");
        list.query = "missing".into();
        list.filter();
        assert!(draw(&mut list, 30).contains("Eşleşme yok"));
        list.help = true;
        let help = draw(&mut list, 26);
        assert!(
            help.contains("TUŞLAR") && help.contains("Panel seç") && help.contains("Listeyi kapat")
        );
        for lang in [Lang::Tr, Lang::En] {
            let buttons = i18n::zoom_buttons(lang);
            assert!(buttons.is_ascii());
            assert_eq!(buttons.len(), zoom::WIDTH);
            assert!(buttons
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b' ' || zoom::button(i).is_some()));
        }
    }

    #[test]
    fn tab_never_substitutes_another_pane_and_help_fits() {
        use unicode_width::UnicodeWidthStr;
        for (key, label) in [Lang::En, Lang::Tr].into_iter().flat_map(help_rows) {
            assert!(key.width() <= 10 && label.width() <= 16, "{key} {label}");
        }
        let mut list = List::default();
        list.replace(vec![row("%1", "idle", true), row("%2", "working", false)]);
        key(&mut list, Down);
        list.replace(vec![row("%1", "idle", true), row("%2", "working", false)]);
        assert_eq!(list.current().unwrap().id, "%2");
        list.replace(vec![row("%1", "idle", false), row("%2", "working", false)]);
        assert!(matches!(key(&mut list, Tab), Action::Previous));
        let rows = "%3 1 1 0 0 1\n%1 1 0 1 0 0\n%2 1 0 0 0 0";
        assert_eq!(previous(rows, "%3").unwrap(), "%1");
        assert!(previous(rows, "%2").is_err());
        assert!(previous(&rows.replace("%1 1", "%1 0"), "%3").is_err());
        assert!(previous(&rows.replace("1 0 1 0 0", "1 0 1 1 0"), "%3").is_err());
        assert!(previous(&rows.replace("%2 1 0 0", "%2 1 0 1"), "%3").is_err());
    }

    #[test]
    fn cursor_returns_to_the_active_pane_when_focus_leaves_the_sidebar() {
        let rows = |active: Option<&str>| {
            ["%1", "%2", "%3"]
                .iter()
                .map(|id| row(id, "idle", active == Some(*id)))
                .collect::<Vec<_>>()
        };
        let mut list = List::default();
        list.replace(rows(Some("%1")));
        assert_eq!(list.current().unwrap().id, "%1");
        // The sidebar takes the focus: no pane carries the marker while the user browses.
        list.replace(rows(None));
        key(&mut list, Down);
        key(&mut list, Down);
        list.replace(rows(None));
        assert_eq!(list.current().unwrap().id, "%3");
        // Focus goes back to the pane it came from: cursor and marker share a row again.
        list.replace(rows(Some("%1")));
        let current = list.current().unwrap();
        assert!(current.active, "cursor on {}, marker on %1", current.id);
        // A scan begun before the key still shows the same pane: browsing is kept.
        let before = Instant::now();
        key(&mut list, Down);
        list.scanned(before, rows(Some("%1")));
        assert_eq!(list.current().unwrap().id, "%2");
    }

    // A scan that began after every key the list has received so far.
    fn later() -> Instant {
        Instant::now() + Duration::from_secs(1)
    }

    #[test]
    fn cursor_returns_even_if_no_scan_saw_the_sidebar_hold_the_focus() {
        // Every snapshot marks %1: the trip through the sidebar fits between two scans.
        let rows = || {
            ["%1", "%2", "%3"]
                .iter()
                .map(|id| row(id, "idle", *id == "%1"))
                .collect::<Vec<_>>()
        };
        let mut list = List::default();
        list.replace(rows());
        assert_eq!(list.current().unwrap().id, "%1");
        // A scan begun before the keys is stale and must not undo them.
        let before = Instant::now();
        key(&mut list, Down);
        key(&mut list, Down);
        list.scanned(before, rows());
        assert_eq!(list.current().unwrap().id, "%3");
        // A scan begun after them reads the focus after the sidebar held it.
        list.scanned(later(), rows());
        assert_eq!(list.current().unwrap().id, "%1");
        // That was one focus change: wheel browsing from the focused pane is kept.
        list.mouse(MouseEventKind::ScrollDown, 0, Layout::new(26, 23));
        list.scanned(later(), rows());
        assert_eq!(list.current().unwrap().id, "%2");
        // The proof a key gives never interrupts a search.
        key(&mut list, Char('/'));
        list.scanned(later(), rows());
        assert_eq!(list.current().unwrap().id, "%2");
    }

    // %1 holds the focus, the sidebar takes it and `browse` leaves the cursor
    // on %2, then the focus goes back to %1. Both rows need attention and
    // match "%", so %1 stays visible under every filter: a cursor that
    // followed the focus would land on it. Returns where the cursor ends.
    fn cursor_after_return(browse: impl Fn(&mut List)) -> String {
        let rows = |active| vec![row("%1", "blocked", active), row("%2", "blocked", false)];
        let mut list = List::default();
        list.replace(rows(true));
        assert_eq!(list.current().unwrap().id, "%1");
        list.replace(rows(false));
        browse(&mut list);
        assert_eq!(list.current().unwrap().id, "%2");
        assert_eq!(list.visible, vec![0, 1]);
        list.replace(rows(true));
        list.current().unwrap().id.clone()
    }

    #[test]
    fn each_filter_alone_keeps_the_cursor_when_focus_returns() {
        // Control: with no filter the cursor follows, so each case below can fail.
        let unfiltered = cursor_after_return(|l| {
            key(l, Down);
        });
        assert_eq!(unfiltered, "%1");
        // Typing a search, before the first character.
        let typing = cursor_after_return(|l| {
            key(l, Down);
            key(l, Char('/'));
        });
        assert_eq!(typing, "%2");
        // A search left applied after the typing ended.
        let searched = cursor_after_return(|l| {
            key(l, Down);
            key(l, Char('/'));
            key(l, Char('%'));
            l.editing = false;
        });
        assert_eq!(searched, "%2");
        // Needs You.
        let needs_you = cursor_after_return(|l| {
            key(l, Char('n'));
            key(l, Down);
        });
        assert_eq!(needs_you, "%2");
    }

    #[test]
    fn cursor_follows_new_focus_across_reordering_and_resize() {
        let mut list = List::default();
        list.replace(vec![row("%1", "idle", false), row("%2", "working", true)]);
        list.draw(&mut Vec::new(), Layout::new(9, 1)).unwrap();
        assert_eq!(list.top, 1);
        list.replace(vec![row("%2", "working", false), row("%1", "idle", true)]);
        for lines in 0..=24 {
            list.draw(&mut Vec::new(), Layout::new(lines, lines))
                .unwrap();
        }
        assert_eq!((list.top, list.selected), (0, 1));
        let l = Layout::new(32, 24);
        assert!(matches!(
            list.mouse(MouseEventKind::Down(MouseButton::Left), l.first + 1, l),
            Action::Focus
        ));
        assert_eq!(list.current().unwrap().id, "%1");
    }
}
