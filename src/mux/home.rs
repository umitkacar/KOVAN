//! Compact, read-only session picker. No implicit connection, command or pane creation.
pub(super) mod activity;
pub(super) mod desk;
mod fresh;
use super::{valid_id, Mux, Pane};
use crate::i18n::{Lang, Msg};
use crate::zoom;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode as K, KeyEventKind,
        KeyModifiers, MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthChar;
const NIGHT: u8 = 234;
const SIDE: u8 = 235;
const HOT: u8 = 237;
const TEXT: u8 = 253;
const DIM: u8 = 246;
const HONEY: u8 = 222;
const MINT: u8 = 115;
const SKY: u8 = 111;

struct Space {
    session: String,
    name: String,
    sid: String,
    socket: String,
    mux: Mux,
    panes: Vec<Pane>,
    unavailable: bool,
    /// The panes are the last good read; this scan missed its budget (#11).
    stale: bool,
}
type Snapshot = Vec<Space>;
type Completeness = std::collections::BTreeMap<String, bool>;

/// The spaces, and whether every server that runs was read.
fn read(socket: &[String]) -> io::Result<(Snapshot, bool)> {
    // An absent server is a normal starting point for the interactive picker.
    match inventory(socket) {
        Ok((spaces, complete)) => Ok((spaces, complete.values().all(|whole| *whole))),
        Err(e) if e.kind() == io::ErrorKind::NotConnected => Ok((Vec::new(), true)),
        Err(e) => Err(e),
    }
}

fn scan_with(
    socket: &[String],
    probe: impl Fn(Vec<String>) -> io::Result<Snapshot> + Sync,
) -> io::Result<(Snapshot, Completeness)> {
    let mut found = Vec::new();
    let mut complete = Completeness::new();
    let mut failed = None;
    // Start both probes against the same deadline. Keep display order
    // independent of which server answered first.
    let results = if socket.is_empty() {
        std::thread::scope(|scope| {
            let default = std::thread::Builder::new()
                .spawn_scoped(scope, || probe(vec!["-L".into(), "default".into()]));
            let personal = probe(vec!["-L".into(), "kovan".into()]);
            let default = default.and_then(|handle| {
                handle
                    .join()
                    .map_err(|_| io::Error::other("default server scan stopped"))?
            });
            vec![("default".into(), default), ("kovan".into(), personal)]
        })
    } else {
        vec![(
            socket.get(1).cloned().unwrap_or_default(),
            probe(socket.to_vec()),
        )]
    };
    for (server, result) in results {
        match result {
            Ok(spaces) => {
                complete.insert(server, spaces.iter().all(|s| !s.unavailable));
                found.extend(spaces);
            }
            Err(e) if !socket.is_empty() => return Err(e),
            // An absent default server is not running, not failed: it is left out of the map.
            Err(e) if e.kind() == io::ErrorKind::NotConnected => {}
            Err(e) => {
                complete.insert(server, false);
                failed = Some(e);
            }
        }
    }
    if found.is_empty() {
        if let Some(e) = failed {
            return Err(e);
        }
    }
    Ok((found, complete))
}

/// Total time one desk scan may spend reading sessions (#11), `list-sessions` included. Each
/// tmux call also keeps its own 3 s cap.
const SCAN_BUDGET: Duration = Duration::from_secs(2);

/// One session on one server: the socket arguments joined, and the session ID.
type SessionKey = (String, String);

/// The last complete pane list of every session, for a scan that misses the budget (#11).
fn last_good() -> &'static std::sync::Mutex<std::collections::BTreeMap<SessionKey, Vec<Pane>>> {
    static LAST: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<SessionKey, Vec<Pane>>>,
    > = std::sync::OnceLock::new();
    LAST.get_or_init(Default::default)
}

/// Sessions whose read from an earlier scan is still running: they get no second reader.
fn in_flight() -> &'static std::sync::Mutex<std::collections::BTreeSet<SessionKey>> {
    static BUSY: std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeSet<SessionKey>>> =
        std::sync::OnceLock::new();
    BUSY.get_or_init(Default::default)
}

/// Marks a session as being read; dropping it frees the session for the next scan.
struct Release(SessionKey);

impl Drop for Release {
    fn drop(&mut self) {
        if let Ok(mut busy) = in_flight().lock() {
            busy.remove(&self.0);
        }
    }
}

/// Runs every job on its own thread and returns the results in job order. A job that has not
/// finished when the deadline passes, or whose thread could not start, is `None`.
fn gather<T: Send + 'static>(
    jobs: Vec<impl FnOnce() -> T + Send + 'static>,
    deadline: Instant,
) -> Vec<Option<T>> {
    let (tx, rx) = mpsc::channel();
    let count = jobs.len();
    let mut left = 0;
    for (index, job) in jobs.into_iter().enumerate() {
        let tx = tx.clone();
        let started = std::thread::Builder::new()
            .name("kovan-scan".into())
            .spawn(move || {
                let _ = tx.send((index, job()));
            });
        if started.is_ok() {
            left += 1;
        }
    }
    drop(tx);
    let mut out: Vec<Option<T>> = (0..count).map(|_| None).collect();
    while left > 0 {
        let wait = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok((index, value)) => {
                out[index] = Some(value);
                left -= 1;
            }
            Err(_) => break,
        }
    }
    out
}

/// What the rail shows for one session: fresh panes, the last good panes marked stale when the
/// read missed the budget or got no whole answer, or nothing and unavailable. Returns (panes, unavailable, stale).
fn scan_result<T: Clone>(
    read: Option<io::Result<Vec<T>>>,
    cached: Option<&Vec<T>>,
) -> (Vec<T>, bool, bool) {
    match (read, cached) {
        (Some(Ok(panes)), _) => (panes, false, false),
        (Some(Err(e)), Some(panes)) if e.kind() == io::ErrorKind::TimedOut => {
            (panes.clone(), false, true)
        }
        (Some(Err(_)), _) | (None, None) => (Vec::new(), true, false),
        (None, Some(panes)) => (panes.clone(), false, true),
    }
}

/// One session after a scan: its key, name, mux, panes, and the unavailable and stale flags.
type SessionRead = (SessionKey, String, Mux, Vec<Pane>, bool, bool);

/// #11: reads sessions in parallel under one deadline. A session that misses it keeps its last
/// good panes, marked stale; one still being read from an earlier scan gets no second reader.
/// `read` is `Mux::list` in production; a test passes a reader it can slow down.
fn read_sessions<R>(
    named: Vec<(SessionKey, String, Mux)>,
    read: R,
    deadline: Instant,
) -> Vec<SessionRead>
where
    R: Fn(&Mux) -> io::Result<Vec<Pane>> + Clone + Send + 'static,
{
    let mut jobs = Vec::new();
    let mut slots = Vec::new();
    for (key, _, mux) in &named {
        let fresh = in_flight()
            .lock()
            .map(|mut busy| busy.insert(key.clone()))
            .unwrap_or(false);
        if !fresh {
            slots.push(None);
            continue;
        }
        slots.push(Some(jobs.len()));
        // The guard frees the session when the job ends, or when its thread never starts.
        let (release, mux, read) = (Release(key.clone()), mux.clone(), read.clone());
        jobs.push(move || {
            let result = read(&mux);
            if let (Ok(panes), Ok(mut last)) = (&result, last_good().lock()) {
                last.insert(release.0.clone(), panes.clone());
            }
            drop(release);
            result
        });
    }
    let mut reads = gather(jobs, deadline);
    let mut out = Vec::new();
    for ((key, name, mux), slot) in named.into_iter().zip(slots) {
        let result = slot.and_then(|i| reads[i].take());
        let cached = last_good()
            .lock()
            .ok()
            .and_then(|last| last.get(&key).cloned());
        let (panes, unavailable, stale) = scan_result(result, cached.as_ref());
        out.push((key, name, mux, panes, unavailable, stale));
    }
    out
}

/// The sessions of one server: ID and name.
type Names = Vec<(String, String)>;

/// The sessions of a server for this scan, and whether the server left the question unanswered.
/// A server that stands still keeps the sessions it had. One that has ended, or refuses, has none.
fn known_sessions(server: &str, listed: io::Result<Names>) -> io::Result<(Names, bool)> {
    static LAST: std::sync::Mutex<std::collections::BTreeMap<String, Names>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    let Ok(mut last) = LAST.lock() else {
        return listed.map(|names| (names, false));
    };
    match listed {
        Ok(names) => {
            last.insert(server.to_owned(), names.clone());
            Ok((names, false))
        }
        Err(e) if e.kind() == io::ErrorKind::TimedOut => match last.get(server) {
            Some(names) if !names.is_empty() => Ok((names.clone(), true)),
            _ => Err(e),
        },
        Err(e) => {
            last.remove(server);
            Err(e)
        }
    }
}

/// The last good panes of each session, without a question to its server.
fn unanswered(named: Vec<(SessionKey, String, Mux)>) -> Vec<SessionRead> {
    let last = last_good().lock().ok();
    named
        .into_iter()
        .map(|(key, name, mux)| {
            let cached = last.as_ref().and_then(|last| last.get(&key));
            let (panes, unavailable, stale) = scan_result(None, cached);
            (key, name, mux, panes, unavailable, stale)
        })
        .collect()
}

fn inventory(socket: &[String]) -> io::Result<(Snapshot, Completeness)> {
    let deadline = Instant::now() + SCAN_BUDGET;
    scan_with(socket, |args| {
        let mut found = Vec::new();
        let scan = Mux {
            socket: args.clone(),
            anchor: None,
        };
        let left = deadline.saturating_duration_since(Instant::now());
        let sessions = scan.query_with_timeout(
            &[
                "-N",
                "list-sessions",
                "-F",
                "#{session_id} #{s/[\x01-\x1f\x7f]/ /:session_name}",
            ],
            left.max(Duration::from_millis(200)),
        );
        let server = args.join(" ");
        let listed = sessions.map(|text| {
            text.lines()
                .filter_map(|line| line.split_once(' '))
                .filter(|(sid, _)| valid_id(sid, '$'))
                .map(|(sid, name)| (sid.to_owned(), name.to_owned()))
                .collect()
        });
        let (names, still) = known_sessions(&server, listed)?;
        let named = names
            .into_iter()
            .map(|(sid, name)| {
                let mux = Mux {
                    socket: args.clone(),
                    anchor: Some(format!("{sid}:")),
                };
                ((server.clone(), sid), name, mux)
            })
            .collect();
        let read = if still {
            unanswered(named)
        } else {
            read_sessions(named, |mux: &Mux| mux.list(), deadline)
        };
        for (key, name, mux, panes, unavailable, stale) in read {
            found.push(Space {
                session: name.clone(),
                name,
                sid: key.1,
                socket: args[1].clone(),
                mux,
                unavailable,
                stale,
                panes,
            });
        }
        Ok(found)
    })
}

pub(super) fn pretty(p: &Pane) -> String {
    // A name that ends in the ID is one that KOVAN made up. Every other one is `@kovan-name`, and it counts for a shell, too.
    if p.name.ends_with(&format!(" {}", p.id)) {
        let raw = p
            .window
            .split_once(' ')
            .map_or(p.window.as_str(), |(_, v)| v);
        let label = raw
            .split_once('-')
            .filter(|(pre, _)| pre.starts_with('T') && pre[1..].parse::<u32>().is_ok())
            .map_or(raw, |(_, s)| s);
        if !label.trim().is_empty() {
            return label.into();
        }
    }
    p.name.clone()
}
fn badge(p: &Pane) -> (&str, u8) {
    match activity::label(&p.state, p.activity.work_mode) {
        "background" => ("background", 183),
        "waiting" => ("waiting", 222),
        "idle" => ("idle", MINT),
        "working" => ("working", SKY),
        "blocked" => ("blocked", 215),
        "done" => ("done", 183),
        "down" => ("down", 210),
        _ if p.agent.is_none() => ("shell", DIM),
        _ => ("unknown", DIM),
    }
}

fn fit(text: &str, mut width: usize) -> String {
    // Keep accents on the preceding cell, including at the right edge.
    // A leading mark would instead modify the adjacent column.
    static ACCENT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[\p{Mn}--\p{Variation_Selector}]").unwrap()
    });
    let mut result = String::new();
    for c in text.chars() {
        if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
            continue;
        }
        let cells = c.width().unwrap_or(0);
        if cells == 0 {
            if !result.is_empty() && ACCENT.is_match(c.encode_utf8(&mut [0; 4])) {
                result.push(c);
            }
            continue;
        }
        if cells > width {
            break;
        }
        width -= cells;
        result.push(c)
    }
    result.push_str(&" ".repeat(width));
    result
}
fn cells(text: &str) -> usize {
    text.chars().filter_map(|c| c.width()).sum()
}

/// One row of a list without a workspace column. The name of the pane tells the rows apart,
/// so a long workspace is cut first; its number stays, because the keys 0–9 filter by it.
fn row_name(id: &str, number: usize, workspace: &str, name: &str, room: usize) -> String {
    let short = format!("{id} {number} / {name}");
    let left = room.saturating_sub(cells(&short) + 1);
    if cells(workspace) <= left {
        format!("{id} {number} {workspace} / {name}")
    } else if left > 1 {
        let part = fit(workspace, left - 1);
        format!("{id} {number} {}… / {name}", part.trim_end())
    } else {
        short
    }
}

struct Canvas {
    bytes: Vec<u8>,
    width: usize,
    height: usize,
}
impl Canvas {
    fn put(
        &mut self,
        (x, y): (usize, usize),
        n: usize,
        text: &str,
        fg: u8,
        bg: u8,
        bold: bool,
    ) -> io::Result<()> {
        if x >= self.width || y >= self.height || n == 0 {
            return Ok(());
        }
        let part = fit(text, n.min(self.width - x))
            .with(Color::AnsiValue(fg))
            .on(Color::AnsiValue(bg));
        queue!(
            self.bytes,
            MoveTo(x as u16, y as u16),
            Print(if bold { part.bold() } else { part })
        )
    }
}
#[derive(Default)]
struct Home {
    data: Snapshot,
    group: Option<(String, String, String)>,
    selected: usize,
    offset: usize,
    query: String,
    editing: bool,
    ssh: Option<String>,
    /// The questions for a new agent, while they stand.
    fresh: Option<fresh::Fresh>,
    preview: bool,
    help: bool,
    note: String,
    active_only: bool,
    scan_failed: bool,
    /// No reading has come in yet: an empty list says nothing about the sessions.
    reading: bool,
    /// The STALE row that somebody wanted to open: Home says what is known and names the way.
    still: Option<RowKey>,
    /// That row, while the next key or click is handled.
    asked: Option<RowKey>,
    lang: Lang,
}
/// Below this many rows the left column has no place for all four actions.
const SHORT: usize = 10;
/// One pane on one server: its socket, session ID and pane ID.
type RowKey = (String, String, String);
fn row_key(s: &Space, p: &Pane) -> RowKey {
    (s.socket.clone(), s.sid.clone(), p.id.clone())
}
impl Home {
    /// No question stands in the last row that takes the keys for itself.
    fn asks_nothing(&self) -> bool {
        self.ssh.is_none() && self.fresh.is_none()
    }

    fn filtered(&self) -> Vec<(usize, usize)> {
        let mut rows = Vec::new();
        let q = crate::i18n::search_text(&self.query);
        for (i, s) in self.data.iter().enumerate() {
            if self.group.as_ref().is_some_and(|(sock, id, label)| {
                sock != &s.socket || id != &s.sid || label != &s.name
            }) {
                continue;
            }
            for (j, p) in s.panes.iter().enumerate() {
                if self.active_only && !matches!(p.state.as_str(), "blocked" | "done" | "down") {
                    continue;
                }
                if !q.is_empty()
                    && ![
                        s.name.as_str(),
                        &p.name,
                        &p.window,
                        &p.task,
                        &p.id,
                        badge(p).0,
                        p.agent.as_deref().unwrap_or(""),
                    ]
                    .iter()
                    .any(|x| crate::i18n::search_text(x).contains(&q))
                    && !self.says(s, p, &q)
                {
                    continue;
                }
                rows.push((i, j));
            }
        }
        rows
    }
    /// Whether the state of this pane is shown with these words. Only the words of the screen fold the dotless i.
    fn says(&self, s: &Space, p: &Pane, query: &str) -> bool {
        let code = crate::i18n::shown(badge(p).0, crate::i18n::is_permission(&p.state, &p.detail));
        let word = if s.stale {
            Some(Msg::Stale.text(self.lang))
        } else {
            crate::i18n::panel_label(code, self.lang, usize::MAX)
        };
        word.is_some_and(|word| crate::i18n::search_text(word).contains(&query.replace('ı', "i")))
    }
    fn current(&self) -> Option<(&Space, &Pane)> {
        let (i, j) = *self.filtered().get(self.selected)?;
        Some((&self.data[i], &self.data[i].panes[j]))
    }
    /// Open the selected pane: the one action behind Enter and `o`, in the
    /// list and in the search line alike. For a STALE row it says first that
    /// the screen may stay blank until tmux gives up. The server can also be
    /// only slow, so the next Enter on the same row tries all the same.
    fn open_current(&mut self) -> Option<Open> {
        let (s, p) = self.current()?;
        let open = Open::Attach(s.mux.clone(), s.sid.clone(), p.id.clone());
        let key = row_key(s, p);
        if s.stale && self.asked.as_ref() != Some(&key) {
            self.still = Some(key);
            return None;
        }
        Some(open)
    }
    /// True when Enter in the search line opens a pane: a search was typed
    /// and the selection is on a match. Blanks alone are not a search: a
    /// single space matches nearly every pane ("0 project", "claude %1").
    fn search_opens(&self) -> bool {
        !self.query.trim().is_empty() && self.current().is_some()
    }
    /// One key while the search line is being typed (#74). Typing filters
    /// and selects the first match; Up and Down move among the matches; one
    /// Enter applies the filter and opens the selected match. An empty search
    /// or one without a match only leaves the search line.
    fn search_key(&mut self, code: K) -> Option<Open> {
        let last = self.filtered().len().saturating_sub(1);
        match code {
            K::Esc => {
                self.editing = false;
                self.query.clear();
            }
            K::Enter => {
                self.editing = false;
                return if self.search_opens() {
                    self.open_current()
                } else {
                    None
                };
            }
            K::Up => {
                self.selected = self.selected.saturating_sub(1);
                return None;
            }
            K::Down => {
                self.selected = (self.selected + 1).min(last);
                return None;
            }
            K::Char(c) if !c.is_control() && self.query.len() < 100 => self.query.push(c),
            K::Backspace => {
                self.query.pop();
            }
            _ => {}
        }
        self.selected = 0;
        None
    }
    /// A search-line key as the picker handles it: `search_key`, then the
    /// typeahead guard before a pane is opened. `quiet` discards the input
    /// that follows the Enter and tells whether the terminal went quiet. If
    /// it did not, nothing opens and the search line stays, so the stream is
    /// typed into the search instead of running list keys (`q`, `w`, `d`).
    fn search_input(
        &mut self,
        code: K,
        quiet: impl FnOnce() -> io::Result<bool>,
    ) -> io::Result<Option<Open>> {
        let Some(open) = self.search_key(code) else {
            return Ok(None);
        };
        if quiet()? {
            return Ok(Some(open));
        }
        self.editing = true;
        Ok(None)
    }
    fn replace(&mut self, data: Snapshot) {
        let previous = self
            .current()
            .map(|(s, p)| (s.socket.clone(), s.sid.clone(), p.id.clone()));
        self.data = data;
        if self.group.as_ref().is_some_and(|(sock, id, label)| {
            !self
                .data
                .iter()
                .any(|s| &s.socket == sock && &s.sid == id && &s.name == label)
        }) {
            self.group = None
        }
        let rows = self.filtered();
        let prior = previous.and_then(|(sock, sid, id)| {
            rows.iter().position(|&(i, j)| {
                let s = &self.data[i];
                s.socket == sock && s.sid == sid && s.panes[j].id == id
            })
        });
        if prior.is_none() {
            self.preview = false;
        }
        self.selected = prior.unwrap_or(0);
        let still = self.current().filter(|(s, _)| s.stale);
        let still = still.map(|(s, p)| row_key(s, p));
        if self.still != still {
            self.still = None;
        }
    }
    fn choose(&mut self, index: usize) {
        self.group = index
            .checked_sub(1)
            .and_then(|i| self.data.get(i))
            .map(|s| (s.socket.clone(), s.sid.clone(), s.name.clone()));
        self.selected = 0;
        self.offset = 0;
        self.preview = false;
    }
    fn rail(w: usize) -> usize {
        if w >= 68 {
            (w / 5).clamp(19, 26)
        } else {
            0
        }
    }
    fn draw(&mut self) -> io::Result<Vec<u8>> {
        let (w, h) = terminal::size()?;
        self.draw_size(w.into(), h.into())
    }
    fn draw_size(&mut self, w: usize, h: usize) -> io::Result<Vec<u8>> {
        let mut c = Canvas {
            bytes: Vec::new(),
            width: w,
            height: h,
        };
        if w < 40 || h < 9 {
            queue!(c.bytes, terminal::Clear(terminal::ClearType::All))?;
            c.put(
                (0, 0),
                w,
                Msg::HomeSmall.text(self.lang),
                HONEY,
                NIGHT,
                true,
            )?;
            return Ok(c.bytes);
        }
        let lang = self.lang;
        let r = Self::rail(w);
        let x = r;
        let width = w - x;
        let rows = self.filtered();
        let total: usize = self.data.iter().map(|s| s.panes.len()).sum();
        let title = if self.preview {
            Msg::HomePreview
        } else if self.active_only {
            Msg::ShowWaiting
        } else {
            Msg::HomeTerminals
        }
        .text(lang);
        for y in 0..h {
            c.put((0, y), w, "", TEXT, NIGHT, false)?;
            if r > 0 {
                c.put((0, y), r, "", TEXT, SIDE, false)?;
            }
        }
        if r > 0 {
            c.put((0, 0), r, "  ⬢  KOVAN", HONEY, SIDE, true)?;
            c.put((0, 2), r, Msg::HomeWorkspaces.text(lang), DIM, SIDE, true)?;
            for j in 0..=self.data.len().min(h.saturating_sub(10)) {
                let (num, label, count, chosen) = if j == 0 {
                    (
                        "0".to_owned(),
                        Msg::HomeAll.text(lang).to_string(),
                        total,
                        self.group.is_none(),
                    )
                } else {
                    let s = &self.data[j - 1];
                    (
                        j.to_string(),
                        s.name.clone(),
                        s.panes.len(),
                        self.group.as_ref().is_some_and(|(a, b, label)| {
                            *a == s.socket && *b == s.sid && *label == s.name
                        }),
                    )
                };
                let bg = if chosen { HOT } else { SIDE };
                c.put(
                    (0, j + 3),
                    4,
                    &format!(" {num}"),
                    if chosen { HONEY } else { DIM },
                    bg,
                    false,
                )?;
                c.put((4, j + 3), r - 8, &label, TEXT, bg, chosen)?;
                c.put(
                    (r - 4, j + 3),
                    4,
                    &format!("{count:>3}"),
                    if chosen { HONEY } else { DIM },
                    bg,
                    false,
                )?;
            }
            for (i, (key, label)) in [
                ("N", Msg::HomeNew),
                ("s", Msg::HomeSsh),
                ("w", Msg::HomeShell),
                ("d", Msg::HomeDemo),
            ]
            .iter()
            .enumerate()
            .skip(usize::from(h < SHORT))
            {
                c.put((0, h - 6 + i), 4, &format!(" {key}"), HONEY, SIDE, true)?;
                c.put((4, h - 6 + i), r - 4, label.text(lang), TEXT, SIDE, false)?;
            }
            c.put(
                (0, h - 1),
                r,
                Msg::HomeShortcuts.text(lang),
                DIM,
                SIDE,
                false,
            )?;
        }
        let heading = if self.preview && width < 66 {
            Msg::HomeReadOnly.text(lang).to_string()
        } else if r == 0 {
            format!(" KOVAN  /  {title}")
        } else {
            format!("  {title}")
        };
        c.put((x, 0), width, &heading, TEXT, SIDE, true)?;
        c.put(
            (w - 10, 0),
            10,
            &format!("{:>3}/{:<3}", rows.len(), total),
            DIM,
            SIDE,
            false,
        )?;
        if zoom_start(w).is_some() && zoom::available() {
            c.put(
                (w - 11 - zoom::WIDTH, 0),
                zoom::WIDTH,
                crate::i18n::zoom_buttons(lang),
                HONEY,
                HOT,
                true,
            )?;
        }
        let height = h - 4;
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        self.offset = self
            .offset
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(height))
            .min(rows.len().saturating_sub(height));
        if self.help {
            for (j, line) in Msg::HomeKeys.text(lang).lines().enumerate() {
                if j + 2 < h - 1 {
                    c.put((x + 2, j + 2), width - 3, line, TEXT, NIGHT, false)?;
                }
            }
        } else if self.preview {
            if let Some((s, p)) = self.current() {
                let open = Msg::HomeOpenButton.text(lang);
                c.put((open_start(w), 1), OPEN, open, NIGHT, HONEY, true)?;
                let content = s
                    .mux
                    .session_rows()
                    .and_then(|raw| {
                        let current = super::parse_inventory(&raw)?
                            .into_iter()
                            .find(|e| e.id == p.id && e.session == s.sid)
                            .ok_or_else(|| io::Error::other("stale pane"))?;
                        s.mux.query(&[
                            "capture-pane",
                            "-p",
                            "-t",
                            &format!("{}:{}.{}", current.session, current.window, current.id),
                        ])
                    })
                    .unwrap_or_else(|_| Msg::HomePaneGone.text(lang).into());
                c.put(
                    (x + 2, 1),
                    width.saturating_sub(OPEN + 5),
                    &format!("{}  /  {}   {}", s.name, pretty(p), p.id),
                    HONEY,
                    NIGHT,
                    false,
                )?;
                let parts: Vec<_> = content.lines().rev().take(h - 4).collect();
                for (j, l) in parts.into_iter().rev().enumerate() {
                    c.put((x + 2, j + 2), width - 3, l, TEXT, NIGHT, false)?;
                }
            }
        } else if rows.is_empty() {
            let hints = if self.reading {
                Msg::Loading
            } else if self.scan_failed {
                Msg::HomeFailed
            } else if self.data.is_empty() {
                Msg::HomeEmpty
            } else {
                Msg::HomeNoMatch
            };
            for (i, line) in hints.text(lang).lines().enumerate() {
                c.put(
                    (x + 3, 2 + i),
                    width - 5,
                    line.trim_start(),
                    if i == 0 { HONEY } else { TEXT },
                    NIGHT,
                    i == 0,
                )?;
            }
        } else {
            let wide = width >= 72;
            let off = if wide { 18 } else { 0 };
            // Keep the bullet and the longest word for an open question inside the state column.
            let state_width = 13.max(Msg::Blocked.text(lang).chars().count() + 2);
            // A narrow list has no room for the program beside the name of the pane.
            let process_width = if width >= 56 { 11 } else { 0 };
            let process_x = w - state_width - process_width;
            let label = width - off - 2 - process_width - state_width;
            let heading = if wide {
                Msg::HomePane
            } else {
                Msg::HomeWorkspacePane
            };
            c.put((x + 2, 2), label, heading.text(lang), DIM, NIGHT, false)?;
            if wide {
                let workspace = Msg::HomeWorkspace.text(lang);
                c.put((x + 2 + label, 2), off, workspace, DIM, NIGHT, false)?;
            }
            let process = Msg::HomeProcess.text(lang);
            c.put((process_x, 2), process_width, process, DIM, NIGHT, false)?;
            c.put(
                (w - state_width, 2),
                state_width,
                Msg::HomeState.text(lang),
                DIM,
                NIGHT,
                false,
            )?;
            for (j, &(i, pidx)) in rows.iter().skip(self.offset).take(height).enumerate() {
                let s = &self.data[i];
                let p = &s.panes[pidx];
                let (state, tint) = if s.stale { ("STALE", HONEY) } else { badge(p) };
                let y = j + 3;
                let selected = j + self.offset == self.selected;
                let bg = if selected { HOT } else { NIGHT };
                c.put((x, y), 2, if selected { "▸" } else { " " }, HONEY, bg, true)?;
                // Workspace numbers match the rail even when multiple sockets
                // have the same session name, pane ID and window label.
                let workspace = format!("{} {}", i + 1, s.name);
                let name = if wide {
                    format!("{} {}", p.id, pretty(p))
                } else {
                    // One cell stays free before the next column.
                    fit(
                        &row_name(&p.id, i + 1, &s.name, &pretty(p), label - 1),
                        label - 1,
                    )
                };
                c.put(
                    (x + 2, y),
                    label,
                    &name,
                    if selected { HONEY } else { TEXT },
                    bg,
                    selected,
                )?;
                if wide {
                    c.put((x + 2 + label, y), off, &workspace, DIM, bg, false)?;
                }
                c.put(
                    (process_x, y),
                    process_width,
                    p.agent
                        .as_deref()
                        .unwrap_or_else(|| p.name.split_whitespace().next().unwrap_or("shell")),
                    DIM,
                    bg,
                    false,
                )?;
                let shown = if s.stale {
                    "stale"
                } else {
                    crate::i18n::shown(state, crate::i18n::is_permission(&p.state, &p.detail))
                };
                let state = crate::i18n::panel_label(shown, lang, state_width - 2).unwrap_or(state);
                c.put(
                    (w - state_width, y),
                    state_width,
                    &format!("● {state}"),
                    tint,
                    bg,
                    false,
                )?;
            }
        }
        let open_action = if rows
            .get(self.selected)
            .is_some_and(|&(i, _)| matches!(self.data[i].socket.as_str(), "kovan" | "kovan-demo"))
        {
            Msg::HomeOpen
        } else {
            Msg::HomeMonitor
        }
        .text(lang);
        let fill = |key: Msg, values: &[&str]| crate::i18n::fill(key.text(lang), values);
        let footer = if self.still.is_some() {
            format!("  {}", Msg::HomeAnyway.text(lang))
        } else if let Some(host) = &self.ssh {
            fill(Msg::HomeSshLine, &[host])
        } else if let Some(fresh) = &self.fresh {
            fresh.line(lang, width)
        } else if self.preview && !self.editing {
            fill(Msg::HomePreviewKeys, &[open_action])
        } else if self.editing || !self.query.is_empty() {
            // The label says what Enter does now: nothing is promised when
            // no row is selected.
            let enter = if self.editing && !self.search_opens() {
                Msg::HomeEnterApply.text(lang)
            } else if rows.is_empty() {
                ""
            } else {
                Msg::HomeEnterOpen.text(lang)
            };
            fill(Msg::HomeSearch, &[&self.query, enter])
        } else if !self.note.is_empty() {
            format!("  {}", self.note)
        } else if rows.is_empty() {
            Msg::HomeEmptyKeys.text(lang).into()
        } else if width < 55 {
            fill(Msg::HomeShortKeys, &[open_action])
        } else {
            fill(Msg::HomeFullKeys, &[open_action])
        };
        c.put((x, h - 1), width, &footer, HONEY, SIDE, false)?;
        Ok(c.bytes)
    }
}

struct Reset;
impl Drop for Reset {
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
enum Open {
    Quit,
    Shell,
    Demo,
    Settings,
    Remote(String),
    /// An agent, a folder and a task: the preview of `kovan launch` asks before it starts.
    Agent(String, String, String),
    Attach(Mux, String, String),
}
/// How long the terminal must stay free of keys after a search Enter before a
/// pane is opened. It covers the second Enter the old two-step search taught.
const SETTLE_QUIET: Duration = Duration::from_millis(250);
/// When keys still arrive after this long, the open is abandoned.
const SETTLE_LIMIT: Duration = Duration::from_secs(2);
/// Discard typeahead before a pane is opened from the search line, so that a
/// second Enter or the rest of a paste does not reach the attached pane.
/// `next(wait)` waits up to `wait` for one event and discards it: `None` when
/// nothing arrived, `Some(true)` for a key, `Some(false)` for anything else
/// (mouse movement and resizes do not extend the wait). Returns true once no
/// key arrived for `quiet`, and false when keys still arrive after `limit`:
/// the caller must then open nothing.
fn settle(
    quiet: Duration,
    limit: Duration,
    mut next: impl FnMut(Duration) -> io::Result<Option<bool>>,
) -> io::Result<bool> {
    let start = Instant::now();
    let mut until = start + quiet;
    loop {
        let now = Instant::now();
        if now >= until {
            return Ok(true);
        }
        match next(until - now)? {
            None => return Ok(true),
            Some(false) => {}
            Some(true) if start.elapsed() >= limit => return Ok(false),
            Some(true) => until = Instant::now() + quiet,
        }
    }
}
/// The terminal as `settle` reads it.
fn discard(wait: Duration) -> io::Result<Option<bool>> {
    if !event::poll(wait)? {
        return Ok(None);
    }
    Ok(Some(matches!(event::read()?, Event::Key(_))))
}
/// Throw away what is typed until the terminal is quiet. False when the keys do not stop.
pub(super) fn typed_out() -> io::Result<bool> {
    settle(SETTLE_QUIET, SETTLE_LIMIT, discard)
}
fn home_key(key: event::KeyEvent) -> Option<K> {
    if matches!(key.code, K::Char(_))
        && key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    Some(key.code)
}

fn picker(socket: Vec<String>, groups: Groups, failure: &str) -> io::Result<Open> {
    terminal::enable_raw_mode()?;
    let _reset = Reset;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, EnableMouseCapture, Hide)?;
    let mut home = Home {
        lang: Lang::from_env(),
        reading: true,
        ..Home::default()
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let (wake, requests) = mpsc::sync_channel(1);
    std::thread::spawn(move || loop {
        let scan = read(&socket).map(|(spaces, whole)| (groups.arrange(spaces), whole));
        if tx.send(scan).is_err() {
            break;
        }
        if matches!(
            requests.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ) {
            break;
        }
    });
    let mut old = Vec::new();
    let mut dirty = true;
    let mut message = failure;
    loop {
        if let Ok(result) = rx.try_recv() {
            home.reading = false;
            match result {
                Ok((snapshot, whole)) => {
                    home.scan_failed = false;
                    // Also when nothing is known of a server that does not answer: it has no row to mark.
                    home.note = if !whole || snapshot.iter().any(|s| s.unavailable) {
                        Msg::HomeUnread.text(home.lang).into()
                    } else {
                        String::new()
                    };
                    home.replace(snapshot);
                }
                Err(_) => {
                    home.scan_failed = true;
                    home.replace(vec![]);
                    home.note.clear();
                }
            }
            dirty = true;
        }
        if dirty {
            if !message.is_empty() {
                home.note = message.to_string();
            }
            let frame = home.draw()?;
            if frame != old {
                out.write_all(&frame)?;
                out.flush()?;
                old = frame;
            }
            dirty = false;
        }
        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        dirty = true;
        let (width, height) = terminal::size()?;
        let page = usize::from(height).saturating_sub(4);
        let last = home.filtered().len().saturating_sub(1);
        let mut rail_action = None;
        let input = event::read()?;
        if matches!(
            input,
            Event::Key(_)
                | Event::Mouse(event::MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                })
        ) {
            home.asked = home.still.take();
            if !message.is_empty() {
                home.note.clear();
                message = "";
            }
        }
        if width < 40 || height < 9 {
            if let Event::Key(k) = input {
                if k.code == K::Char('q')
                    || (k.code == K::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL))
                {
                    return Ok(Open::Quit);
                }
                if let K::Char(ch @ ('-' | '=')) = k.code {
                    if let Some(action) = zoom::shortcut(ch) {
                        let _ = zoom::apply(action);
                    }
                }
            }
            continue;
        }
        if !home.help && !home.editing && home.asks_nothing() && zoom::available() {
            let width = usize::from(width);
            let action = match input {
                Event::Mouse(m)
                    if m.kind == MouseEventKind::Down(MouseButton::Left)
                        && m.row == 0
                        && height >= 9
                        && zoom_start(width).is_some() =>
                {
                    (m.column as usize)
                        .checked_sub(width - 11 - zoom::WIDTH)
                        .and_then(zoom::button)
                }
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    if let K::Char(c) = k.code {
                        zoom::shortcut(c)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(change) = action {
                home.note = if zoom::apply(change).is_err() {
                    Msg::SidebarZoom.text(home.lang).into()
                } else {
                    String::new()
                };
                continue;
            }
        }
        let code = match input {
            Event::Resize(..) => {
                old.clear();
                continue;
            }
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                if k.code == K::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                    return Ok(Open::Quit);
                }
                let Some(code) = home_key(k) else { continue };
                code
            }
            Event::Mouse(m) if !home.help && !home.editing && home.asks_nothing() => {
                let y = m.row as usize;
                let h = usize::from(height);
                match m.kind {
                    MouseEventKind::Down(MouseButton::Left)
                        if home.preview
                            && y == 1
                            && (open_start(width as usize)..open_start(width as usize) + OPEN)
                                .contains(&(m.column as usize)) =>
                    {
                        K::Char('o')
                    }
                    MouseEventKind::ScrollUp => K::Up,
                    MouseEventKind::ScrollDown => K::Down,
                    MouseEventKind::Down(MouseButton::Left)
                        if h >= 9 && usize::from(m.column) < Home::rail(width as usize) =>
                    {
                        if (3..=home.data.len().min(h.saturating_sub(10)) + 3).contains(&y) {
                            home.choose(y - 3);
                            continue;
                        }
                        if (h - 6 + usize::from(h < SHORT)..h - 2).contains(&y) {
                            rail_action = Some(['N', 's', 'w', 'd'][y - (h - 6)]);
                        }
                        if y == h - 1 {
                            rail_action = Some('?');
                        }
                        if let Some(key) = rail_action {
                            K::Char(key)
                        } else {
                            continue;
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left)
                        if !home.preview
                            && y >= 3
                            && y < 3 + page
                            && home.offset + y - 3 < home.filtered().len() =>
                    {
                        home.selected = home.offset + y - 3;
                        K::Enter
                    }
                    _ => continue,
                }
            }
            _ => continue,
        };
        if let Some(host) = &mut home.ssh {
            match code {
                K::Esc => home.ssh = None,
                K::Enter if !host.is_empty() => return Ok(Open::Remote(host.clone())),
                K::Char(c)
                    if host.len() < 254 && (c.is_ascii_alphanumeric() || "._-@".contains(c)) =>
                {
                    host.push(c)
                }
                K::Backspace => {
                    host.pop();
                }
                _ => {}
            }
            continue;
        }
        if let Some(fresh) = &mut home.fresh {
            match fresh.key(code) {
                fresh::Answer::Goes => {}
                fresh::Answer::Left => home.fresh = None,
                fresh::Answer::Asked(agent, folder, task) => {
                    return Ok(Open::Agent(agent, folder, task))
                }
            }
            continue;
        }
        if home.editing {
            // Keys typed after the Enter must not reach the pane about to be
            // attached: pending input is discarded before anything opens (F1).
            let quiet = typed_out;
            if let Some(open) = home.search_input(code, quiet)? {
                return Ok(open);
            }
            continue;
        }
        if home.help {
            home.help = false;
            continue;
        }
        // A preview is a passive surface. Ordinary text must never invoke
        // shell, SSH, demo or quit actions, or reach the pane.
        if home.preview
            && !matches!(
                code,
                K::Enter
                    | K::Esc
                    | K::Char('o')
                    | K::Char('p')
                    | K::Up
                    | K::Down
                    | K::PageUp
                    | K::PageDown
            )
        {
            continue;
        }
        match code {
            K::Char('q') => return Ok(Open::Quit),
            K::Char('w') => return Ok(Open::Shell),
            K::Char('d') => return Ok(Open::Demo),
            // A sentence that falls into Home has a comma, too. What comes behind it reaches no switch.
            K::Char(',') => {
                if typed_out()? {
                    return Ok(Open::Settings);
                }
                // A change of size may have been thrown away with the keys.
                old.clear();
            }
            K::Char('s') => home.ssh = Some(String::new()),
            K::Char('N') => {
                let agents = super::launch::agents();
                if env::var_os("TMUX").is_some() {
                    // Said before the questions and not behind them.
                    home.note = Msg::HomeInsideTmux.text(home.lang).into();
                } else if agents.is_empty() {
                    home.note = Msg::HomeNoAgent.text(home.lang).into();
                } else {
                    home.fresh = Some(fresh::Fresh::new(agents, env::current_dir().ok()));
                }
            }
            K::Char('?') => home.help = true,
            K::Char('o') | K::Enter => {
                if let Some(open) = home.open_current() {
                    return Ok(open);
                }
            }
            K::Char('r') => {
                let _ = wake.try_send(());
            }
            K::Char('p') if !home.filtered().is_empty() => home.preview = !home.preview,
            K::Char('n') => {
                home.active_only = !home.active_only;
                home.preview = false;
                home.selected = 0;
            }
            K::Char('/') => {
                home.preview = false;
                home.editing = true;
            }
            K::Esc if home.preview => home.preview = false,
            K::Esc => {
                home.query.clear();
                home.active_only = false;
                home.choose(0);
            }
            K::Char(c) if c.is_ascii_digit() => home.choose((c as u8 - b'0') as usize),
            K::Up | K::Char('k') => home.selected = home.selected.saturating_sub(1),
            K::Down | K::Char('j') => home.selected = (home.selected + 1).min(last),
            K::PageDown => home.selected = (home.selected + page).min(last),
            K::PageUp => home.selected = home.selected.saturating_sub(page),
            K::Home => home.selected = 0,
            K::End => home.selected = last,
            _ => {}
        }
    }
}

pub(super) fn open(mux: Mux) -> io::Result<()> {
    run(mux, Groups::default(), None)
}
fn run(mux: Mux, groups: Groups, file: Option<&str>) -> io::Result<()> {
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "home requires a terminal; use list for JSON",
        ));
    }
    let mut failure = String::new();
    loop {
        let selection = picker(mux.socket.clone(), groups.clone(), &failure)?;
        // The settings touch no server, so they open inside tmux, too.
        if matches!(selection, Open::Settings) {
            let result = super::settings::screen::open(Lang::from_env());
            failure = result.err().map(|e| e.to_string()).unwrap_or_default();
            continue;
        }
        if env::var_os("TMUX").is_some() && !matches!(selection, Open::Quit) {
            failure = Msg::HomeInsideTmux.text(Lang::from_env()).into();
            continue;
        }
        let local = Mux {
            anchor: None,
            socket: mux.socket.clone(),
        };
        let outcome = match selection {
            Open::Quit | Open::Settings => return Ok(()),
            Open::Demo => local.start("demo", false, true),
            Open::Shell => local.start("main", false, false),
            Open::Remote(host) => crate::extras::remote(&host, "main", false),
            Open::Agent(agent, folder, task) => {
                super::launch::run(&agent, &folder, &[&task]).map(|_| ())
            }
            Open::Attach(target, sid, id) => {
                if target
                    .socket
                    .last()
                    .is_some_and(|s| s == "kovan" || s == "kovan-demo")
                {
                    attach(&target, &sid, &id)
                } else {
                    desk::launch(&target, &sid, &id, file, desk::Mode::Monitor)
                }
            }
        };
        failure = match outcome {
            Ok(()) => String::new(),
            // The server stood still after its last reading.
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                Msg::HomeStill.text(Lang::from_env()).into()
            }
            Err(e) => e.to_string(),
        };
    }
}

fn attach(target: &Mux, sid: &str, id: &str) -> io::Result<()> {
    let failure = |why: Msg| io::Error::other(why.text(Lang::from_env()));
    // Resolve membership immediately before launch. A single full target
    // prevents another client's intervening focus change redirecting input.
    let raw = target.session_rows()?;
    let pane = super::parse_inventory(&raw)?
        .into_iter()
        .find(|row| row.session == sid && row.id == id)
        .ok_or_else(|| failure(Msg::HomeMoved))?;
    if pane.dead {
        return Err(failure(Msg::HomeExited));
    }
    if pane.in_mode {
        return Err(failure(Msg::HomeCopyMode));
    }
    let dest = format!("{}:{}.{}", pane.session, pane.window, pane.id);
    let socket = target.query(&["display-message", "-p", "-t", &dest, "#{socket_path}"])?;
    if desk::managed(&socket) {
        return desk::launch(target, sid, id, None, desk::Mode::Monitor);
    }
    let result = Command::new(crate::core_path())
        .args(&target.socket)
        .args(["attach-session", "-E", "-t", &dest])
        .status()?;
    if result.success() {
        Ok(())
    } else {
        Err(failure(Msg::HomeAttachFailed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocking_session_goes_stale_without_holding_back_the_others() {
        // #11 review D5: through the scan itself. One session blocks for 600 ms on every read.
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let quick = space("default", "$91", "quick");
        let slow = space("default", "$92", "slow");
        let pane = quick.panes[0].clone();
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = {
            let (reads, pane) = (reads.clone(), pane.clone());
            move |mux: &Mux| -> io::Result<Vec<Pane>> {
                if mux.anchor.as_deref() == Some("$92:") {
                    reads.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(600));
                }
                Ok(vec![pane.clone()])
            }
        };
        let named = || {
            vec![
                (
                    ("-L test-11".into(), "$91".into()),
                    "quick".into(),
                    quick.mux.clone(),
                ),
                (
                    ("-L test-11".into(), "$92".into()),
                    "slow".into(),
                    slow.mux.clone(),
                ),
            ]
        };
        let flags = |out: &[SessionRead]| -> Vec<(usize, bool, bool)> {
            out.iter().map(|r| (r.3.len(), r.4, r.5)).collect()
        };
        // First scan: the quick session is fresh; the slow one has nothing yet.
        let started = Instant::now();
        let first = read_sessions(
            named(),
            reader.clone(),
            Instant::now() + Duration::from_millis(150),
        );
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(flags(&first), [(1, false, false), (0, true, false)]);
        // While that read runs, a second scan starts no second reader for it.
        let second = read_sessions(
            named(),
            reader.clone(),
            Instant::now() + Duration::from_millis(50),
        );
        assert_eq!(flags(&second), [(1, false, false), (0, true, false)]);
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        // Once it finished, a scan that misses it again shows its last good read as stale.
        std::thread::sleep(Duration::from_millis(700));
        let third = read_sessions(named(), reader, Instant::now() + Duration::from_millis(150));
        assert_eq!(flags(&third), [(1, false, false), (1, false, true)]);
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        std::thread::sleep(Duration::from_millis(700));
    }

    #[test]
    fn a_server_that_stands_still_keeps_its_sessions_and_one_that_ended_does_not() {
        let still = || Err(io::ErrorKind::TimedOut.into());
        let names = |ids: &[&str]| -> Names {
            ids.iter()
                .map(|id| (id.to_string(), format!("n{id}")))
                .collect()
        };
        let server = "-L test-still";
        // Nothing is known yet: the failure stays a failure.
        let first = known_sessions(server, still());
        assert_eq!(first.unwrap_err().kind(), io::ErrorKind::TimedOut);
        let both = names(&["$1", "$2"]);
        assert_eq!(
            known_sessions(server, Ok(both.clone())).unwrap(),
            (both.clone(), false)
        );
        // Again and again, and never those of another server.
        for _ in 0..3 {
            assert_eq!(
                known_sessions(server, still()).unwrap(),
                (both.clone(), true)
            );
        }
        assert!(known_sessions("-L test-other", still()).is_err());
        // On a busy computer the answer can be cut: that is no answer either.
        let cut = Err(super::super::whole::unanswered());
        assert_eq!(known_sessions(server, cut).unwrap(), (both.clone(), true));
        // It answers again: what it says now counts.
        let one = names(&["$2"]);
        known_sessions(server, Ok(one.clone())).unwrap();
        assert_eq!(known_sessions(server, still()).unwrap(), (one, true));
        // It has ended, or refuses: nothing of it is left for a later question.
        for kind in [io::ErrorKind::NotConnected, io::ErrorKind::PermissionDenied] {
            known_sessions(server, Ok(both.clone())).unwrap();
            let ended = known_sessions(server, Err(kind.into()));
            assert_eq!(ended.unwrap_err().kind(), kind);
            assert!(known_sessions(server, still()).is_err(), "{kind:?}");
        }
    }

    #[test]
    fn a_missed_budget_shows_the_last_good_panes_as_stale() {
        // #11 review D3: a session slower than the budget was blank; it keeps its last read.
        let fresh = scan_result(Some(Ok(vec![1, 2])), Some(&vec![9]));
        assert_eq!(fresh, (vec![1, 2], false, false));
        let late = scan_result(None, Some(&vec![9]));
        assert_eq!(late, (vec![9], false, true));
        // No earlier read: nothing to show yet.
        assert_eq!(scan_result::<u8>(None, None), (vec![], true, false));
        // The same for a read that got no whole answer.
        let cut = scan_result(Some(Err(super::super::whole::unanswered())), Some(&vec![9]));
        assert_eq!(cut, (vec![9], false, true));
        // A real error stays unavailable, also with an earlier read.
        let failed = scan_result(Some(Err(io::Error::other("gone"))), Some(&vec![9]));
        assert_eq!(failed, (vec![], true, false));
    }

    #[test]
    fn a_session_being_read_gets_no_second_reader_until_it_ends() {
        // #11 review D4: a stuck session must not collect one more tmux client every scan.
        let key: SessionKey = ("-L test-release".into(), "$77".into());
        assert!(in_flight().lock().unwrap().insert(key.clone()));
        let guard = Release(key.clone());
        assert!(
            !in_flight().lock().unwrap().insert(key.clone()),
            "still in flight"
        );
        drop(guard);
        assert!(
            in_flight().lock().unwrap().insert(key.clone()),
            "freed when the read ends"
        );
        in_flight().lock().unwrap().remove(&key);
    }

    #[test]
    fn a_slow_session_cannot_hold_back_the_scan() {
        // #11: sessions were read one after another, so one slow session delayed the whole desk.
        let slow = || {
            std::thread::sleep(Duration::from_millis(1500));
            "slow"
        };
        let quick = || "quick";
        let jobs: Vec<Box<dyn FnOnce() -> &'static str + Send>> =
            vec![Box::new(quick), Box::new(slow), Box::new(quick)];
        let started = Instant::now();
        let got = gather(jobs, Instant::now() + Duration::from_millis(300));
        assert!(
            started.elapsed() < Duration::from_millis(1000),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(got, [Some("quick"), None, Some("quick")]);
        // Parallel, not serial: three 200 ms jobs finish well inside 500 ms together.
        let nap = || {
            std::thread::sleep(Duration::from_millis(200));
            1
        };
        let started = Instant::now();
        let got = gather(
            vec![nap, nap, nap],
            Instant::now() + Duration::from_millis(2000),
        );
        assert_eq!(got, [Some(1), Some(1), Some(1)]);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
    }
    fn space(socket: &str, sid: &str, name: &str) -> Space {
        let pane = Pane {
            activity: Default::default(),
            attention: false,
            id: "%1".into(),
            window: "0 project".into(),
            name: "claude %1".into(),
            state: "idle".into(),
            detail: String::new(),
            active: true,
            agent: Some("claude".into()),
            kind: crate::mux::Kind::Agent,
            task: "Review changes".into(),
            lane: String::new(),
            report: None,
            read_status: crate::mux::ReadStatus::Ok,
        };
        Space {
            session: name.into(),
            socket: socket.into(),
            sid: sid.into(),
            name: name.into(),
            panes: vec![pane],
            unavailable: false,
            stale: false,
            mux: Mux {
                socket: vec!["-L".into(), socket.into()],
                anchor: Some(format!("{sid}:")),
            },
        }
    }

    // #74: one Enter applies the search and opens the selected match.
    fn opened(open: Option<Open>) -> Option<String> {
        match open? {
            Open::Attach(_, sid, id) => Some(format!("{sid} {id}")),
            _ => Some("other".into()),
        }
    }
    fn coder(sid: &str, id: &str) -> Space {
        let mut s = space("default", sid, "codex-space");
        s.panes[0].id = id.into();
        s.panes[0].name = format!("codex {id}");
        s.panes[0].agent = Some("codex".into());
        s.panes[0].task = "Write docs".into();
        s
    }
    fn typed(view: &mut Home, text: &str) {
        view.editing = true;
        for c in text.chars() {
            assert!(view.search_key(K::Char(c)).is_none());
        }
    }

    #[test]
    fn one_enter_applies_the_search_and_opens_the_match() {
        let mut view = Home::default();
        view.replace(vec![
            space("default", "$1", "local"),
            coder("$2", "%7"),
            coder("$3", "%8"),
        ]);
        // One Enter opens the first match, through the same path as the list's Enter.
        typed(&mut view, "codex");
        assert_eq!(view.filtered().len(), 2);
        let first = view.search_key(K::Enter);
        assert!(!view.editing);
        assert_eq!(opened(first).as_deref(), Some("$2 %7"));
        assert_eq!(opened(view.open_current()).as_deref(), Some("$2 %7"));

        // Several matches: Down moves among them and Enter opens the chosen one.
        view.query.clear();
        typed(&mut view, "codex");
        assert!(view.search_key(K::Down).is_none());
        assert!(
            view.search_key(K::Down).is_none(),
            "Down stops at the last match"
        );
        assert_eq!(opened(view.search_key(K::Enter)).as_deref(), Some("$3 %8"));
        view.query.clear();
        typed(&mut view, "codex");
        view.search_key(K::Down);
        view.search_key(K::Up);
        assert_eq!(opened(view.search_key(K::Enter)).as_deref(), Some("$2 %7"));

        // `/` then Enter with nothing typed opens nothing.
        view.query.clear();
        view.editing = true;
        assert!(!view.search_opens());
        assert!(view.search_key(K::Enter).is_none());
        assert!(!view.editing);

        // No match: Enter keeps the filter, leaves the search line, opens nothing.
        typed(&mut view, "nothing-matches");
        assert!(!view.search_opens());
        assert!(view.search_key(K::Enter).is_none());
        assert!(!view.editing && view.query == "nothing-matches");

        // Esc clears the search without opening.
        view.query.clear();
        typed(&mut view, "codex");
        assert!(view.search_opens());
        assert!(view.search_key(K::Esc).is_none());
        assert!(view.query.is_empty() && !view.editing);
    }

    // F1: typeahead after the search Enter is discarded before a pane opens.
    #[test]
    fn settle_discards_typeahead_until_the_terminal_is_quiet() -> io::Result<()> {
        let long = Duration::from_secs(60);
        // Pending: a second Enter, a mouse move, a pasted key.
        let script = [Some(true), Some(false), Some(true)];
        let mut asked = 0;
        let quiet = settle(long, long, |wait| {
            asked += 1;
            assert!(wait <= long);
            Ok(script.get(asked - 1).copied().flatten())
        })?;
        assert!(quiet);
        assert_eq!(asked, 4, "three events discarded, then one quiet wait");

        // Keys that never stop: give up, so the caller opens nothing.
        let mut asked = 0;
        let quiet = settle(long, Duration::ZERO, |_| {
            asked += 1;
            Ok(Some(true))
        })?;
        assert!(!quiet);
        assert_eq!(asked, 1);

        // Mouse movement alone does not hold the open back.
        assert!(settle(Duration::from_millis(5), long, |_| Ok(Some(false)))?);
        Ok(())
    }

    #[test]
    fn search_enter_opens_only_after_typeahead_is_discarded() -> io::Result<()> {
        let mut view = Home::default();
        view.replace(vec![space("default", "$1", "local"), coder("$2", "%7")]);
        let long = Duration::from_secs(60);

        // Keys that open nothing never ask the guard.
        let mut asked = 0;
        view.editing = true;
        for code in [K::Char('c'), K::Down, K::Up, K::Backspace, K::Enter] {
            let open = view.search_input(code, || {
                asked += 1;
                Ok(true)
            })?;
            assert!(open.is_none());
        }
        assert_eq!(asked, 0);
        assert!(!view.editing);

        // The Enter that opens: a pending second Enter is discarded first.
        typed(&mut view, "codex");
        let mut asked = 0;
        let open = view.search_input(K::Enter, || {
            settle(long, long, |_| {
                asked += 1;
                Ok((asked == 1).then_some(true))
            })
        })?;
        assert_eq!(opened(open).as_deref(), Some("$2 %7"));
        assert_eq!(
            asked, 2,
            "the second Enter is read and dropped before opening"
        );
        assert!(!view.editing);

        // Keys that never stop: nothing opens and the search line stays.
        view.editing = true;
        let never = || settle(long, Duration::ZERO, |_| Ok(Some(true)));
        assert!(view.search_input(K::Enter, never)?.is_none());
        assert!(view.editing && view.query == "codex");
        // Once the terminal is quiet, the next Enter opens.
        let open = view.search_input(K::Enter, || Ok(true))?;
        assert_eq!(opened(open).as_deref(), Some("$2 %7"));
        Ok(())
    }

    fn drawn(view: &mut Home) -> String {
        String::from_utf8(view.draw_size(80, 24).unwrap()).unwrap()
    }

    #[test]
    fn home_search_matches_turkish_dotted_i() {
        let mut view = Home::default();
        view.replace(vec![space("default", "$1", "İnceleme")]);
        view.query = "ince".into();
        assert_eq!(view.filtered().len(), 1);
        view.data[0].name = "inceleme".into();
        view.query = "İNCE".into();
        assert_eq!(view.filtered().len(), 1);
        view.query = "izmir".into();
        assert!(view.filtered().is_empty());
    }

    #[test]
    fn control_keys_do_not_launch_home_actions() {
        for ch in ['d', 'w'] {
            let key = |mods| event::KeyEvent::new(K::Char(ch), mods);
            assert_eq!(home_key(key(KeyModifiers::CONTROL)), None);
            assert_eq!(home_key(key(KeyModifiers::ALT)), None);
            assert_eq!(home_key(key(KeyModifiers::NONE)), Some(K::Char(ch)));
        }
    }

    #[test]
    fn home_displays_labels_but_filters_by_state() {
        let mut view = Home::default();
        for state in ["idle", "blocked"] {
            let mut item = space("default", "$1", "local");
            item.panes[0].state = state.into();
            view.replace(vec![item]);
            view.query = state.into();
            assert_eq!(view.filtered().len(), 1);
            let label = crate::i18n::pane_label(state, Lang::En, 13).unwrap();
            for width in [40, 80, 120] {
                let screen = String::from_utf8(view.draw_size(width, 24).unwrap()).unwrap();
                assert!(screen.contains(&format!("● {label}")));
            }
        }
    }

    #[test]
    fn a_narrow_home_shows_the_name_of_each_pane() {
        for lang in [Lang::En, Lang::Tr] {
            let mut view = Home {
                lang,
                ..Home::default()
            };
            let mut long = space("default", "$2", "customer-website-2026");
            long.panes[0].window = "3 çarşı".into();
            long.panes[0].agent = None;
            long.panes[0].state = "blocked".into();
            view.replace(vec![space("default", "$1", "studio"), long]);
            for w in [40, 48, 55, 56, 67, 68, 74, 75, 80] {
                let screen = String::from_utf8(view.draw_size(w, 24).unwrap()).unwrap();
                assert!(screen.contains(" / project "), "{lang:?} {w}");
                assert!(screen.contains(" / çarşı "), "{lang:?} {w}");
                // 68 columns and more have the list of workspaces at the left.
                let list = w - Home::rail(w);
                let heading = Msg::HomeProcess.text(lang);
                assert_eq!(screen.contains(heading), list >= 56, "{lang:?} {w}");
                let word = Msg::Blocked.text(lang);
                assert!(screen.contains(&format!("● {word}")), "{lang:?} {w}");
            }
        }
    }

    #[test]
    fn a_long_workspace_is_cut_before_the_name_of_the_pane() {
        let row = |room| row_name("%12", 3, "website", "deploy", room);
        assert_eq!(row(24), "%12 3 website / deploy");
        assert_eq!(row(22), "%12 3 website / deploy");
        assert_eq!(row(21), "%12 3 websi… / deploy");
        assert_eq!(row(17), "%12 3 w… / deploy");
        assert_eq!(row(16), "%12 3 / deploy");
        assert_eq!(row(5), "%12 3 / deploy");
        // Two cells for one character: never more than the room.
        for room in 14..30 {
            assert!(
                cells(&row_name("%1", 1, "東京東京東京", "ışık", room)) <= room,
                "{room}"
            );
        }
    }

    #[test]
    fn a_stale_row_opens_at_the_second_enter_and_home_says_so_until_it_is_fresh() {
        // What the picker does with each key and each click before it handles it.
        let input = |view: &mut Home| view.asked = view.still.take();
        for lang in [Lang::En, Lang::Tr] {
            let sentence = Msg::HomeAnyway.text(lang);
            // Beside the list of workspaces in a window of 80 columns.
            assert!(cells(sentence) + 2 <= 80 - Home::rail(80), "{sentence}");
            let spaces = |stale| {
                let mut slow = space("default", "$2", "slow");
                slow.stale = stale;
                vec![space("kovan", "$1", "quick"), slow]
            };
            let mut view = Home {
                lang,
                ..Home::default()
            };
            view.replace(spaces(true));
            assert_eq!(opened(view.open_current()).as_deref(), Some("$1 %1"));
            assert!(!drawn(&mut view).contains(sentence));
            view.selected = 1;
            // From the list, from the preview and from a search: it says so and stays where it is.
            for (preview, query) in [(false, ""), (true, ""), (false, "slow")] {
                view.preview = preview;
                view.query = query.into();
                view.selected = usize::from(query.is_empty());
                (view.still, view.asked) = (None, None);
                input(&mut view);
                assert!(view.open_current().is_none());
                assert!(drawn(&mut view).contains(sentence), "{preview} {query}");
                // Another scan without an answer changes nothing.
                view.replace(spaces(true));
                assert!(view.still.is_some() && view.preview == preview);
                // Another key takes the sentence away, and the next Enter is a first one again.
                input(&mut view);
                assert!(!drawn(&mut view).contains(sentence));
                input(&mut view);
                assert!(view.open_current().is_none());
                // Enter once more on the same row tries.
                input(&mut view);
                assert_eq!(opened(view.open_current()).as_deref(), Some("$2 %1"));
                assert!(view.still.is_none());
            }
            // Another STALE row asks for itself.
            let mut both = spaces(true);
            both[0].stale = true;
            view.query.clear();
            view.replace(both);
            view.selected = 0;
            input(&mut view);
            assert!(view.open_current().is_none());
            input(&mut view);
            view.selected = 1;
            assert!(view.open_current().is_none());
            assert!(drawn(&mut view).contains(sentence));
            view.replace(spaces(false));
            assert!(!drawn(&mut view).contains(sentence));
            input(&mut view);
            assert_eq!(opened(view.open_current()).as_deref(), Some("$2 %1"));
        }
    }

    #[test]
    fn home_does_not_call_the_list_empty_before_it_was_read() {
        for lang in [Lang::En, Lang::Tr] {
            let mut view = Home {
                lang,
                reading: true,
                ..Home::default()
            };
            let none = Msg::HomeEmpty.text(lang).lines().next().unwrap();
            let screen = drawn(&mut view);
            assert!(screen.contains(Msg::Loading.text(lang).trim()));
            assert!(!screen.contains(none));
            view.reading = false;
            assert!(drawn(&mut view).contains(none));
        }
    }

    #[test]
    fn home_marks_cached_panes_stale_until_the_next_read() {
        let mut view = Home::default();
        let mut cached = space("default", "$1", "local");
        cached.stale = true;
        view.replace(vec![cached]);
        let screen = drawn(&mut view);
        assert!(screen.contains("STALE"));
        let idle = format!("● {}", Msg::Idle.text(Lang::En));
        assert!(!screen.contains(&idle));
        view.replace(vec![space("default", "$1", "local")]);
        let screen = drawn(&mut view);
        assert!(!screen.contains("STALE"));
        assert!(screen.contains(&idle));
    }

    #[test]
    fn turkish_home_leaves_no_english_word_and_finds_the_words_it_shows() {
        let home = |lang| Home {
            lang,
            ..Home::default()
        };
        let full = |lang| {
            let mut view = home(lang);
            let mut spaces = vec![];
            for (i, state) in [
                "working",
                "blocked",
                "done",
                "idle",
                "waiting",
                "background",
                "down",
            ]
            .into_iter()
            .enumerate()
            {
                let mut item = space("kovan", &format!("${i}"), "studio");
                item.panes[0].state = state.into();
                item.panes[0].agent = Some("claude".into());
                spaces.push(item);
            }
            let mut old = space("default", "$9", "studio");
            old.stale = true;
            spaces.push(old);
            view.replace(spaces);
            view
        };
        type Change = fn(&mut Home);
        let views: [(&str, Change); 10] = [
            ("list", |_| ()),
            ("waiting", |v| v.active_only = true),
            ("help", |v| v.help = true),
            ("preview", |v| v.preview = true),
            ("ssh", |v| v.ssh = Some("host-a".into())),
            ("new agent", |v| {
                v.fresh = Some(fresh::Fresh::new(
                    vec!["claude".into()],
                    Some("/studio".into()),
                ))
            }),
            ("search", |v| v.editing = true),
            ("match", |v| v.query = "claude".into()),
            ("no match", |v| v.query = "zzz".into()),
            ("failed", |v| {
                v.replace(vec![]);
                v.scan_failed = true;
            }),
        ];
        for (name, change) in views {
            for w in [39, 40, 54, 67, 68, 80, 100, 140] {
                let drawn = |lang| {
                    let mut view = full(lang);
                    change(&mut view);
                    String::from_utf8(view.draw_size(w, 30).unwrap()).unwrap()
                };
                let left = crate::i18n::untranslated(
                    &drawn(Lang::En),
                    &drawn(Lang::Tr),
                    &["studio", "project", "claude", "host", "zzz", "shell"],
                );
                assert!(left.is_empty(), "{name}, {w} columns: {left:?}");
            }
        }
        let empty = |lang| String::from_utf8(home(lang).draw_size(100, 30).unwrap()).unwrap();
        assert!(crate::i18n::untranslated(&empty(Lang::En), &empty(Lang::Tr), &[]).is_empty());

        let mut view = full(Lang::Tr);
        for query in ["çalışıyor", "ÇALIŞ", "working", "beklemede", "eski"] {
            view.query = query.into();
            assert_eq!(view.filtered().len(), 1, "{query}");
        }
        view.query = "zzz".into();
        assert!(view.filtered().is_empty());
        let mut english = full(Lang::En);
        for (query, found) in [
            ("çalışıyor", 0),
            ("stand", 1),
            ("needs you", 1),
            ("stale", 1),
        ] {
            english.query = query.into();
            assert_eq!(english.filtered().len(), found, "{query}");
        }
        // The line of a window that is too small holds the way out: no longer than in English.
        let cells = |lang| Msg::HomeSmall.text(lang).chars().count();
        assert!(cells(Lang::Tr) <= cells(Lang::En));
    }

    #[test]
    fn home_keeps_accents_on_displayed_cells() {
        let mut view = Home::default();
        view.replace(vec![space("default", "$1", "I\u{307}zmir")]);
        assert!(drawn(&mut view).contains("I\u{307}zmir"));
        assert_eq!(fit("北e\u{301}x", 3), "北e\u{301}");
        assert_eq!(fit("\u{301}a\u{202e}b", 3), "ab ");
        assert_eq!(fit("A\u{fe0f}北", 2), "A ");
    }

    #[test]
    fn a_blank_search_opens_nothing_and_the_footer_follows_enter() {
        let mut view = Home::default();
        view.replace(vec![space("default", "$1", "local"), coder("$2", "%7")]);

        // F2: blanks match nearly every pane, yet they are not a search.
        typed(&mut view, " ");
        assert_eq!(view.filtered().len(), 2);
        assert!(!view.search_opens());
        assert!(drawn(&mut view).contains("Enter Apply"));
        assert!(view.search_key(K::Enter).is_none());
        assert!(!view.editing && view.query == " ");

        // D5: the footer names what Enter does. Nothing typed: Apply.
        view.query.clear();
        view.editing = true;
        let screen = drawn(&mut view);
        assert!(screen.contains("Enter Apply") && !screen.contains("Enter Open"));
        // A match is selected: Open.
        typed(&mut view, "codex");
        let screen = drawn(&mut view);
        assert!(screen.contains("Enter Open") && !screen.contains("Enter Apply"));
        // No match while typing: Apply.
        view.query.clear();
        typed(&mut view, "nothing-matches");
        let screen = drawn(&mut view);
        assert!(screen.contains("Enter Apply") && !screen.contains("Enter Open"));
        // The filter is applied and has no match: Enter does nothing, so it is not offered.
        assert!(view.search_key(K::Enter).is_none());
        let screen = drawn(&mut view);
        assert!(screen.contains("Esc clear"));
        assert!(!screen.contains("Enter Open") && !screen.contains("Enter Apply"));
        // The filter is applied and has a match: the list's Enter opens it.
        view.query = "codex".into();
        assert!(drawn(&mut view).contains("Enter Open"));
        assert_eq!(opened(view.open_current()).as_deref(), Some("$2 %7"));
    }

    #[test]
    fn a_stalled_default_does_not_spend_the_personal_servers_budget() {
        let (ready, observed) = mpsc::channel();
        let observed = std::sync::Mutex::new(observed);
        let (spaces, complete) = scan_with(&[], |args| {
            if args[1] == "default" {
                observed.lock().unwrap().recv_timeout(SCAN_BUDGET).unwrap();
                Err(io::ErrorKind::TimedOut.into())
            } else {
                ready.send(()).unwrap();
                Ok(vec![space("kovan", "$0", "studio")])
            }
        })
        .unwrap();
        assert_eq!(spaces[0].name, "studio");
        assert!(!complete["default"] && complete["kovan"]);
    }

    #[test]
    fn explicit_missing_server_is_not_an_empty_inventory() -> io::Result<()> {
        let socket = ["-L".into(), "default".into()];
        let missing = scan_with(&socket, |_| Err(io::ErrorKind::NotConnected.into()));
        assert_eq!(missing.err().unwrap().kind(), io::ErrorKind::NotConnected);

        let (spaces, complete) = scan_with(&socket, |_| Ok(vec![]))?;
        assert!(spaces.is_empty());
        assert!(complete["default"]);
        Ok(())
    }

    #[test]
    fn an_absent_default_server_is_left_out_not_failed() -> io::Result<()> {
        let (spaces, complete) = scan_with(&[], |args| {
            if args[1] == "default" {
                Err(io::ErrorKind::NotConnected.into())
            } else {
                Ok(vec![space("kovan", "$0", "studio")])
            }
        })?;
        assert_eq!(spaces.len(), 1);
        assert!(!complete.contains_key("default"));
        assert!(complete["kovan"]);
        let (none, complete) = scan_with(&[], |_| Err(io::ErrorKind::NotConnected.into()))?;
        assert!(none.is_empty() && complete.is_empty());
        let all_failed = scan_with(&[], |_| Err(io::ErrorKind::PermissionDenied.into()));
        assert_eq!(
            all_failed.err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn successful_server_does_not_hide_failed_server() -> io::Result<()> {
        let (spaces, complete) = scan_with(&[], |args| {
            if args[1] == "default" {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                Ok(vec![space("kovan", "$0", "studio")])
            }
        })?;
        assert_eq!(spaces.len(), 1);
        assert!(!complete["default"]);
        assert!(complete["kovan"]);
        Ok(())
    }

    #[test]
    fn selection_uses_server_session_and_pane_together() {
        let mut view = Home::default();
        view.replace(vec![
            space("default", "$0", "first"),
            space("kovan", "$0", "second"),
        ]);
        view.selected = 1;
        view.preview = true;
        view.replace(vec![
            space("kovan", "$0", "second"),
            space("default", "$0", "first"),
        ]);
        assert_eq!(view.current().unwrap().0.name, "second");
        assert!(view.preview);
        view.replace(vec![space("default", "$0", "first")]);
        assert!(!view.preview);
        view.choose(1);
        view.replace(vec![]);
        assert!(view.group.is_none());
        assert!(view.current().is_none());
    }

    #[test]
    fn home_eighty_columns_distinguishes_identical_pane_labels() {
        let mut view = Home::default();
        view.replace(vec![
            space("first", "$0", "client"),
            space("second", "$0", "server"),
        ]);
        let screen = String::from_utf8(view.draw_size(80, 24).unwrap()).unwrap();
        assert!(screen.contains("client / project"));
        assert!(screen.contains("server / project"));
        assert_eq!(screen.matches("%1").count(), 2);
    }

    #[test]
    fn failed_workspace_remains_visible_without_an_activation_target() {
        let mut failed = space("default", "$1", "studio");
        failed.unavailable = true;
        failed.panes.clear();
        let rows = desk::items(
            Groups::default().arrange(vec![failed, space("default", "$2", "docs")]),
            "$2",
            "%1",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].state, "error");
        assert!(rows[0].key.is_empty());
        assert!(rows[1].active);
    }

    #[test]
    fn shared_home_never_promises_input_and_keeps_quit_visible() {
        let mut home = Home::default();
        home.replace(vec![space("default", "$1", "studio")]);
        for w in [40, 60, 68, 80, 110] {
            let screen = String::from_utf8(home.draw_size(w, 20).unwrap()).unwrap();
            assert!(!screen.contains("to type"), "width {w}");
            assert!(screen.contains("q Quit"), "width {w}");
        }
    }

    #[test]
    fn home_empty_state_does_not_invite_attachment() {
        let mut view = Home::default();
        let screen = String::from_utf8(view.draw_size(80, 24).unwrap()).unwrap();
        assert!(screen.contains("Open a shell"));
        assert!(!screen.contains("Click / Enter") && !screen.contains("workspace is ready"));
        view.scan_failed = true;
        let failure = String::from_utf8(view.draw_size(80, 24).unwrap()).unwrap();
        assert!(failure.contains("Could not read sessions"));
        assert!(!failure.contains("Open a shell") && !failure.contains("No local sessions"));
    }

    #[test]
    fn zoom_targets_fit_between_header_and_count() {
        for w in 40..=200 {
            let width = w - Home::rail(w);
            if let Some(left) = zoom_start(w) {
                for lang in [Lang::En, Lang::Tr] {
                    let title = if width < 66 {
                        Msg::HomeReadOnly.text(lang).chars().count()
                    } else {
                        Msg::HomePreview.text(lang).chars().count() + 2
                    };
                    assert!(left >= Home::rail(w) + title);
                    assert_eq!(Msg::HomeOpenButton.text(lang).chars().count(), OPEN);
                }
                assert!(left + zoom::WIDTH <= w - 10);
            }
            assert!(open_start(w) >= Home::rail(w) + 10);
        }
    }

    #[test]
    fn a_name_that_somebody_gave_counts_for_a_shell_too() {
        let mut data = space("default", "$1", "local");
        let pane = &mut data.panes[0];
        pane.window = "0 T3-work".into();
        for agent in [None, Some("codex".to_owned())] {
            pane.agent = agent;
            pane.name = format!("bash {}", pane.id);
            assert_eq!(pretty(pane), "work");
            pane.name = "build server".into();
            assert_eq!(pretty(pane), "build server");
        }
    }

    #[test]
    fn filter_includes_shells_unless_attention_requested() {
        let mut view = Home::default();
        let mut data = space("default", "$1", "local");
        data.panes[0].agent = None;
        data.panes[0].state = "unknown".into();
        data.panes[0].name = "bash %1".into();
        view.replace(vec![data]);
        assert_eq!(badge(view.current().unwrap().1).0, "shell");
        view.query = "SHELL".into();
        assert_eq!(view.filtered().len(), 1);
        view.query = "%1".into();
        assert_eq!(view.filtered().len(), 1);
        view.query = "review".into();
        assert_eq!(view.filtered().len(), 1);
        view.active_only = true;
        assert!(view.filtered().is_empty());
        view.data[0].panes[0].state = "blocked".into();
        assert_eq!(view.filtered().len(), 1);
        assert_eq!(fit("a\x1b\n北x", 3), "a北");
    }

    /// A groups file in the temp directory, removed when the test ends (also on failure).
    struct TempGroups(std::path::PathBuf);
    impl TempGroups {
        fn new(tag: &str, data: &[u8]) -> io::Result<Self> {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path =
                env::temp_dir().join(format!("kovan-groups-{tag}-{}-{nanos}", std::process::id()));
            std::fs::File::create_new(&path)?.write_all(data)?;
            Ok(Self(path))
        }
        fn load(&self) -> io::Result<Groups> {
            Groups::load(self.0.to_str().unwrap())
        }
    }
    impl Drop for TempGroups {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn groups_load_enforces_byte_limit_before_utf8_validation() -> io::Result<()> {
        let mut data = b"[[group]]\nname = 'work'\nsession = 'dev'\n".to_vec();
        data.resize(256 * 1024, b' ');
        let at_limit = TempGroups::new("at", &data)?;
        assert_eq!(at_limit.load()?.group[0].name, "work");
        // One byte over the limit.
        let mut over = data.clone();
        over.push(b' ');
        let over = TempGroups::new("over", &over)?;
        // A multibyte character whose first byte is the one extra byte read: the bounded read
        // ends inside it, and the size error must win over the UTF-8 error.
        let mut split = data.clone();
        split.extend("é".as_bytes());
        let split = TempGroups::new("split", &split)?;
        for file in [over, split] {
            let err = file.load().err().unwrap();
            assert_eq!(err.to_string(), "workspace file is too large");
        }
        Ok(())
    }

    // Skip the FIFO fixture: neither libc nor nix is a direct dependency.
    #[test]
    fn groups_reject_devices_before_parsing() {
        let err = Groups::load("/dev/null").err().unwrap();
        assert_eq!(err.to_string(), "workspace file must be a regular file");
    }
}
#[derive(Default, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Groups {
    group: Vec<Group>,
}
#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    session: String,
    #[serde(default)]
    windows: Vec<String>,
}
impl Groups {
    fn load(path: &str) -> io::Result<Self> {
        use rustix::fs::{open, Mode, OFlags};
        use std::io::Read;

        let file = std::fs::File::from(open(
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
        )?);
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("workspace file must be a regular file"));
        }
        let mut input = file.take(256 * 1024 + 1);
        let text = io::read_to_string(&mut input);
        // Check the limit first in case the extra byte splits a UTF-8 character.
        if input.limit() == 0 {
            return Err(io::Error::other("workspace file is too large"));
        }
        let text = text?;
        let config: Self = toml::from_str(&text).map_err(|_| {
            io::Error::other("expected [[group]] entries with name, session and optional windows")
        })?;
        let mut names = std::collections::HashSet::new();
        for g in &config.group {
            if g.name.trim().is_empty()
                || g.session.is_empty()
                || g.name.chars().any(char::is_control)
                || !names.insert(&g.name)
            {
                return Err(io::Error::other(
                    "use a distinct, non-empty name for each group",
                ));
            }
        }
        Ok(config)
    }
    fn arrange(&self, mut spaces: Snapshot) -> Snapshot {
        if self.group.is_empty() {
            return spaces;
        }
        let mut groups = Vec::new();
        for g in &self.group {
            for s in &mut spaces {
                if s.session != g.session {
                    continue;
                }
                let mut members = Vec::new();
                let mut rest = Vec::new();
                for pane in s.panes.drain(..) {
                    let name = pane
                        .window
                        .split_once(' ')
                        .map_or(pane.window.as_str(), |(_, v)| v);
                    if g.windows.is_empty() || g.windows.iter().any(|w| w == name) {
                        members.push(pane)
                    } else {
                        rest.push(pane)
                    }
                }
                s.panes = rest;
                if members.is_empty() {
                    continue;
                }
                if !g.windows.is_empty() {
                    members.sort_by_key(|p| {
                        g.windows
                            .iter()
                            .position(|w| p.window.split_once(' ').is_some_and(|(_, n)| n == w))
                    })
                }
                groups.push(Space {
                    name: g.name.clone(),
                    session: s.session.clone(),
                    sid: s.sid.clone(),
                    socket: s.socket.clone(),
                    mux: s.mux.clone(),
                    panes: members,
                    unavailable: s.unavailable,
                    stale: s.stale,
                });
            }
        }
        groups.extend(
            spaces
                .into_iter()
                .filter(|s| s.unavailable || !s.panes.is_empty()),
        );
        groups
    }
}

pub(super) fn grouped(mux: Mux, path: &str, json: bool) -> io::Result<()> {
    let groups = Groups::load(path)?;
    if json {
        let (spaces, complete) = inventory(&mux.socket)?;
        let ordered = groups.arrange(spaces);
        let failed: Vec<&str> = complete
            .iter()
            .filter(|(_, ok)| !**ok)
            .map(|(name, _)| name.as_str())
            .collect();
        if ordered.is_empty() && !failed.is_empty() {
            // An empty array must not hide a server that could not be read (#52).
            return Err(io::Error::other(format!(
                "tmux server not read completely: {}",
                failed.join(", ")
            )));
        }
        let rows: Vec<_> = ordered
            .iter()
            .map(|s| {
                serde_json::json!({
                    "group": super::inbox::clean(&s.name),
                    "session": s.session,
                    "panes": s.panes,
                    "unavailable": s.unavailable,
                    "socket": s.socket,
                    "server_complete": complete,
                })
            })
            .collect();
        println!("{}", serde_json::to_string(&rows)?);
        return Ok(());
    }
    run(mux, groups, Some(path))
}

fn zoom_start(width: usize) -> Option<usize> {
    (width - Home::rail(width) >= 47).then(|| width - 11 - zoom::WIDTH)
}
/// The cells of the button in the preview, the same in both languages: the mouse counts on them.
const OPEN: usize = 10;
fn open_start(cols: usize) -> usize {
    cols.saturating_sub(OPEN + 1)
}
