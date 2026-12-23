//! A pane is a card. The lane tracks the task, independently of live agent state.
use crate::i18n::{self, Lang, Msg};
use std::io::{self, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use unicode_width::UnicodeWidthStr;

const NIGHT: u8 = 233;
const SLATE: u8 = 235;
const NAVY: u8 = 17;
const INK: u8 = 255;
const MUTED: u8 = 249;
const GOLD: u8 = 221;
const CORAL: u8 = 210;
const LANES: [&str; 4] = ["todo", "doing", "review", "done"];
const HEADINGS: [Msg; 4] = [
    Msg::TodoLane,
    Msg::DoingLane,
    Msg::ReviewLane,
    Msg::DoneLane,
];
const COMPACT: [Msg; 4] = [
    Msg::TodoRail,
    Msg::DoingRail,
    Msg::ReviewRail,
    Msg::DoneRail,
];
const COLORS: [u8; 4] = [250, 117, 183, 121];

pub struct Card {
    pub id: String,
    pub name: String,
    pub window: String,
    pub state: String,
    /// The open question is a permission. Display only.
    pub permission: bool,
    pub task: String,
    pub lane: String,
}

impl Card {
    fn column(&self) -> usize {
        LANES
            .iter()
            .position(|&lane| lane == self.lane)
            .unwrap_or(0)
    }

    fn color(&self) -> u8 {
        match self.state.as_str() {
            "blocked" => 215,
            "working" => 117,
            "background" => 183,
            "waiting" => 222,
            "idle" => 121,
            "done" => 183,
            "down" => CORAL,
            _ => MUTED,
        }
    }

    fn shown(&self) -> &str {
        i18n::shown(&self.state, self.permission)
    }

    fn title(&self) -> &str {
        if self.task.trim().is_empty() {
            &self.name
        } else {
            &self.task
        }
    }
}

// Never replay pane-supplied control sequences, bidi overrides or line breaks.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        // Keep combining marks and joiners (#53). Drop bidi overrides, isolates and marks, and
        // invisible format characters that change presentation width (variation selectors,
        // tags, word joiners, zero-width space, BOM): the line fitter could not count them.
        .filter(|c| {
            !matches!(
                *c,
                '\u{061c}'
                    | '\u{180b}'..='\u{180f}'
                    | '\u{200b}'
                    | '\u{200e}'
                    | '\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{fe00}'..='\u{fe0f}'
                    | '\u{feff}'
                    | '\u{e0000}'..='\u{e007f}'
                    | '\u{e0100}'..='\u{e01ef}'
            )
        })
        .collect()
}

pub fn summary(cards: &[Card]) -> String {
    summary_in(cards, Lang::from_env())
}

fn summary_in(cards: &[Card], lang: Lang) -> String {
    let mut text = format!("KOVAN   /   {}\n", Msg::TaskBoard.text(lang));
    for (i, heading) in HEADINGS.iter().enumerate() {
        let group = cards.iter().filter(|c| c.column() == i);
        text.push_str(&format!(
            "\n{} ({})\n",
            heading.text(lang),
            group.clone().count()
        ));
        for card in group {
            let line = format!(
                "  {}  [{}]  {}  ·  {} / {}",
                card.id,
                i18n::panel_label(card.shown(), lang, usize::MAX).unwrap_or(&card.state),
                card.title(),
                card.window,
                card.name
            );
            text.push_str(&clean(&line));
            text.push('\n');
        }
    }
    text
}

#[derive(Default)]
struct Board {
    lang: Lang,
    columns: [Vec<Card>; 4],
    lane: usize,
    row: usize,
    resume: Option<String>,
    read_error: Option<String>,
    notice: Option<String>,
}

impl Board {
    fn current(&self) -> Option<&Card> {
        self.columns[self.lane].get(self.row)
    }

    fn refresh(&mut self, result: io::Result<Vec<Card>>) {
        let previous = self
            .current()
            .map(|c| c.id.clone())
            .or_else(|| self.resume.take());
        let empty_before = self.columns.iter().all(Vec::is_empty);
        self.columns = Default::default();
        let cards = match result {
            Ok(cards) => cards,
            Err(e) => {
                self.resume = previous;
                self.read_error = Some(format!("{}: {e}", Msg::ReadError.text(self.lang)));
                return;
            }
        };
        self.read_error = None;
        for card in cards {
            self.columns[card.column()].push(card);
        }
        if let Some(id) = previous.as_deref() {
            for (i, cards) in self.columns.iter().enumerate() {
                if let Some(j) = cards.iter().position(|c| c.id == id) {
                    self.lane = i;
                    self.row = j;
                    return;
                }
            }
        }
        // Keep a deliberately selected empty lane, but find a useful starting
        // point when opening the board or when the previous card disappeared.
        if (empty_before || previous.is_some()) && self.columns[self.lane].is_empty() {
            self.lane = self.columns.iter().position(|c| !c.is_empty()).unwrap_or(0);
        }
        self.row = self
            .row
            .min(self.columns[self.lane].len().saturating_sub(1));
    }

    fn navigate(&mut self, key: KeyCode) {
        use KeyCode::*;
        match key {
            Left | Char('h') => self.lane = self.lane.saturating_sub(1),
            Right | Char('l') => self.lane = (self.lane + 1).min(LANES.len() - 1),
            Up | Char('k') => self.row = self.row.saturating_sub(1),
            Down | Char('j') => self.row = self.row.saturating_add(1),
            Home => self.row = 0,
            End => self.row = usize::MAX,
            _ => return,
        }
        self.row = self
            .row
            .min(self.columns[self.lane].len().saturating_sub(1));
        self.notice = None;
    }

    fn render(&self, cols: u16, rows: u16) -> Vec<Line> {
        let lang = self.lang;
        let label = |card: &Card, cells| {
            i18n::panel_label(card.shown(), lang, cells)
                .map(str::to_owned)
                .unwrap_or_else(|| card.state.to_uppercase())
        };
        let w = usize::from(cols.clamp(1, 1024));
        let h = usize::from(rows.clamp(1, 512));
        let mut lines = vec![Line::default(); h];
        let all = w >= 76;
        let count = self.columns.iter().map(Vec::len).sum::<usize>();
        let alert = self.read_error.as_ref().or(self.notice.as_ref());
        if h >= 3 {
            let n = if w >= 40 { 12 } else { 0 };
            let full = format!(" ⬢  KOVAN   /   {}", Msg::TaskBoard.text(lang));
            let title = if w >= 27 && full.width() <= w - n {
                &full
            } else {
                " KOVAN"
            };
            lines[0].add(title, w - n, GOLD, SLATE, true);
            lines[0].add(
                &format!("{count} {}", Msg::Panes.text(lang)),
                n,
                INK,
                SLATE,
                false,
            );
        }
        // On compact screens show only the current column. The numbered
        // navigation rail still exposes the other lane names and counts.
        let rail = !all && h >= 10;
        if rail {
            for (i, lane) in COMPACT.iter().enumerate() {
                let n = w * (i + 1) / 4 - w * i / 4;
                let named = format!(" {} {}", lane.text(lang), self.columns[i].len());
                let label = if n >= 9 && named.width() <= n {
                    named
                } else {
                    format!(" {}·{}", i + 1, self.columns[i].len())
                };
                lines[1].add(
                    &label,
                    n,
                    if i == self.lane { GOLD } else { MUTED },
                    if i == self.lane { NAVY } else { NIGHT },
                    true,
                );
            }
        }
        let header = usize::from(h >= 3) + usize::from(rail);
        let bottom = match h {
            1..=3 => 0,
            4..=6 => 1,
            7..=10 => 2,
            _ => 3,
        };
        let start = header + usize::from(h >= 2);
        let available = h - start - bottom;
        let stride = match available {
            0..=2 => 1,
            3..=5 => 3,
            _ => 4,
        };
        let page = (available / stride).max(1);
        let columns = if all { 4 } else { 1 };
        for slot in 0..columns {
            let i = if all { slot } else { self.lane };
            let cards = &self.columns[i];
            let width = w * (slot + 1) / columns - w * slot / columns;
            let gap = usize::from(all);
            let inner = width - gap;
            let active = self.lane == i;
            if h >= 2 {
                let label = format!(" {} {}  {}", i + 1, HEADINGS[i].text(lang), cards.len());
                lines[header].add(
                    &label,
                    inner,
                    if active { NIGHT } else { COLORS[i] },
                    if active { COLORS[i] } else { SLATE },
                    true,
                );
                lines[header].blank(gap);
            }
            let top = if active {
                (self.row + 1).saturating_sub(page)
            } else {
                0
            };
            for (offset, line) in lines[start..h - bottom].iter_mut().enumerate() {
                let index = top + offset / stride;
                let part = offset % stride;
                let selected = active && self.row == index;
                if part == 3 || offset / stride >= page {
                    line.blank(inner);
                } else if let Some(c) = cards.get(index) {
                    let bg = if selected { NAVY } else { SLATE };
                    let mark = if selected { "▌ " } else { "  " };
                    let margin = 2.min(inner);
                    line.add(mark, margin, GOLD, bg, true);
                    let body = inner - margin;
                    match part {
                        0 => line.add(c.title(), body, INK, bg, true),
                        1 => line.add(&format!("{}  {}", c.id, c.name), body, MUTED, bg, false),
                        _ => line.add(
                            &format!("● {}", label(c, body.saturating_sub(2))),
                            body,
                            c.color(),
                            bg,
                            true,
                        ),
                    }
                } else if cards.is_empty() && offset == 0 {
                    line.add(
                        if active { Msg::EmptyLane } else { Msg::Empty }.text(lang),
                        inner,
                        MUTED,
                        NIGHT,
                        false,
                    );
                } else {
                    line.blank(inner);
                }
                line.blank(gap);
            }
        }

        if bottom >= 2 {
            let line = &mut lines[h - 2];
            if let Some(c) = self.current() {
                let detail = format!(
                    " {}  {}  ·  {}  /  {}",
                    c.id,
                    label(c, w.saturating_sub(c.id.len() + 4)),
                    c.window,
                    c.name
                );
                line.add(&detail, w, c.color(), SLATE, true);
                if bottom >= 3 {
                    let title = format!(
                        " {}/{}   {}",
                        self.row + 1,
                        self.columns[self.lane].len(),
                        c.title()
                    );
                    lines[h - 3].add(&title, w, INK, SLATE, true);
                }
            } else {
                line.add(
                    if count == 0 {
                        Msg::SidebarEmpty.text(lang)
                    } else {
                        Msg::ChangeLanes.text(lang)
                    },
                    w,
                    MUTED,
                    SLATE,
                    false,
                );
                if bottom >= 3 {
                    lines[h - 3].blank(w);
                }
            }
        }
        if let Some(msg) = alert {
            lines[h - 1] = Line::default();
            lines[h - 1].add(&format!(" {msg}"), w, CORAL, SLATE, true);
        } else if bottom > 0 {
            let hint = if w >= 76 {
                Msg::BoardFull.text(lang)
            } else if w >= 49 {
                Msg::BoardMedium.text(lang)
            } else {
                Msg::BoardShort.text(lang)
            };
            lines[h - 1].add(hint, w, GOLD, NIGHT, false);
        }
        lines
    }
}

#[derive(Default, Clone)]
struct Line(Vec<(String, u8, u8, bool)>);

// Keep each visible cluster together. A leading mark has no base in this field.
pub(crate) fn fit_cells(text: &str, mut left: usize, ellipsis: bool) -> String {
    let safe = clean(text);
    let mut glyphs = crate::review::clusters(&safe).into_iter().peekable();
    let mut out = String::new();
    while let Some(glyph) = glyphs.next() {
        let n = glyph.width();
        if n == 0 {
            continue;
        }
        if n > left || (ellipsis && n == left && glyphs.peek().is_some()) {
            if ellipsis && left > 0 {
                out.push('…');
                left -= 1;
            }
            break;
        }
        out.push_str(glyph);
        left -= n;
    }
    out.push_str(&" ".repeat(left));
    out
}

impl Line {
    fn add(&mut self, text: &str, width: usize, fg: u8, bg: u8, bold: bool) {
        if width == 0 {
            return;
        }
        let s = fit_cells(text, width, true);
        self.0.push((s, fg, bg, bold));
    }
    fn blank(&mut self, width: usize) {
        self.add("", width, MUTED, NIGHT, false);
    }
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

// The UI never waits for a pane scan. One worker receives one request at a
// time. Dropping the channels on exit lets it finish without blocking quit.
struct Scans {
    request: mpsc::SyncSender<()>,
    results: mpsc::Receiver<io::Result<Vec<Card>>>,
    running: bool,
    invalidated: bool,
    next: Instant,
}

impl Scans {
    fn start(
        mut snapshot: impl FnMut() -> io::Result<Vec<Card>> + Send + 'static,
    ) -> io::Result<Self> {
        let (request, work) = mpsc::sync_channel(1);
        let (send, results) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("board-scan".into())
            .spawn(move || {
                while work.recv().is_ok() {
                    if send.send(snapshot()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            request,
            results,
            running: false,
            invalidated: false,
            next: Instant::now(),
        })
    }

    fn invalidate(&mut self) {
        // A scan begun before a lane change must not undo it on screen.
        // Collapse any number of changes into one follow-up scan.
        self.invalidated = self.running;
        self.next = Instant::now();
    }

    fn poll(&mut self, board: &mut Board) -> io::Result<bool> {
        if self.running {
            match self.results.try_recv() {
                Ok(result) => {
                    self.running = false;
                    if !self.invalidated {
                        self.next = Instant::now() + Duration::from_secs(1);
                        board.refresh(result);
                        return Ok(true);
                    }
                    self.invalidated = false;
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(false),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(io::Error::other("board scan stopped"))
                }
            }
        }
        if Instant::now() >= self.next {
            self.request
                .try_send(())
                .map_err(|_| io::Error::other("board scan unavailable"))?;
            self.running = true;
        }
        Ok(false)
    }

    fn wait(&self) -> Duration {
        if self.running {
            Duration::from_millis(30)
        } else {
            self.next.saturating_duration_since(Instant::now())
        }
    }
}

pub fn run(
    snapshot: impl FnMut() -> io::Result<Vec<Card>> + Send + 'static,
    mut focus: impl FnMut(&str) -> io::Result<()>,
    mut change: impl FnMut(&str, &str) -> io::Result<()>,
) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    let mut output = io::stdout();
    execute!(output, EnterAlternateScreen, Hide)?;
    let mut board = Board {
        lang: Lang::from_env(),
        ..Board::default()
    };
    let mut scans = Scans::start(snapshot)?;
    let mut last = Vec::new();
    let mut frame = Vec::new();
    let mut dirty = true;
    loop {
        dirty |= scans.poll(&mut board)?;
        if dirty {
            let (width, height) = terminal::size()?;
            frame.clear();
            for (y, line) in board.render(width, height).into_iter().enumerate() {
                queue!(frame, MoveTo(0, y as u16))?;
                for (text, fg, bg, bold) in line.0 {
                    let paint = text.with(Color::AnsiValue(fg)).on(Color::AnsiValue(bg));
                    queue!(frame, Print(if bold { paint.bold() } else { paint }))?;
                }
            }
            if last != frame {
                output.write_all(&frame)?;
                output.flush()?;
                std::mem::swap(&mut last, &mut frame);
            }
            dirty = false;
        }
        if !event::poll(scans.wait())? {
            continue;
        }
        let key = match event::read()? {
            Event::Resize(..) => {
                last.clear();
                dirty = true;
                continue;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => k,
            _ => continue,
        };
        dirty = true;
        use KeyCode::*;
        match key.code {
            Char('q') | Esc => return Ok(()),
            Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
            Char('r') => {
                scans.next = Instant::now();
                board.notice = None;
            }
            Enter => {
                if let Some(card) = board.current() {
                    match focus(&card.id) {
                        Ok(()) => return Ok(()),
                        Err(e) => {
                            board.notice =
                                Some(format!("{}: {e}", Msg::FocusError.text(board.lang)))
                        }
                    }
                }
            }
            Char(c @ '0'..='4') => {
                if let Some(card) = board.current() {
                    let lane = match c {
                        '0' => "auto",
                        _ => LANES[(c as u8 - b'1') as usize],
                    };
                    board.notice = change(&card.id, lane)
                        .err()
                        .map(|e| format!("{}: {e}", Msg::MoveError.text(board.lang)));
                    scans.invalidate();
                }
            }
            code => board.navigate(code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    fn card(id: &str, lane: &str) -> Card {
        Card {
            id: id.into(),
            name: "Claude".into(),
            window: "Design".into(),
            task: "Tune labels".into(),
            state: "blocked".into(),
            permission: true,
            lane: lane.into(),
        }
    }

    fn visible(board: &Board, w: u16, h: u16) -> Vec<String> {
        board
            .render(w, h)
            .into_iter()
            .map(|line| line.0.into_iter().map(|s| s.0).collect())
            .collect()
    }

    #[test]
    fn in_flight_scan_does_not_block_and_lane_changes_coalesce() {
        let (started, started_rx) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let timeout = Duration::from_secs(3);
        let mut scans = Scans::start(move || {
            started.send(()).unwrap();
            let lane = wait.recv_timeout(timeout).expect("scan was never released");
            Ok(vec![card("%1", lane)])
        })
        .unwrap();
        let mut board = Board::default();
        assert!(!scans.poll(&mut board).unwrap());
        started_rx.recv_timeout(timeout).unwrap();
        for _ in 0..10 {
            scans.invalidate();
            assert!(!scans.poll(&mut board).unwrap());
        }
        release.send("todo").unwrap();
        release.send("review").unwrap();
        let deadline = Instant::now() + timeout;
        while !scans.poll(&mut board).unwrap() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(board.current().unwrap().lane, "review");
        assert_eq!(started_rx.try_iter().count(), 1);
        assert!(!scans.running);
    }

    #[test]
    fn cursor_tracks_the_same_pane_when_moved_and_reordered() {
        let mut b = Board::default();
        b.refresh(Ok(vec![
            card("%1", "doing"),
            card("%2", "doing"),
            card("%3", "review"),
        ]));
        b.navigate(KeyCode::Char('j'));
        assert_eq!(b.current().unwrap().id, "%2");
        b.refresh(Ok(vec![card("%3", "review"), card("%2", "done")]));
        assert_eq!((b.lane, b.row), (3, 0));
        b.navigate(KeyCode::Left);
        assert_eq!(b.current().unwrap().id, "%3");
        b.navigate(KeyCode::Char('h'));
        assert!(b.current().is_none());
        b.navigate(KeyCode::Char('l'));
        assert_eq!(b.current().unwrap().id, "%3");
    }

    #[test]
    fn card_grid_has_exact_cell_width_even_when_resized() {
        let mut b = Board::default();
        let mut wide = card("%1", "review");
        wide.task = "混合字幅 · a long task with wide characters".into();
        b.refresh(Ok(vec![wide]));
        for w in [1, 2, 16, 35, 74, 75, 76, 77, 80, 101, 142] {
            for h in [1, 2, 3, 4, 5, 7, 10, 11, 24] {
                let lines = visible(&b, w, h);
                assert_eq!(lines.len(), h as usize);
                for line in lines {
                    assert_eq!(line.width(), w as usize, "{w} x {h} {line:?}");
                }
            }
        }
    }

    #[test]
    fn board_and_summary_keep_workflow_and_runtime_separate() {
        for (lang, lanes, approval, title, active, quit) in [
            (
                Lang::En,
                ["TODO", "DOING", "REVIEW", "DONE"],
                "APPROVAL",
                "TASK BOARD",
                "WORKING",
                "q  Quit",
            ),
            (
                Lang::Tr,
                ["YAPILACAK", "YAPILIYOR", "İNCELEME", "BİTTİ"],
                "ONAY BEKLİYOR",
                "GÖREV PANOSU",
                "ÇALIŞIYOR",
                "q  Çık",
            ),
        ] {
            let mut board = Board {
                lang,
                ..Board::default()
            };
            let mut busy = card("%6", "doing");
            busy.state = "working".into();
            busy.permission = false;
            let cards = vec![card("%5", "review"), busy];
            let text = summary_in(&cards, lang);
            assert!(text.contains(&format!(
                "{} (1)\n  %5  [{approval}]  Tune labels",
                lanes[2]
            )));
            assert!(text.contains(if lang == Lang::Tr {
                "[ÇALIŞIYOR]"
            } else {
                "[working]"
            }));
            board.refresh(Ok(cards));
            board.navigate(KeyCode::Right);
            let screen = visible(&board, 76, 24).join("\n");
            for marker in lanes.into_iter().chain([
                "Tune labels",
                approval,
                "%5",
                "Design",
                title,
                active,
                quit,
            ]) {
                assert!(screen.contains(marker), "{marker} in {screen}");
            }
            assert_eq!(board.current().unwrap().lane, "review");
            assert_eq!(board.current().unwrap().state, "blocked");
        }
    }

    #[test]
    fn turkish_board_keeps_counts_and_controls_when_narrow() {
        let mut board = Board {
            lang: Lang::Tr,
            ..Board::default()
        };
        board.refresh(Ok(vec![card("%1", "todo")]));
        for w in [1, 13, 29, 36, 40, 49, 75, 76, 120] {
            let lines = visible(&board, w, 15);
            assert!(lines.iter().all(|s| s.width() == w as usize));
            if (36..76).contains(&w) {
                assert!(lines[1].contains("sırada 1"));
                assert!(lines[1].contains("incele 0"));
            }
            if w >= 49 {
                assert!(lines.last().unwrap().contains("Çık"));
            }
        }
        board.navigate(KeyCode::Right);
        let empty = visible(&board, 56, 15).join("\n");
        assert!(empty.contains("Sütun boş") && empty.contains("sütun değiştir"));
    }

    #[test]
    fn board_fits_joined_task_glyphs_at_the_edge() {
        for title in ["👩‍💻", "👍🏽", "🇹🇷"] {
            let mut example = card("%1", "todo");
            example.task = title.into();
            let mut board = Board::default();
            board.refresh(Ok(vec![example]));
            assert_eq!(visible(&board, 4, 1)[0], format!("▌ {title}"));
            assert_eq!(visible(&board, 3, 1)[0], "▌ …");
            assert_eq!(visible(&board, 5, 1)[0], format!("▌ {title} "));
        }
    }

    #[test]
    fn board_and_summary_preserve_combining_marks_and_joiners() {
        for hidden in [
            "\u{200e}",
            "\u{200f}",
            "\u{061c}",
            "\u{202e}",
            "\u{2067}",
            "\u{200b}",
            "\u{2060}",
            "\u{feff}",
            "\u{fe0f}",
            "\u{e0041}",
            "\u{e0100}",
            "\u{180b}",
            "\u{180e}",
        ] {
            assert_eq!(clean(&format!("a{hidden}b")), "ab", "{hidden:?}");
        }
        // A leading mark has no base in its field and is not drawn.
        let mut line = Line(Vec::new());
        line.add("\u{301}ab", 4, MUTED, NIGHT, false);
        assert_eq!(line.0[0].0, "ab  ");
        for title in [
            "e\u{301}",
            "I\u{307}stanbul",
            "Ca\u{300} phe\u{302}",
            "a\u{200d}b",
        ] {
            let mut example = card("%1", "todo");
            example.task = title.into();
            let cards = vec![example];
            assert!(summary(&cards).contains(title));

            let mut b = Board::default();
            b.refresh(Ok(cards));
            let width = title.width() as u16 + 2;
            assert_eq!(visible(&b, width, 1)[0], format!("▌ {title}"));
        }
    }

    #[test]
    fn errors_clear_stale_focus_and_untrusted_controls() {
        let mut b = Board::default();
        let mut example = card("%9", "todo");
        example.task = "\x1b[2J\nhello\u{202e}".into();
        assert!(!summary(std::slice::from_ref(&example)).contains('\x1b'));
        b.refresh(Ok(vec![example]));
        let frame = visible(&b, 80, 24).concat();
        assert!(!frame.chars().any(char::is_control));
        b.refresh(Err(io::Error::other("offline\x1b[2J")));
        assert!(b.current().is_none());
        let status = visible(&b, 31, 10).concat();
        assert!(status.contains("offline"));
        assert!(!status.contains('\x1b'));
        b.refresh(Ok(vec![card("%1", "todo"), card("%9", "review")]));
        assert_eq!(b.current().unwrap().id, "%9");
    }
}
