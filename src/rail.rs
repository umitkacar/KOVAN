//! Persistent pane switcher. Opaque keys travel only to the activation callback.
use crate::i18n::{self, Lang, Msg};
use crate::zoom;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

const NIGHT: u8 = 233;
const SLATE: u8 = 235;
const HOT: u8 = 24;
const INK: u8 = 252;
const MUTED: u8 = 247;
const HONEY: u8 = 222;
const CORAL: u8 = 210;
// #147: follows the state on pane rows of a machine with input = false. One ASCII cell.
const MONITOR_MARK: &str = "%";

pub struct Item {
    pub jobs: Option<usize>,
    pub key: String,
    pub group: String,
    pub label: String,
    pub state: String,
    /// The open question is a permission. Display only.
    pub permission: bool,
    pub active: bool,
}

fn job_badge(lang: Lang, count: Option<usize>, room: usize) -> String {
    let Some(n) = count.filter(|&n| n > 0) else {
        return String::new();
    };
    let word = if n == 1 { Msg::Job } else { Msg::Jobs };
    // Count cells, not bytes: the Turkish badge is not ASCII.
    let full = format!(" {n} {} ", word.text(lang));
    if room >= 12 + full.chars().count() {
        return full;
    }
    let short = format!("{n}◆");
    if room > short.chars().count() {
        short
    } else {
        String::new()
    }
}

fn navigation_hint(lang: Lang, width: usize) -> &'static str {
    [
        Msg::NavFull,
        Msg::NavKeys,
        Msg::NavFind,
        Msg::NavQuit,
        Msg::NavOpen,
    ]
    .into_iter()
    .map(|hint| hint.text(lang))
    .find(|s| s.chars().count() <= width)
    .unwrap_or("")
}

fn tint(state: &str) -> u8 {
    match state {
        "idle" => 121,
        "working" => 81,
        "background" => 183,
        "blocked" | "waiting" => HONEY,
        "down" | "error" => CORAL,
        "done" | "unread" => 183,
        _ => MUTED,
    }
}

// Pad in terminal cells. Do not replay escapes, directional controls or pasted newlines.
pub(crate) fn fit(text: &str, width: usize) -> String {
    crate::board::fit_cells(text, width, false)
}

#[derive(Clone, Copy)]
struct Layout {
    width: usize,
    first: usize,
    page: usize,
    height: usize,
    zoom_at: Option<usize>,
}
impl Layout {
    fn new(cols: u16, rows: u16, zoomable: bool) -> Self {
        let width = usize::from(cols);
        let height = usize::from(rows);
        let first = usize::from(height >= 2);
        let page = height - first - usize::from(height >= 3);
        let zoom_at =
            (zoomable && first > 0 && width >= zoom::WIDTH + 9).then(|| width - zoom::WIDTH);
        Self {
            width,
            height,
            first,
            page,
            zoom_at,
        }
    }
}

#[derive(Clone, Copy)]
enum Line {
    Team(usize),   // Index of the first matching item in this group
    Member(usize), // Index into visible
}

pub(crate) struct MachineLink {
    pub name: String,
    pub section: Option<&'static str>,
    pub external: bool,
    pub input: bool,
}

#[derive(Clone, Copy)]
enum Header {
    Section(&'static str),
    Machine(usize),
}

fn headers(links: &[MachineLink], lang: Lang) -> Vec<Header> {
    let mut rows = Vec::new();
    if links.iter().all(|link| link.section.is_none()) {
        return (0..links.len()).map(Header::Machine).collect();
    }
    let mut seen = std::collections::HashSet::new();
    for link in links {
        if seen.insert(link.section) {
            rows.push(Header::Section(
                link.section.unwrap_or(Msg::Unassigned.text(lang)),
            ));
            for (i, other) in links.iter().enumerate() {
                if link.section == other.section {
                    rows.push(Header::Machine(i));
                }
            }
        }
    }
    rows
}

#[derive(Default)]
struct Rail {
    lang: Lang,
    can_fit: bool,
    machines: Vec<MachineLink>,
    folded: std::collections::HashSet<String>,
    loaded: bool,
    read_only: bool,
    items: Vec<Item>,
    visible: Vec<usize>,
    lines: Vec<Line>,
    selected: usize,
    top: usize,
    query: String,
    editing: bool,
    resume: Option<String>,
    error: Option<String>,
    read_error: Option<String>,
    notice: Option<String>,
    zoom_hint: bool,
    agents: Vec<String>,
    help: bool,
    /// Only those that wait for the person or have something new for them.
    needs_you: bool,
    picker: Option<(String, usize)>, // Pane key the picker was opened on, highlighted agent
}

/// What the rail says when a reading or an opening has failed. A server that did not answer in time may only be
/// slow: then it says `late`, which names what helps.
fn failure(lang: Lang, what: Msg, late: Msg, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::TimedOut {
        late.text(lang).into()
    } else {
        format!("{}: {error}", what.text(lang))
    }
}

enum Action {
    Redraw,
    Open,
    Launch(String, String), // Pane key, agent
    Refresh,
    Quit,
}

impl Rail {
    fn layout(&self, cols: u16, rows: u16, zoomable: bool) -> Layout {
        let mut l = Layout::new(cols, rows, zoomable);
        // Always leave room for a team heading and a selectable member.
        let count = headers(&self.machines, self.lang).len();
        let pinned = if count + 2 <= l.page {
            count
        } else {
            self.machines.len()
        };
        if pinned + 2 <= l.page {
            l.first += pinned;
            l.page -= pinned;
        }
        l
    }

    fn header(&self, y: usize, l: Layout) -> Header {
        if l.first == self.machines.len() + 1 {
            Header::Machine(y - 1)
        } else {
            headers(&self.machines, self.lang)[y - 1]
        }
    }

    fn jump(&mut self, index: usize) -> Action {
        if index >= self.machines.len() {
            return Action::Redraw;
        }
        self.folded.remove(&self.machines[index].name);
        self.remember();
        self.query.clear();
        self.editing = false;
        self.rebuild();
        let name = &self.machines[index].name;
        if let Some(i) = self.visible.iter().position(|&i| {
            self.items[i]
                .key
                .split_once('/')
                .is_some_and(|(host, _)| host == name)
        }) {
            self.selected = i;
            self.top = self
                .lines
                .iter()
                .position(|line| matches!(line,Line::Member(j) if *j == i))
                .unwrap_or(0)
                .saturating_sub(1);
        }
        Action::Redraw
    }

    fn fold(&mut self, index: usize) -> Action {
        let name = &self.machines[index].name;
        if !self.folded.insert(name.clone()) {
            return self.jump(index);
        }
        self.remember();
        self.rebuild();
        Action::Redraw
    }

    fn current(&self) -> Option<&Item> {
        self.visible.get(self.selected).map(|&i| &self.items[i])
    }

    // #147: a pane on a machine this desk may watch but not type into. A
    // placeholder ("machine/-") is not a pane.
    fn monitor_only(&self, item: &Item) -> bool {
        item.key.split_once('/').is_some_and(|(host, pin)| {
            pin != "-" && self.machines.iter().any(|m| m.name == host && !m.input)
        })
    }

    fn remember(&mut self) {
        if let Some(item) = self.current() {
            self.resume = Some(item.key.clone());
        }
    }

    fn replace(&mut self, snapshot: io::Result<Vec<Item>>) {
        self.loaded = true;
        self.remember();
        self.items = match snapshot {
            Ok(items) => {
                self.read_error = None;
                items
            }
            Err(e) => {
                self.read_error = Some(failure(self.lang, Msg::ReadError, Msg::ReadLate, &e));
                Vec::new()
            }
        };
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let needle = i18n::search_text(&self.query);
        self.visible.clear();
        self.lines.clear();
        // Group in first-seen order. Duplicate labels and pane ids across
        // sockets must never be used as activation targets.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut positions = std::collections::HashMap::new();
        for (i, item) in self.items.iter().enumerate() {
            if item
                .key
                .split_once('/')
                .is_some_and(|(host, _)| self.folded.contains(host))
            {
                continue;
            }
            if !needle.is_empty()
                && ![&item.group, &item.label, &item.state]
                    .iter()
                    .any(|s| i18n::search_text(s).contains(&needle))
            {
                continue;
            }
            // What cannot be read is not caught up: a computer that is away or still connecting, and a session that did not answer.
            if self.needs_you
                && !(item.key.ends_with("/-") && item.state == "unknown")
                && !matches!(
                    item.state.as_str(),
                    "blocked" | "done" | "unread" | "down" | "offline" | "error" | "stale"
                )
            {
                continue;
            }
            let group = positions.entry(&item.group).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[*group].push(i);
        }
        for group in groups {
            self.lines.push(Line::Team(group[0]));
            for i in group {
                self.lines.push(Line::Member(self.visible.len()));
                self.visible.push(i);
            }
        }
        self.selected = self
            .resume
            .as_ref()
            .and_then(|key| self.visible.iter().position(|&i| self.items[i].key == *key))
            .or_else(|| self.visible.iter().position(|&i| self.items[i].active))
            .unwrap_or(0);
        if !self.visible.is_empty() {
            self.resume = None;
        }
    }

    fn scroll_to_selected(&mut self, page: usize) {
        let pos = self
            .lines
            .iter()
            .position(|line| matches!(line,Line::Member(i) if *i==self.selected))
            .unwrap_or(0);
        let before = if page > 1 && pos > 0 && matches!(self.lines[pos - 1], Line::Team(_)) {
            pos - 1
        } else {
            pos
        };
        self.top = self
            .top
            .min(before)
            .max((pos + 1).saturating_sub(page))
            .min(self.lines.len().saturating_sub(page));
    }

    fn click(&mut self, x: usize, y: usize, l: Layout) -> Action {
        if self.picker.take().is_some() || std::mem::take(&mut self.help) {
            return Action::Redraw;
        }
        if (1..l.first).contains(&y) {
            let Header::Machine(index) = self.header(y, l) else {
                return Action::Redraw;
            };
            return if x < 4 {
                self.fold(index)
            } else {
                self.jump(index)
            };
        }
        if (l.first..l.first + l.page).contains(&y) {
            if let Some(&Line::Member(i)) = self.lines.get(self.top + y - l.first) {
                self.selected = i;
                return Action::Open;
            }
        }
        Action::Redraw
    }

    fn edit(&mut self, text: &str) {
        self.remember();
        for c in text.chars().filter(|c| !c.is_control()) {
            if self.query.len() >= 128 {
                break;
            }
            self.query.push(c);
        }
        self.rebuild();
    }

    fn key(&mut self, k: KeyEvent, page: usize) -> Action {
        use KeyCode::*;
        if k.kind == KeyEventKind::Release
            || (k.kind == KeyEventKind::Repeat && matches!(k.code, Enter | Esc | Char('q')))
        {
            return Action::Redraw;
        }
        if k.code == Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        // #37: an open agent picker takes every key. Anything but a choice closes it.
        if let Some((target, choice)) = self.picker.take() {
            let end = self.agents.len().saturating_sub(1);
            match k.code {
                Enter => {
                    if let Some(agent) = self.agents.get(choice) {
                        return Action::Launch(target, agent.clone());
                    }
                }
                Char('j') | Down => self.picker = Some((target, (choice + 1).min(end))),
                Char('k') | Up => self.picker = Some((target, choice.saturating_sub(1))),
                _ => {}
            }
            return Action::Redraw;
        }
        // The page of keys goes with any key, and that key does nothing else.
        if std::mem::take(&mut self.help) {
            return Action::Redraw;
        }
        let last = self.visible.len().saturating_sub(1);
        match k.code {
            Esc => {
                // The search first, then the filter, as in the sidebar.
                if !self.editing && self.query.is_empty() {
                    self.needs_you = false;
                }
                self.editing = false;
                self.query.clear();
                self.edit("");
            }
            Enter if self.read_only => self.editing = false,
            Enter => return Action::Open,
            Backspace if self.editing => {
                self.query.pop();
                self.edit("");
            }
            Char(c) if self.editing => self.edit(&c.to_string()),
            Char('c') if !self.machines.is_empty() && k.kind == KeyEventKind::Press => {
                if let Some((host, _)) = self.current().and_then(|i| i.key.split_once('/')) {
                    if let Some(index) = self.machines.iter().position(|m| m.name == host) {
                        return self.fold(index);
                    }
                }
            }
            Char('a' | 'C') if !self.machines.is_empty() => {
                self.remember();
                self.folded.clear();
                if k.code == Char('C') {
                    self.folded
                        .extend(self.machines.iter().map(|m| m.name.clone()));
                }
                self.query.clear();
                self.rebuild();
            }
            Char(c @ '1'..='9') if !self.machines.is_empty() => {
                return self.jump(c as usize - '1' as usize)
            }
            Char('n') => {
                self.remember();
                self.needs_you = !self.needs_you;
                self.rebuild();
            }
            // The large letter, as in Home: a habit must not start a program.
            Char('N') if !self.read_only && !self.agents.is_empty() => {
                self.picker = self
                    .current()
                    .filter(|item| !item.key.is_empty())
                    .map(|item| (item.key.clone(), 0));
            }
            Char('?') => self.help = true,
            Char('q') => return Action::Quit,
            Char('r') => return Action::Refresh,
            Char('/') => {
                self.query.clear();
                self.edit("");
                self.editing = true;
            }
            Char('j') | Down => self.selected = (self.selected + 1).min(last),
            Char('k') | Up => self.selected = self.selected.saturating_sub(1),
            PageUp => self.selected = self.selected.saturating_sub(page.max(1) / 2 + 1),
            PageDown => self.selected = (self.selected + page.max(1) / 2 + 1).min(last),
            Home => self.selected = 0,
            End => self.selected = last,
            _ => {}
        }
        Action::Redraw
    }

    /// The page of keys: only those that do something in this rail.
    fn help_lines(&self) -> Vec<(&'static str, &'static str)> {
        let mut pages = vec![if self.read_only {
            Msg::RailHelpRead
        } else {
            Msg::RailHelp
        }];
        if !self.read_only && !self.agents.is_empty() {
            pages.push(Msg::RailHelpAgent);
        }
        if !self.machines.is_empty() {
            pages.push(Msg::RailHelpMachines);
        }
        pages
            .into_iter()
            .flat_map(|page| page.text(self.lang).lines())
            .map(|line| line.split_once('\t').unwrap_or((line, "")))
            .collect()
    }

    fn draw(&mut self, out: &mut Vec<u8>, l: Layout) -> io::Result<()> {
        self.scroll_to_selected(l.page);
        let lang = self.lang;
        let t = move |msg: Msg| msg.text(lang);
        let mut counts = std::collections::HashMap::new();
        for &i in &self.visible {
            let index = counts.len();
            counts
                .entry(self.items[i].group.as_str())
                .or_insert((index, 0usize))
                .1 += 1;
        }
        let w = l.width;
        for y in 0..l.height {
            queue!(out, MoveTo(0, y as u16))?;
            let mut left = w;
            let mut put = |text: &str, n: usize, fg: u8, bg: u8, bold: bool| -> io::Result<()> {
                let n = n.min(left);
                if n == 0 {
                    return Ok(());
                }
                left -= n;
                let part = fit(text, n)
                    .with(Color::AnsiValue(fg))
                    .on(Color::AnsiValue(bg));
                queue!(out, Print(if bold { part.bold() } else { part }))
            };
            if (1..l.first).contains(&y) {
                let index = match self.header(y, l) {
                    Header::Section(label) => {
                        put(&format!("  {label}"), w, HONEY, NIGHT, true)?;
                        continue;
                    }
                    Header::Machine(i) => i,
                };
                let link = &self.machines[index];
                let route = |item: &Item| {
                    item.key
                        .split_once('/')
                        .is_some_and(|(host, _)| host == link.name)
                };
                let highlight = self.current().is_some_and(route);
                let bg = if highlight { HOT } else { SLATE };
                let count = self
                    .items
                    .iter()
                    .filter(|it| route(it) && !it.key.ends_with("/-"))
                    .count();
                let suffix = match self
                    .items
                    .iter()
                    .find(|it| route(it))
                    .map(|it| it.state.as_str())
                {
                    None => "…".to_owned(),
                    Some("offline") => t(Msg::MachineOff).to_owned(),
                    Some("unknown") if count == 0 => "…".to_owned(),
                    _ => count.to_string(),
                };
                let role = t(if link.external {
                    Msg::External
                } else {
                    Msg::Host
                });
                let mode = if link.input { "" } else { t(Msg::ReadOnly) };
                let tail = format!(" {role:<8}{mode} {suffix:>3} ");
                let fg = if link.external { 117 } else { 121 };
                let arrow = if self.folded.contains(&link.name) {
                    "▸"
                } else {
                    "▾"
                };
                put(&format!("{arrow}{:>2} ", index + 1), 4, HONEY, bg, true)?;
                put(
                    &link.name,
                    w.saturating_sub(4 + tail.chars().count()),
                    INK,
                    bg,
                    true,
                )?;
                put(&tail, w, fg, bg, false)?;
            } else if y < l.first {
                let available = l.zoom_at.unwrap_or(w);
                if self.can_fit && l.zoom_at.is_some() {
                    put("KOVAN", 5, 232, HONEY, true)?;
                    put(" Fit", 4, 231, HOT, true)?;
                } else {
                    put(" ⬢ KOVAN ", 9, 232, HONEY, true)?;
                }
                let extra = if self.lines.len() > l.page && available < 17 {
                    format!(
                        " {}{}",
                        if self.top > 0 { "↑" } else { "" },
                        if self.top + l.page < self.lines.len() {
                            "↓"
                        } else {
                            ""
                        }
                    )
                } else if self.lines.len() > l.page && available >= 17 {
                    format!(
                        " {}–{}/{}",
                        self.top + 1,
                        (self.top + l.page).min(self.lines.len()),
                        self.lines.len()
                    )
                } else if available >= 19 {
                    format!("  {}", crate::i18n::panes(self.visible.len(), lang))
                } else {
                    String::new()
                };
                put(&extra, available.saturating_sub(9), INK, SLATE, true)?;
                if l.zoom_at.is_some() {
                    put(zoom::BUTTONS, w, HONEY, SLATE, true)?;
                }
            } else if y >= l.first + l.page {
                if let Some((_, choice)) = &self.picker {
                    let mut line = String::from(t(Msg::PickerNew));
                    for (i, agent) in self.agents.iter().enumerate() {
                        if i == *choice {
                            line.push_str(&format!(" [{agent}]"));
                        } else {
                            line.push_str(&format!("  {agent} "));
                        }
                    }
                    line.push_str(t(Msg::PickerKeys));
                    put(&line, w, HONEY, SLATE, true)?;
                } else if let Some(error) = self.read_error.as_ref().or(self.error.as_ref()) {
                    put(error, w, CORAL, SLATE, false)?;
                } else if let Some(note) = &self.notice {
                    put(note, w, HONEY, SLATE, false)?;
                } else if self.zoom_hint {
                    put(zoom::HINT, w, HONEY, SLATE, false)?;
                } else if self.editing || !self.query.is_empty() {
                    let hint = if w >= 22 { t(Msg::EscClear) } else { "" };
                    let mut start = self.query.len();
                    let mut used = 0;
                    for (i, c) in self.query.char_indices().rev() {
                        used += c.width().unwrap_or(0);
                        if used > w.saturating_sub(4 + hint.len()) {
                            break;
                        }
                        start = i;
                    }
                    let cursor = if self.editing { "▏" } else { "" };
                    put(
                        &format!(" / {}{cursor}{hint}", &self.query[start..]),
                        w,
                        HONEY,
                        SLATE,
                        true,
                    )?;
                } else {
                    let hint = if self.needs_you {
                        t(Msg::HintNeeds)
                    } else if self.current().is_some_and(|i| i.label.starts_with("◇ ")) {
                        t(Msg::HintLocal)
                    } else if self.current().is_some_and(|i| i.label.starts_with("? ")) {
                        t(Msg::HintFeed)
                    } else if self.current().is_some_and(|i| i.label.ends_with(" ?")) {
                        t(Msg::HintComposer)
                    } else if !self.read_only && std::env::var_os("KOVAN_OBSERVER").is_some() {
                        t(Msg::HintObserver)
                    } else if self.read_only {
                        t(Msg::HintMonitor)
                    } else {
                        navigation_hint(lang, w)
                    };
                    put(hint, w, MUTED, SLATE, false)?;
                }
            } else if self.help {
                match self.help_lines().get(y - l.first) {
                    Some((title, "")) => put(&format!(" {title}"), w, HONEY, SLATE, true)?,
                    Some((key, does)) => {
                        put(&format!(" {key}"), 8, HONEY, NIGHT, true)?;
                        put(does, w, INK, NIGHT, false)?;
                    }
                    None => put("", w, MUTED, NIGHT, false)?,
                }
            } else {
                match self.lines.get(self.top + y - l.first) {
                    Some(&Line::Team(i)) => {
                        let group = &self.items[i].group;
                        let label = if group.is_empty() {
                            t(Msg::LocalGroup)
                        } else {
                            group
                        };
                        let (ordinal, count) = counts[group.as_str()];
                        let accent = [222, 117, 183, 121, 216, 221, 110, 150][ordinal % 8];
                        put("▍ ", 2, accent, SLATE, true)?;
                        put(label, w.saturating_sub(7), accent, SLATE, true)?;
                        put(&format!("{count:>4} "), 5, accent, SLATE, false)?;
                    }
                    Some(&Line::Member(pos)) => {
                        let item = &self.items[self.visible[pos]];
                        let selected = pos == self.selected;
                        let bg = if selected {
                            HOT
                        } else if item.active {
                            237
                        } else {
                            NIGHT
                        };
                        // A state outside the catalog keeps its raw word.
                        let shown = i18n::shown(&item.state, item.permission);
                        let label = match i18n::state(shown, w >= 29) {
                            Some(word) => t(word).to_owned(),
                            None => item.state.to_uppercase(),
                        };
                        let accent = tint(&item.state);
                        put(if selected { "▌" } else { " " }, 1, HONEY, bg, true)?;
                        put(if item.active { "▶ " } else { "  " }, 2, HONEY, bg, true)?;
                        // Keep a translated state whole, including its trailing space.
                        let status_cells = if matches!(shown, "blocked" | "approval" | "idle") {
                            label.chars().count() + 3
                        } else {
                            0
                        };
                        // An offline placeholder keeps the bullet and lends the badge
                        // cells to its label, which carries the last-seen time (#148).
                        let status = if item.state == "offline" && item.key.ends_with("/-") {
                            2
                        } else if w >= 29 {
                            13.max(status_cells)
                        } else if w >= 19 {
                            9.max(status_cells)
                        } else {
                            2
                        };
                        // #147: a monitor-only pane gets one more status cell for
                        // the mark. The label lends it, the state word stays whole.
                        let mark = usize::from(self.monitor_only(item));
                        let badge = job_badge(lang, item.jobs, w.saturating_sub(3 + status + mark));
                        let jobs = badge.chars().count();
                        put(
                            &item.label,
                            w.saturating_sub(3 + jobs + status + mark),
                            if selected { 231 } else { INK },
                            bg,
                            selected || item.active,
                        )?;
                        put(&badge, jobs, 232, 222, true)?;
                        if status == 2 {
                            put(" ●", 2, accent, bg, true)?;
                        } else {
                            put(" ●", 2, accent, bg, true)?;
                            put(
                                &format!("{label:>width$} ", width = status - 3),
                                status - 2,
                                accent,
                                bg,
                                false,
                            )?;
                        }
                        put(MONITOR_MARK, mark, MUTED, bg, false)?;
                    }
                    None if w >= 34
                        && self.top == 0
                        && !self.items.is_empty()
                        && self.query.is_empty()
                        && self.lines.len() + 2 < l.page
                        && y + 2 >= l.first + l.page =>
                    {
                        if y + 2 == l.first + l.page {
                            let count = |state: &str| {
                                self.items.iter().filter(|it| it.state == state).count()
                            };
                            let summary = format!(
                                " {} {}  {} {}  {} {}",
                                count("working"),
                                t(Msg::SumWorking),
                                count("idle"),
                                t(Msg::SumIdle),
                                count("blocked") + count("waiting"),
                                t(Msg::SumHelp)
                            );
                            put(&summary, w, INK, SLATE, true)?;
                        } else {
                            let jobs: usize = self.items.iter().filter_map(|it| it.jobs).sum();
                            put(
                                &format!("{} {jobs}", t(Msg::JobsLine)),
                                w,
                                HONEY,
                                NIGHT,
                                false,
                            )?;
                        }
                    }
                    None if y == l.first => {
                        let msg = if !self.loaded {
                            Msg::Loading
                        } else if self.read_error.is_some() {
                            Msg::Unavailable
                        } else if !self.folded.is_empty() && self.query.is_empty() {
                            Msg::ExpandAll
                        } else if self.query.is_empty() && self.needs_you {
                            Msg::CaughtUp
                        } else if self.query.is_empty() {
                            Msg::NoTerminals
                        } else {
                            Msg::NoMatches
                        };
                        put(t(msg), w, MUTED, NIGHT, false)?;
                    }
                    None => put("", w, MUTED, NIGHT, false)?,
                }
            }
        }
        Ok(())
    }
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            DisableMouseCapture,
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

pub fn monitor(snapshot: impl FnMut() -> io::Result<Vec<Item>> + Send + 'static) -> io::Result<()> {
    run_inner(snapshot, |_| Ok(()), true, vec![], None)
}

pub(crate) fn run_inner(
    snapshot: impl FnMut() -> io::Result<Vec<Item>> + Send + 'static,
    activate: impl FnMut(&str) -> io::Result<()>,
    read_only: bool,
    machines: Vec<MachineLink>,
    fit: Option<&dyn Fn() -> io::Result<String>>,
) -> io::Result<()> {
    run_with_agents(
        snapshot,
        activate,
        read_only,
        machines,
        fit,
        vec![],
        |_, _| Ok(()),
    )
}

/// `run_inner` plus the agent picker (#37): `N` offers `agents` for the selected pane and
/// `launch(pane key, agent)` starts the choice. An empty list leaves the key inert.
pub(crate) fn run_with_agents(
    mut snapshot: impl FnMut() -> io::Result<Vec<Item>> + Send + 'static,
    mut activate: impl FnMut(&str) -> io::Result<()>,
    read_only: bool,
    machines: Vec<MachineLink>,
    fit: Option<&dyn Fn() -> io::Result<String>>,
    agents: Vec<String>,
    mut launch: impl FnMut(&str, &str) -> io::Result<()>,
) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    let mut out = io::stdout();
    execute!(
        out,
        EnterAlternateScreen,
        Hide,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let (tx, rx) = mpsc::sync_channel(1);
    let (wake, requests) = mpsc::sync_channel(1);
    std::thread::spawn(move || loop {
        let started = Instant::now();
        if tx.send((started, snapshot())).is_err() {
            break;
        }
        if matches!(
            requests.recv_timeout(Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ) {
            break;
        }
    });
    let mut rail = Rail {
        lang: Lang::from_env(),
        can_fit: fit.is_some(),
        machines,
        read_only,
        agents,
        ..Rail::default()
    };
    let mut frame = Vec::new();
    let mut last = Vec::new();
    let mut dirty = true;
    let mut activated = None;
    let (cols, rows) = terminal::size()?;
    let mut layout = rail.layout(cols, rows, zoom::available());
    loop {
        match rx.try_recv() {
            Ok((started, items)) if activated.is_none_or(|when| started >= when) => {
                match items {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(()),
                    result => rail.replace(result),
                }
                dirty = true;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other(Msg::WorkerStopped.text(rail.lang)))
            }
            _ => {}
        }
        if dirty {
            // crossterm drops a change of size that arrives together with a key, and nobody tells it again.
            let (w, h) = terminal::size()?;
            if (layout.width, layout.height) != (w.into(), h.into()) {
                let _ = wake.try_send(());
                layout = rail.layout(w, h, zoom::available());
                last.clear();
            }
            frame.clear();
            rail.draw(&mut frame, layout)?;
            if frame != last {
                out.write_all(&frame)?;
                out.flush()?;
                std::mem::swap(&mut frame, &mut last);
            }
            dirty = false;
        }
        if !event::poll(Duration::from_millis(30))? {
            continue;
        }
        let event = event::read()?;
        dirty = true;
        if matches!(
            event,
            Event::Key(_)
                | Event::Mouse(event::MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                })
        ) {
            rail.zoom_hint = false;
            rail.error = None;
            rail.notice = None;
        }
        if let Some(apply_fit) = fit {
            let hit = matches!(&event, Event::Mouse(m) if m.row == 0 && (5..9).contains(&m.column) && m.kind == MouseEventKind::Down(MouseButton::Left))
                || (!rail.editing
                    && matches!(&event, Event::Key(k) if k.kind == KeyEventKind::Press && k.code == KeyCode::Char('f')));
            if hit && layout.zoom_at.is_some() {
                match apply_fit() {
                    Ok(note) => rail.notice = Some(note),
                    Err(e) => rail.error = Some(e.to_string()),
                }
                continue;
            }
        }
        if !rail.editing || matches!(event, Event::Mouse(_)) {
            let change = match event {
                Event::Mouse(m)
                    if m.kind == MouseEventKind::Down(MouseButton::Left) && m.row == 0 =>
                {
                    layout
                        .zoom_at
                        .and_then(|x| usize::from(m.column).checked_sub(x))
                        .and_then(zoom::button)
                }
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Char(c) => zoom::shortcut(c),
                    _ => None,
                },
                _ => None,
            };
            if let Some(change) = change {
                rail.zoom_hint = zoom::apply(change).is_err();
                continue;
            }
        }
        let action = match event {
            Event::Resize(w, h) => {
                let _ = wake.try_send(());
                layout = rail.layout(w, h, zoom::available());
                last.clear();
                Action::Redraw
            }
            Event::Key(k) => rail.key(k, layout.page),
            Event::Paste(text) if rail.editing => {
                rail.edit(&text);
                Action::Redraw
            }
            Event::Mouse(m) => match m.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    rail.click(m.column.into(), m.row.into(), layout)
                }
                MouseEventKind::ScrollUp => rail.key(KeyEvent::from(KeyCode::Up), layout.page),
                MouseEventKind::ScrollDown => rail.key(KeyEvent::from(KeyCode::Down), layout.page),
                _ => {
                    dirty = false;
                    continue;
                }
            },
            _ => continue,
        };
        match action {
            Action::Quit => return Ok(()),
            Action::Refresh => {
                let _ = wake.try_send(());
            }
            Action::Open if !read_only && layout.page > 0 && layout.width >= 4 => {
                if let Some(item) = rail.current() {
                    if item.key.is_empty() {
                        rail.error = Some(Msg::WorkspaceUnavailable.text(rail.lang).into());
                        continue;
                    }
                    let key = item.key.clone();
                    match activate(&key) {
                        Ok(()) => {
                            activated = Some(Instant::now());
                            for item in &mut rail.items {
                                item.active = item.key == key;
                            }
                            rail.editing = false;
                            rail.query.clear();
                            rail.resume = Some(key);
                            rail.rebuild();
                            rail.error = None;
                            let _ = wake.try_send(());
                        }
                        Err(e) => {
                            rail.error =
                                Some(failure(rail.lang, Msg::OpenError, Msg::OpenLate, &e));
                        }
                    }
                }
            }
            Action::Launch(key, agent) if !read_only && layout.height >= 3 => {
                match launch(&key, &agent) {
                    Ok(()) => {
                        activated = Some(Instant::now());
                        rail.error = None;
                        let _ = wake.try_send(());
                    }
                    Err(e) => {
                        let what = Msg::NewError.text(rail.lang);
                        rail.error = Some(format!("{what}: {e}"));
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(group: &str, key: &str, active: bool) -> Item {
        Item {
            jobs: None,
            group: group.into(),
            key: key.into(),
            active,
            label: "queen".into(),
            state: "working".into(),
            permission: false,
        }
    }
    fn key(r: &mut Rail, c: KeyCode) -> Action {
        r.key(KeyEvent::from(c), 10)
    }

    #[test]
    fn rail_search_matches_dotted_i() {
        let mut rail = Rail::default();
        rail.replace(Ok(vec![
            item("İnceleme", "first", false),
            item("Other", "second", true),
        ]));
        for query in ["ince", "İNCE", "I\u{307}nce"] {
            rail.query = query.into();
            rail.rebuild();
            assert_eq!(rail.visible, [0], "{query}");
        }
    }

    #[test]
    fn selected_feed_marker_explains_unavailability() {
        for (lang, hint) in [(Lang::En, "Feed unavailable"), (Lang::Tr, "Veri akışı yok")] {
            let mut rail = Rail {
                lang,
                ..Rail::default()
            };
            let mut worker = item("Desk", "desk/1", true);
            worker.label = "? worker".into();
            rail.replace(Ok(vec![worker]));
            let mut frame = Vec::new();
            rail.draw(&mut frame, Layout::new(32, 8, false)).unwrap();
            assert!(String::from_utf8_lossy(&frame).contains(hint));
        }
    }

    #[test]
    fn section_lines_never_activate_or_renumber_a_machine() {
        let mut r = Rail::default();
        for (name, section) in [
            ("desk", "OUR COLONIES"),
            ("lab", "OUTSIDE COLONIES"),
            ("mac", "OUR COLONIES"),
        ] {
            r.machines.push(MachineLink {
                name: name.into(),
                section: Some(section),
                external: name != "desk",
                input: false,
            });
        }
        r.replace(Ok(vec![
            item("desk", "desk/1", true),
            item("lab", "lab/1", false),
            item("mac", "mac/1", false),
        ]));
        let l = r.layout(44, 20, true);
        assert!(matches!(r.click(0, 1, l), Action::Redraw));
        assert!(r.folded.is_empty());
        r.click(6, 3, l);
        assert_eq!(r.current().unwrap().key, "mac/1");
        key(&mut r, KeyCode::Char('2'));
        assert_eq!(r.current().unwrap().key, "lab/1");
        let l = r.layout(30, 7, true);
        r.click(6, 2, l);
        assert_eq!(r.current().unwrap().key, "lab/1");
    }

    #[test]
    fn background_labels_are_distinct_at_both_desk_widths() {
        let mut rail = Rail::default();
        let mut worker = item("Desk", "desk/1", true);
        worker.state = "background".into();
        rail.replace(Ok(vec![worker]));
        for (cols, expected) in [(25, "BG"), (44, "BACKGROUND")] {
            let mut frame = Vec::new();
            rail.draw(&mut frame, Layout::new(cols, 6, false)).unwrap();
            let frame = String::from_utf8_lossy(&frame);
            assert!(frame.contains(expected));
            assert!(!frame.contains("WORKING"));
        }
    }

    #[test]
    fn action_feedback_survives_successful_refresh() {
        let mut r = Rail {
            error: Some("Open: monitor only".into()),
            ..Default::default()
        };
        r.replace(Ok(vec![item("A", "one", true)]));
        let mut frame = vec![];
        r.draw(&mut frame, Layout::new(38, 10, false)).unwrap();
        assert!(String::from_utf8_lossy(&frame).contains("Open: monitor only"));
        r.error = None;
        r.notice = Some("121×34 in 121×43".into());
        r.replace(Ok(vec![item("A", "one", true)]));
        frame.clear();
        r.draw(&mut frame, Layout::new(38, 10, false)).unwrap();
        assert!(String::from_utf8_lossy(&frame).contains("121×34 in 121×43"));
    }

    #[test]
    fn a_server_without_an_answer_is_named_whole_in_the_narrowest_rail() {
        for (lang, reading, opening) in [
            (Lang::En, "No answer. Retrying.", "No answer. Try Enter."),
            (Lang::Tr, "Yanıt yok. Deneniyor.", "Yanıt yok. Enter: aç"),
        ] {
            let mut r = Rail {
                lang,
                ..Default::default()
            };
            let shown = |r: &mut Rail| {
                let mut frame = vec![];
                r.draw(&mut frame, Layout::new(21, 10, false)).unwrap();
                String::from_utf8(frame).unwrap()
            };
            let late = || io::Error::new(io::ErrorKind::TimedOut, "tmux client timed out");
            r.replace(Err(late()));
            assert!(shown(&mut r).contains(reading));
            r.replace(Ok(vec![item("A", "one", true)]));
            assert!(!shown(&mut r).contains(reading));
            r.error = Some(failure(lang, Msg::OpenError, Msg::OpenLate, &late()));
            assert!(shown(&mut r).contains(opening));
            // Every other failure keeps its own words.
            let gone = io::Error::other("Pane unavailable");
            let other = failure(lang, Msg::OpenError, Msg::OpenLate, &gone);
            assert!(other.ends_with(": Pane unavailable"), "{other}");
        }
    }

    #[test]
    fn compact_job_badge_leaves_space_for_the_agent_name() {
        assert_eq!(job_badge(Lang::En, Some(3), 14), "3◆");
        assert_eq!(job_badge(Lang::En, Some(3), 20), " 3 JOBS ");
        assert_eq!(job_badge(Lang::En, Some(0), 20), "");
        assert_eq!(job_badge(Lang::Tr, Some(3), 18), " 3 İŞ ");
    }

    #[test]
    fn four_hosts_fold_independently_without_opening_a_terminal() {
        let mut r = Rail::default();
        let names = ["desk", "mac", "lab", "build"];
        let snapshot = || {
            names
                .iter()
                .map(|name| item(name, &format!("{name}/0"), *name == "mac"))
                .collect()
        };
        r.machines = names
            .iter()
            .map(|name| MachineLink {
                section: None,
                name: name.to_string(),
                external: *name != "desk",
                input: true,
            })
            .collect();
        r.replace(Ok(snapshot()));
        let layout = r.layout(44, 16, true);
        assert!(matches!(r.click(0, 3, layout), Action::Redraw));
        assert_eq!(r.current().unwrap().key, "mac/0");
        assert!(matches!(key(&mut r, KeyCode::Char('c')), Action::Redraw));
        r.replace(Ok(snapshot()));
        let narrow = r.layout(25, 9, true);
        let mut frame = vec![];
        r.draw(&mut frame, narrow).unwrap();
        assert_eq!(r.visible, [0, 3]);
        assert_eq!(String::from_utf8_lossy(&frame).matches('▸').count(), 2);
        assert!(matches!(r.click(1, 3, narrow), Action::Redraw));
        assert_eq!(r.current().unwrap().key, "lab/0");
        assert_eq!(r.visible, [0, 2, 3]);
        key(&mut r, KeyCode::Char('C'));
        assert!(r.current().is_none());
        key(&mut r, KeyCode::Char('4'));
        assert_eq!(r.visible, [3]);
        key(&mut r, KeyCode::Char('a'));
        assert_eq!(r.visible.len(), 4);
        assert_eq!(r.current().unwrap().key, "build/0");
    }

    #[test]
    fn three_machine_shortcuts_survive_zoom_and_never_attach() {
        let mut r = Rail::default();
        let mut entries = Vec::new();
        for (index, name) in ["desk", "mac", "lab"].into_iter().enumerate() {
            r.machines.push(MachineLink {
                section: None,
                name: name.into(),
                external: index > 0,
                input: index < 2,
            });
            for i in 0..23 {
                entries.push(item(name, &format!("{name}/{i}"), false));
            }
        }
        r.replace(Ok(entries));
        for width in [44, 25, 32, 44] {
            let l = r.layout(width, 12, true);
            assert_eq!(l.first, 4);
            assert_eq!(l.zoom_at, Some(width as usize - zoom::WIDTH));
            assert!(matches!(key(&mut r, KeyCode::Char('3')), Action::Redraw));
            assert_eq!(r.current().unwrap().key, "lab/0");
            let mut buf = Vec::new();
            r.draw(&mut buf, l).unwrap();
            let frame = String::from_utf8_lossy(&buf);
            assert!(frame.contains("Host") && frame.contains("External RO"));
            assert!(frame.contains("desk") && frame.contains("mac") && frame.contains("lab"));
            assert!(matches!(r.click(5, 2, l), Action::Redraw));
            assert_eq!(r.current().unwrap().key, "mac/0");
            key(&mut r, KeyCode::Char('/'));
            key(&mut r, KeyCode::Char('1'));
            assert_eq!(r.query, "1");
            assert!(matches!(r.click(5, 1, l), Action::Redraw));
            assert_eq!(r.current().unwrap().key, "desk/0");
        }
        assert_eq!(r.layout(25, 4, true).first, 1);
    }

    #[test]
    fn the_question_mark_shows_only_the_keys_that_work_here() {
        for lang in [Lang::En, Lang::Tr] {
            let mut r = Rail {
                lang,
                agents: vec!["claude".into()],
                ..Default::default()
            };
            r.replace(Ok(vec![item("A", "$1/%1", true)]));
            let shown = |r: &mut Rail, rows| {
                let mut frame = vec![];
                r.draw(&mut frame, Layout::new(21, rows, false)).unwrap();
                plain(&frame).join("\n")
            };
            assert!(matches!(key(&mut r, KeyCode::Char('?')), Action::Redraw));
            let page = shown(&mut r, 24);
            let new = Msg::RailHelpAgent.text(lang).split('\t').nth(1).unwrap();
            assert!(page.contains("F9 F10"), "{page}");
            assert!(page.contains(&new[..8]), "{page}");
            shown(&mut r, 3);
            // The key that closes the page does nothing else, also not q.
            assert!(matches!(key(&mut r, KeyCode::Char('q')), Action::Redraw));
            assert!(!shown(&mut r, 24).contains("F9 F10"));
            key(&mut r, KeyCode::Char('?'));
            assert!(matches!(
                r.click(5, 2, Layout::new(21, 24, false)),
                Action::Redraw
            ));
            assert!(!r.help);
            // In search it is a sign like any other.
            key(&mut r, KeyCode::Char('/'));
            key(&mut r, KeyCode::Char('?'));
            assert!(!r.help && r.query == "?");
            key(&mut r, KeyCode::Esc);
            // Who may only look reads no key that types or starts something.
            r.read_only = true;
            let keys: Vec<_> = r.help_lines().iter().map(|line| line.0).collect();
            assert!(
                !keys
                    .iter()
                    .any(|k| k.contains("F9") || *k == "N" || *k == "Enter"),
                "{keys:?}"
            );
        }
    }

    #[test]
    fn navigation_does_not_clip_the_exit_key() {
        for width in 21..=80 {
            let hint = navigation_hint(Lang::En, width);
            assert!(hint.contains("Open") && hint.ends_with("q Quit"));
            assert!(hint.chars().count() <= width);
            if width >= 32 {
                assert!(hint.contains("Enter") && hint.contains("F10"));
            }
            let hint = navigation_hint(Lang::Tr, width);
            assert!(hint.contains("Aç") && hint.ends_with("q Çık"));
            assert!(hint.chars().count() <= width);
        }
    }

    #[test]
    fn roomy_rail_preserves_totals_and_new_search_resets_the_filter() {
        let mut r = Rail::default();
        let mut second = item("A", "two", false);
        second.jobs = Some(3);
        second.state = "blocked".into();
        r.replace(Ok(vec![item("A", "one", true), second]));
        let mut frame = vec![];
        r.draw(&mut frame, Layout::new(34, 12, false)).unwrap();
        let text = String::from_utf8_lossy(&frame);
        assert!(text.contains("1 working  0 standby  1 need help"));
        assert!(text.contains("JOB  Background tasks: 3"));
        r.read_only = true;
        key(&mut r, KeyCode::Char('/'));
        key(&mut r, KeyCode::Char('x'));
        key(&mut r, KeyCode::Enter);
        assert!(r.visible.is_empty());
        key(&mut r, KeyCode::Char('/'));
        assert!(r.query.is_empty());
        assert_eq!(r.visible.len(), 2);
    }

    #[test]
    fn startup_does_not_claim_an_empty_roster() {
        let mut rail = Rail::default();
        let mut frame = vec![];
        rail.draw(&mut frame, Layout::new(38, 20, false)).unwrap();
        assert!(!String::from_utf8_lossy(&frame).contains("No terminals"));
        rail.replace(Ok(vec![]));
        frame.clear();
        rail.draw(&mut frame, Layout::new(38, 20, false)).unwrap();
        let visible = String::from_utf8_lossy(&frame);
        assert!(visible.contains("No terminals"));
    }
    #[test]
    fn clicks_skip_headings_and_target_opaque_keys_after_grouping() {
        let mut r = Rail::default();
        r.replace(Ok(vec![
            item("A", "one", true),
            item("B", "two", false),
            item("A", "three", false),
        ]));
        let l = Layout::new(30, 10, true);
        let mut buf = Vec::new();
        r.draw(&mut buf, l).unwrap();
        assert!(String::from_utf8_lossy(&buf).contains("WORKING"));
        assert!(matches!(r.click(5, 1, l), Action::Redraw));
        assert!(matches!(r.click(5, 3, l), Action::Open));
        assert_eq!(r.current().unwrap().key, "three");
        assert!(matches!(r.click(5, 4, l), Action::Redraw));
        assert!(matches!(r.click(5, 5, l), Action::Open));
        assert_eq!(r.current().unwrap().key, "two");
        assert!(matches!(r.click(5, 9, l), Action::Redraw));
    }

    #[test]
    fn monitor_enter_keeps_filter_and_returns_to_navigation() {
        let mut r = Rail {
            read_only: true,
            ..Default::default()
        };
        r.replace(Ok(vec![item("A", "one", false), item("B", "two", false)]));
        key(&mut r, KeyCode::Char('/'));
        key(&mut r, KeyCode::Char('t'));
        assert!(matches!(key(&mut r, KeyCode::Enter), Action::Redraw));
        assert!(!r.editing);
        assert_eq!(r.query, "t");
        assert!(matches!(key(&mut r, KeyCode::Char('q')), Action::Quit));
    }

    #[test]
    fn typing_q_in_search_is_literal_and_stale_items_cannot_open() {
        let mut r = Rail::default();
        r.replace(Ok(vec![item("A", "one", true), item("B", "two", false)]));
        key(&mut r, KeyCode::Down);
        key(&mut r, KeyCode::Char('/'));
        assert!(matches!(key(&mut r, KeyCode::Char('q')), Action::Redraw));
        assert_eq!(r.query, "q");
        assert_eq!(r.current().unwrap().key, "two");
        r.replace(Err(io::Error::other("offline")));
        assert!(r.current().is_none());
        r.replace(Ok(vec![item("B", "two", false), item("A", "one", true)]));
        key(&mut r, KeyCode::Esc);
        assert_eq!(r.current().unwrap().key, "two");
        assert!(matches!(key(&mut r, KeyCode::Char('q')), Action::Quit));
    }

    #[test]
    fn rail_fits_decomposed_labels_at_the_edge() {
        assert_eq!(fit("I\u{307}stanbul", 1), "I\u{307}");
        assert_eq!(fit("c\u{327}ay", 4), "c\u{327}ay ");
        assert_eq!(fit("\u{301}x\u{200f}y", 2), "xy");
    }

    #[test]
    fn compact_viewport_keeps_selected_pane_clickable() {
        let mut r = Rail::default();
        r.replace(Ok(vec![item("A", "one", false), item("B", "two", true)]));
        let l = Layout::new(12, 3, true);
        r.draw(&mut Vec::new(), l).unwrap();
        assert_eq!(l.zoom_at, None);
        assert!(matches!(r.click(5, 1, l), Action::Open));
        assert_eq!(r.current().unwrap().key, "two");
        assert_eq!(fit("北\x1b\u{202e}z", 4), "北 z");
        assert_eq!(Layout::new(30, 8, true).zoom_at, Some(14));
    }

    #[test]
    fn an_offline_placeholder_shows_the_last_seen_time_in_full() {
        // #148: at the widest desk rail the badge cut the label after 28 cells.
        let mut r = Rail::default();
        let mut gone = item("mac · timeout", "mac/-", false);
        gone.label = "No connection · last seen 03:41Z".into();
        gone.state = "offline".into();
        r.replace(Ok(vec![gone, item("desk", "desk/0", false)]));
        let mut frame = vec![];
        r.draw(&mut frame, Layout::new(44, 12, false)).unwrap();
        let text = String::from_utf8_lossy(&frame);
        assert!(text.contains("mac · timeout"));
        assert!(text.contains("No connection · last seen 03:41Z"));
        assert!(!text.contains("OFFLINE") && text.contains("WORKING"));
    }

    #[test]
    fn large_n_picks_an_agent_for_the_selected_pane_only_where_input_is_allowed() {
        let mut r = Rail {
            agents: vec!["claude".into(), "codex".into()],
            ..Default::default()
        };
        r.replace(Ok(vec![
            item("A", "$1/%1", true),
            item("A", "$1/%2", false),
        ]));
        key(&mut r, KeyCode::Down);
        assert!(matches!(key(&mut r, KeyCode::Char('N')), Action::Redraw));
        let l = Layout::new(21, 6, false);
        let mut frame = vec![];
        r.draw(&mut frame, l).unwrap();
        assert!(String::from_utf8_lossy(&frame).contains(" New [claude]  codex "));
        // The list keys move the choice, not the pane, and a refresh cannot retarget the launch.
        key(&mut r, KeyCode::Down);
        r.replace(Ok(vec![item("A", "$1/%1", true)]));
        match key(&mut r, KeyCode::Enter) {
            Action::Launch(pane, agent) => {
                assert_eq!((pane.as_str(), agent.as_str()), ("$1/%2", "codex"));
            }
            _ => panic!("Enter starts the chosen agent"),
        }
        assert!(r.picker.is_none());
        // Any other key, or a click, closes the picker without quitting or opening a pane.
        key(&mut r, KeyCode::Char('N'));
        assert!(matches!(key(&mut r, KeyCode::Char('q')), Action::Redraw));
        key(&mut r, KeyCode::Char('N'));
        assert!(matches!(r.click(5, 2, l), Action::Redraw));
        assert!(r.picker.is_none());
        assert!(matches!(r.click(5, 2, l), Action::Open));
        // In search N is a letter. Read-only rails and rails without agents ignore the key.
        key(&mut r, KeyCode::Char('/'));
        key(&mut r, KeyCode::Char('N'));
        assert_eq!(r.query, "N");
        key(&mut r, KeyCode::Esc);
        r.read_only = true;
        key(&mut r, KeyCode::Char('N'));
        assert!(r.picker.is_none());
        r.read_only = false;
        r.agents.clear();
        key(&mut r, KeyCode::Char('N'));
        assert!(r.picker.is_none());
    }

    // Screen rows as plain text: CSI sequences dropped, a cursor move starts a row.
    fn plain(frame: &[u8]) -> Vec<String> {
        let text = String::from_utf8_lossy(frame);
        let mut rows: Vec<String> = Vec::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // ESC [ parameters final. Parameters are digits and ';'.
                let last = chars.by_ref().skip(1).find(|c| ('@'..='~').contains(c));
                if last == Some('H') {
                    rows.push(String::new());
                }
            } else if let Some(row) = rows.last_mut() {
                row.push(c);
            }
        }
        rows
    }

    #[test]
    fn small_n_shows_who_needs_the_person_and_starts_nothing() {
        let mut r = Rail {
            agents: vec!["claude".into()],
            ..Default::default()
        };
        let with = |state: &str, key: &str| {
            let mut one = item("A", key, false);
            one.state = state.into();
            one
        };
        r.replace(Ok(vec![
            with("working", "$1/%1"),
            with("blocked", "$1/%2"),
            with("idle", "$1/%3"),
            with("done", "$1/%4"),
        ]));
        assert!(matches!(key(&mut r, KeyCode::Char('n')), Action::Redraw));
        assert!(r.picker.is_none());
        let shown = |r: &Rail| {
            r.visible
                .iter()
                .map(|&i| r.items[i].key.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&r), ["$1/%2", "$1/%4"]);
        // Esc takes the search first and then the filter.
        key(&mut r, KeyCode::Char('/'));
        key(&mut r, KeyCode::Esc);
        assert_eq!(r.visible.len(), 2);
        key(&mut r, KeyCode::Esc);
        assert_eq!(r.visible.len(), 4);
        // Nobody waits: that is said, and not that there is no terminal.
        key(&mut r, KeyCode::Char('n'));
        r.replace(Ok(vec![with("working", "$1/%1")]));
        let mut frame = vec![];
        r.draw(&mut frame, Layout::new(38, 8, false)).unwrap();
        let page = plain(&frame).join("\n");
        assert!(
            page.contains("All caught up") && page.contains("Esc All"),
            "{page}"
        );
        // A computer that is away or still connecting, or a session that did not answer: somebody may wait there.
        for (state, name) in [
            ("offline", "west/-"),
            ("unknown", "west/-"),
            ("error", "$2/%7"),
            ("stale", "$2/%7"),
        ] {
            r.replace(Ok(vec![with("working", "$1/%1"), with(state, name)]));
            assert_eq!(shown(&r), [name], "{state}");
            let mut frame = vec![];
            r.draw(&mut frame, Layout::new(38, 8, false)).unwrap();
            let page = plain(&frame).join("\n");
            assert!(!page.contains("All caught up"), "{state}: {page}");
        }
        // An agent of which nothing is known is there, and it was read.
        // So was a computer without terminals.
        r.replace(Ok(vec![with("unknown", "$1/%1"), with("empty", "west/-")]));
        assert!(shown(&r).is_empty());
        // Who may only look can filter, too.
        r.read_only = true;
        key(&mut r, KeyCode::Char('n'));
        assert_eq!(r.visible.len(), 2);
    }

    #[test]
    fn monitor_only_panes_carry_one_mark_after_the_state() {
        // #147: a pane this desk may only watch looked like one it may type into.
        let mut r = Rail::default();
        for (name, input) in [("desk", true), ("mac", false), ("lab", false)] {
            r.machines.push(MachineLink {
                name: name.into(),
                section: None,
                external: name != "desk",
                input,
            });
        }
        let mut scout = item("mac", "mac/0", false);
        scout.label = "scout".into();
        let mut nurse = item("mac", "mac/1", false);
        nurse.label = "nurse".into();
        nurse.state = "idle".into();
        // A placeholder is not a pane and keeps its cells for the label (#148).
        let mut away = item("lab · timeout", "lab/-", false);
        away.label = "away".into();
        away.state = "offline".into();
        r.replace(Ok(vec![item("desk", "desk/0", true), scout, nurse, away]));
        for (cols, typed, watched, idle) in [
            (40, " ●   WORKING ", " ●   WORKING %", " ●   STANDBY %"),
            (26, " ●WORKING", " ●WORKING%", " ●STANDBY %"),
            (16, " ●", " ●%", " ●%"),
        ] {
            let l = r.layout(cols, 16, false);
            let mut frame = Vec::new();
            r.draw(&mut frame, l).unwrap();
            let screen = plain(&frame);
            for (label, tail) in [
                ("queen", typed),
                ("scout", watched),
                ("nurse", idle),
                ("away", " ●"),
            ] {
                let row = screen.iter().find(|row| row.contains(label)).unwrap();
                assert!(row.ends_with(tail), "{cols}: {row:?}");
                assert_eq!(row.chars().count(), usize::from(cols), "{cols}: {row:?}");
            }
            assert_eq!(screen.concat().matches('%').count(), 2, "{cols}");
        }
    }

    #[test]
    fn state_words_are_whole_in_both_languages() {
        // #175: the two full words for an open question may use three extra cells in Turkish.
        for lang in [Lang::En, Lang::Tr] {
            let mut rail = Rail {
                lang,
                ..Default::default()
            };
            let mut items: Vec<Item> = Vec::new();
            for (state, ..) in i18n::STATES {
                let mut one = item("Desk", &format!("desk/{}", items.len()), false);
                one.state = state.into();
                items.push(one);
            }
            rail.replace(Ok(items));
            let mut frame = Vec::new();
            rail.draw(&mut frame, Layout::new(40, 24, false)).unwrap();
            let wide = String::from_utf8_lossy(&frame).into_owned();
            frame.clear();
            rail.draw(&mut frame, Layout::new(25, 24, false)).unwrap();
            let narrow = String::from_utf8_lossy(&frame).into_owned();
            if lang == Lang::Tr {
                assert!(wide.contains("BEKLEMEDE") && wide.contains("ASKIDA"));
                assert!(narrow.contains("BEKLEME") && narrow.contains("ASKIDA"));
            }
            for (state, full, short) in i18n::STATES {
                assert!(wide.contains(&format!("{} ", full.text(lang))), "{state}");
                // English keeps its words. Only Turkish promises a form for 7 cells.
                if lang == Lang::Tr {
                    assert!(narrow.contains(short.text(lang)), "{state}");
                }
            }
            let expected = match lang {
                Lang::En => ["WORKING ", "16 panes", " 1 working  1 standby  2 need help"],
                Lang::Tr => [
                    "ÇALIŞIYOR ",
                    "16 panel",
                    " 1 aktif  1 beklemede  2 bekleyen",
                ],
            };
            for text in expected {
                assert!(wide.contains(text), "{text}");
            }
            assert_eq!(wide.contains("ÇALIŞIYOR"), lang == Lang::Tr);
            assert_eq!(narrow.contains("AKTİF"), lang == Lang::Tr);
        }
    }
}
