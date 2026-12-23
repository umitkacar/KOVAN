//! The picture of a pane, painted on our own terminal.
//! Nothing that tmux captured goes out as it came in: colours and attributes are read as numbers
//! and written anew, and every other control sequence is dropped.
use super::{inbox::clean_char, past::Lengths, typed::QUESTION};
use std::{
    io::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
};
use unicode_width::UnicodeWidthChar;

/// What the program in the pane asked of its terminal, and the private mode that asks the same of ours.
/// The first one is the paste mode: a batch of keys is only sent under the mode it was typed in.
const MODES: [(&str, u16); 7] = [
    ("bracket_paste_flag", 2004),
    ("keypad_cursor_flag", 1),
    ("mouse_standard_flag", 1000),
    ("mouse_button_flag", 1002),
    ("mouse_all_flag", 1003),
    ("mouse_utf8_flag", 1005),
    ("mouse_sgr_flag", 1006),
];
const FIRST_MOUSE: usize = 2;
/// Whether our terminal was asked for a cursor of another shape.
static SHAPED: AtomicBool = AtomicBool::new(false);

/// The number in `ESC [ n SP q`. 0 is the cursor that a person has chosen for the terminal. An older tmux says no name.
fn shape(name: &str, blinks: &str) -> u8 {
    let steady = match name {
        "block" => 2,
        "underline" => 4,
        "bar" => 6,
        _ => return 0,
    };
    steady - u8::from(blinks == "1")
}

/// One look at a pane.
#[derive(PartialEq)]
pub(super) struct Frame {
    cursor: (usize, usize),
    visible: bool,
    shape: u8,
    /// How many lines the pane holds, and whether a program has the other screen, which keeps none.
    pub lengths: Lengths,
    pub other_screen: bool,
    /// How many columns the pane has, the size of its window, and how many panes are in that.
    wide: usize,
    window: (usize, usize),
    pub panes: usize,
    modes: [bool; MODES.len()],
    text: String,
}

impl Frame {
    /// The words that `parse` reads, for one `display-message`.
    pub(super) fn format() -> String {
        let modes: Vec<_> = MODES[1..]
            .iter()
            .map(|(name, _)| format!("#{{?{name},1,0}}"))
            .collect();
        format!(
            "#{{cursor_x}} #{{cursor_y}} #{{?cursor_flag,1,0}} #{{cursor_shape}} #{{cursor_blinking}} \
             #{{history_size}} #{{pane_height}} \
             #{{history_added}} #{{?alternate_on,1,0}} \
             #{{pane_width}} #{{window_width}} #{{window_height}} #{{window_panes}} #{{{}}} {}",
            MODES[0].0,
            modes.join(" ")
        )
    }

    /// The line of `format`, then the text of `capture-pane -e -N`.
    pub(super) fn parse(reply: &str) -> io::Result<Self> {
        let bad = || io::Error::other("unexpected answer about the pane");
        let (line, text) = reply.split_once('\n').ok_or_else(bad)?;
        let words: Vec<_> = line.split(' ').collect();
        let (words, flags) = words.split_at_checked(13).ok_or_else(bad)?;
        let [x, y, visible, name, blinks, above, screen, added, other, wide, columns, rows, panes] =
            words
        else {
            return Err(bad());
        };
        let number = |word: &str| word.parse().map_err(|_| bad());
        let flag = |word: &str| match word {
            "1" => Ok(true),
            "0" => Ok(false),
            _ => Err(bad()),
        };
        let modes: Vec<_> = flags.iter().map(|w| flag(w)).collect::<Result<_, _>>()?;
        Ok(Self {
            cursor: (number(x)?, number(y)?),
            visible: flag(visible)?,
            shape: shape(name, blinks),
            lengths: Lengths {
                above: number(above)?,
                screen: number(screen)?,
                added: added.parse().ok(),
            },
            other_screen: flag(other)?,
            wide: number(wide)?,
            window: (number(columns)?, number(rows)?),
            panes: number(panes)?,
            modes: modes.try_into().map_err(|_| bad())?,
            text: text.to_owned(),
        })
    }

    /// Columns and rows of the pane.
    pub(super) fn size(&self) -> (usize, usize) {
        (self.wide, self.lengths.screen)
    }

    /// The size that the window needs for a pane of this size. What stands beside the pane now keeps its columns: a sidebar
    /// and the line between them. Above or below it stands a title at most.
    pub(super) fn window_for(&self, (columns, rows): (u16, u16)) -> Option<(usize, usize)> {
        let beside = self.window.0.checked_sub(self.wide)?;
        let above = self.window.1.checked_sub(self.lengths.screen)?;
        (above <= 1).then_some((beside + usize::from(columns), above + usize::from(rows)))
    }

    pub(super) fn bracketed(&self) -> bool {
        self.modes[0]
    }

    /// The first row to show when the pane is higher than our terminal: its end, but never without the cursor.
    fn top(&self, height: usize) -> usize {
        let last = self
            .text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim_end().is_empty())
            .last()
            .map_or(0, |(row, _)| row);
        (last.max(self.cursor.1) + 1)
            .saturating_sub(height)
            .min(self.cursor.1)
    }

    /// The first column to show when the pane is wider than our terminal: a cursor that can be seen stays in sight. It
    /// moves by a third of the width, not with each letter.
    fn left(&self, width: usize) -> usize {
        if !self.visible {
            return 0;
        }
        let step = (width / 3).max(1);
        let beyond = (self.cursor.0 + 1).saturating_sub(width);
        (beyond.div_ceil(step) * step)
            .min(self.wide.saturating_sub(width))
            .min(self.cursor.0)
    }
}

/// What stands on our terminal now. Only rows that changed are written again.
#[derive(Default)]
pub(super) struct Screen {
    size: (u16, u16),
    rows: Vec<String>,
    modes: [bool; MODES.len()],
    /// Row and column, counted from one. None: hidden.
    cursor: Option<(usize, usize)>,
    shape: u8,
    /// Whether our terminal may make arrow keys of the wheel.
    arrows: bool,
}

impl Screen {
    /// On the other screen, which this view uses, many terminals make arrow keys of the wheel. The program in the pane
    /// would take them for a choice of the person. So: keep the value, say what it is, and leave it. `reset` gives the old
    /// one back, also where a terminal can say it and not keep it.
    pub(super) const NO_ARROWS: &str = "\x1b[?1007s\x1b[?1007$p\x1b[?1007l";

    /// A pager or an editor in a shell scrolls by the arrow keys that a terminal makes of the wheel on the other screen. An
    /// agent has menus there, and they would move what is marked.
    pub(super) fn arrows(&mut self, out: &mut impl Write, allowed: bool) -> io::Result<()> {
        if self.arrows != allowed {
            self.arrows = allowed;
            write!(out, "\x1b[?1007{}", if allowed { 'h' } else { 'l' })?;
            out.flush()?;
        }
        Ok(())
    }

    /// Whether our terminal was asked to send what the mouse does. Then it is for the program.
    pub(super) fn mouse(&self) -> bool {
        self.modes[FIRST_MOUSE..].contains(&true)
    }

    /// Leaves the terminal as a shell expects it. `arrows`: it has said that it made arrow keys of the wheel before.
    pub(super) fn reset(out: &mut impl Write, arrows: bool) -> io::Result<()> {
        for (_, mode) in MODES {
            write!(out, "\x1b[?{mode}l")?;
        }
        if SHAPED.load(Ordering::Relaxed) {
            write!(out, "\x1b[0 q")?;
        }
        let arrows = if arrows { "\x1b[?1007h" } else { "" };
        // Rows of the view do not wrap, a shell's rows do.
        write!(out, "\x1b[?1007l\x1b[?1007r{arrows}\x1b[?7h\x1b[0m")
    }

    /// Some: our terminal was asked for paste marks, or to leave them, and has a question to answer when it obeys.
    pub(super) fn show(
        &mut self,
        out: &mut impl Write,
        frame: &Frame,
        size: (u16, u16),
    ) -> io::Result<Option<bool>> {
        let (width, height) = (usize::from(size.0), usize::from(size.1));
        let (top, left) = (frame.top(height), frame.left(width));
        // A click names a cell of our terminal. With rows or columns cut off before it, that is another one of the pane.
        let mut modes = frame.modes;
        if top > 0 || left > 0 {
            modes[FIRST_MOUSE..].fill(false);
        }
        let (x, y) = (frame.cursor.0 - left, frame.cursor.1);
        // After the last column tmux counts one further, and our terminal waits on the last one.
        let x = if x == width { x.saturating_sub(1) } else { x };
        let cursor =
            (frame.visible && x < width && y - top < height).then_some((y - top + 1, x + 1));
        self.shape(out, frame.shape)?;
        self.put(
            out,
            modes,
            rows(&frame.text, (top, left), height, width),
            cursor,
            size,
        )
    }

    /// Lines from the past of the pane, and a last row that says so. The mouse is free, to mark and copy text.
    /// `below`: how many lines are below these. 0: the frame is the present, because nothing is left of the past.
    pub(super) fn show_past(
        &mut self,
        out: &mut impl Write,
        frame: &Frame,
        (below, note): (usize, &str),
        size: (u16, u16),
    ) -> io::Result<Option<bool>> {
        let (width, height) = (usize::from(size.0), usize::from(size.1).saturating_sub(1));
        let mut modes = frame.modes;
        modes[FIRST_MOUSE..].fill(false);
        let (top, left) = if below == 0 {
            (frame.top(height), frame.left(width))
        } else {
            (0, 0)
        };
        let mut rows = rows(&frame.text, (top, left), height, width);
        rows.resize(height, String::new());
        let note = note.replace("{}", &below.to_string());
        rows.push(Pen::default().row(&format!("\x1b[7m {note} \x1b[0m"), 0, width));
        self.put(out, modes, rows, None, size)
    }

    fn shape(&mut self, out: &mut impl Write, shape: u8) -> io::Result<()> {
        if self.shape != shape {
            self.shape = shape;
            SHAPED.store(true, Ordering::Relaxed);
            write!(out, "\x1b[{shape} q")?;
            out.flush()?;
        }
        Ok(())
    }

    fn put(
        &mut self,
        out: &mut impl Write,
        modes: [bool; MODES.len()],
        mut rows: Vec<String>,
        cursor: Option<(usize, usize)>,
        size: (u16, u16),
    ) -> io::Result<Option<bool>> {
        let mut new = Vec::new();
        for ((_, mode), (old, now)) in MODES.iter().zip(self.modes.iter().zip(modes)).rev() {
            if *old != now {
                write!(new, "\x1b[?{mode}{}", if now { 'h' } else { 'l' })?;
            }
        }
        let asked = (modes[0] != self.modes[0]).then_some(modes[0]);
        if asked.is_some() {
            write!(new, "{QUESTION}")?;
        }
        self.modes = modes;
        if self.size != size {
            write!(new, "\x1b[0m\x1b[2J")?;
            self.rows.clear();
            self.size = size;
        }
        rows.resize(size.1.into(), String::new());
        for (at, row) in rows.iter().enumerate() {
            if self.rows.get(at) != Some(row) {
                write!(new, "\x1b[{};1H\x1b[0m\x1b[2K{row}", at + 1)?;
            }
        }
        self.rows = rows;
        if new.is_empty() && cursor == self.cursor {
            return Ok(None);
        }
        self.cursor = cursor;
        write!(out, "\x1b[?25l")?;
        out.write_all(&new)?;
        if let Some((row, column)) = cursor {
            write!(out, "\x1b[{row};{column}H\x1b[?25h")?;
        }
        out.flush()?;
        Ok(asked)
    }
}

/// Colours and attributes in force, each as the numbers that set it.
#[derive(Clone, Default, PartialEq)]
struct Style {
    attributes: Vec<String>,
    front: String,
    back: String,
    underline: String,
}

impl Style {
    /// Reads the numbers of one `ESC [ ... m`.
    fn set(&mut self, numbers: &str) {
        let mut words = numbers.split(';');
        while let Some(word) = words.next() {
            let code = word.split(':').next().unwrap_or("").parse().unwrap_or(0u32);
            let mut group = word.to_owned();
            if matches!(word, "38" | "48" | "58") {
                let kind = words.next().unwrap_or("5");
                group = format!("{group};{kind}");
                for _ in 0..if kind == "2" { 3 } else { 1 } {
                    group = format!("{group};{}", words.next().unwrap_or("0"));
                }
            }
            match code {
                0 => *self = Self::default(),
                30..=39 | 90..=97 => self.front = group,
                40..=49 | 100..=107 => self.back = group,
                58 | 59 => self.underline = group,
                _ if self.attributes.contains(&group) || self.attributes.len() > 15 => (),
                _ => self.attributes.push(group),
            }
        }
    }

    fn write(&self, out: &mut String) {
        out.push_str("\x1b[0");
        for part in self
            .attributes
            .iter()
            .chain([&self.front, &self.back, &self.underline])
            .filter(|part| !part.is_empty())
        {
            out.push(';');
            out.push_str(part);
        }
        out.push('m');
    }
}

/// tmux writes a colour once and keeps it for the rows below, so the state goes from row to row.
#[derive(Default)]
struct Pen {
    style: Style,
    drawing: bool,
}

/// The rows `top..top + height`, each one complete in itself, and of each the cells `left..left + width`.
fn rows(text: &str, (top, left): (usize, usize), height: usize, width: usize) -> Vec<String> {
    let mut pen = Pen::default();
    let all: Vec<_> = text
        .lines()
        .take(top + height)
        .map(|line| pen.row(line, left, width))
        .collect();
    all.into_iter().skip(top).collect()
}

impl Pen {
    fn row(&mut self, line: &str, left: usize, width: usize) -> String {
        let mut out = String::new();
        let mut written = None;
        let mut column = 0;
        let mut full = false;
        let mut chars = line.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\x1b' => self.escape(&mut chars),
                '\x0e' => self.drawing = true,
                '\x0f' => self.drawing = false,
                // The rest of a row that is too long still says which colours come next.
                _ if full => (),
                _ => {
                    let (ch, times, cells) = if ch == '\t' {
                        (' ', 8 - column % 8, 1)
                    } else {
                        let ch = clean_char(if self.drawing { line_drawing(ch) } else { ch });
                        (ch, 1, ch.width().unwrap_or(0))
                    };
                    for _ in 0..times {
                        let end = column + cells;
                        full = end > left + width;
                        if full {
                            break;
                        }
                        // An accent has no cell of its own and goes with the letter before it.
                        if end > left || left == 0 {
                            if written.as_ref() != Some(&self.style) {
                                self.style.write(&mut out);
                                written = Some(self.style.clone());
                            }
                            // Of a wide letter that begins outside only a blank is left.
                            out.push(if column < left { ' ' } else { ch });
                        }
                        column = end;
                    }
                }
            }
        }
        // Every row starts on an empty line, so plain spaces at its end say nothing.
        if written == Some(Style::default()) {
            out.truncate(out.trim_end_matches(' ').len());
        }
        out
    }

    /// Reads one control sequence to its end. Only colours and attributes change anything.
    fn escape(&mut self, chars: &mut std::str::Chars<'_>) {
        match chars.next() {
            Some('[') => {
                let mut numbers = String::new();
                for ch in chars {
                    match ch {
                        ' '..='?' => numbers.push(ch),
                        'm' if numbers.len() < 64
                            && numbers
                                .chars()
                                .all(|c| c.is_ascii_digit() || matches!(c, ';' | ':')) =>
                        {
                            return self.style.set(&numbers)
                        }
                        _ => return,
                    }
                }
            }
            // A title, a link, the clipboard: up to BEL or ESC \.
            Some(']' | 'P' | 'X' | '^' | '_') => {
                while let Some(ch) = chars.next() {
                    if ch == '\x07' || (ch == '\x1b' && chars.next().is_some()) {
                        return;
                    }
                }
            }
            Some(' '..='/') => {
                chars.find(|ch| !matches!(ch, ' '..='/'));
            }
            _ => (),
        }
    }
}

/// The letters of the VT100 line drawing set.
fn line_drawing(ch: char) -> char {
    match ch {
        '`' => '◆',
        'a' => '▒',
        'f' => '°',
        'g' => '±',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        _ => ch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str, width: usize) -> String {
        rows(line, (0, 0), 1, width).remove(0)
    }

    /// `meta`: the cursor, whether it is seen, and the modes. The lengths of the pane do not matter here.
    fn frame(meta: &str, text: &str) -> Frame {
        let words: Vec<_> = meta.split(' ').collect();
        let line = [
            &words[..3],
            &["default", "0", "0", "40", "7", "0", "1", "28", "41", "2"],
            &words[3..],
        ]
        .concat()
        .join(" ");
        Frame::parse(&format!("{line}\n{text}")).unwrap()
    }

    #[test]
    fn colours_and_attributes_come_through_as_numbers() {
        assert_eq!(
            one(
                "\x1b[1;4m\x1b[38;5;208m\x1b[44mbold\x1b[0m plain \x1b[38;2;10;200;30m\x1b[4:3mgreen",
                40
            ),
            "\x1b[0;1;4;38;5;208;44mbold\x1b[0m plain \x1b[0;4:3;38;2;10;200;30mgreen"
        );
        // Every number in one sequence, and a colour that is taken back.
        assert_eq!(
            one("\x1b[0;7;31;48;5;17mx\x1b[39my", 9),
            "\x1b[0;7;31;48;5;17mx\x1b[0;7;39;48;5;17my"
        );
    }

    #[test]
    fn a_colour_goes_on_in_the_next_row_also_from_rows_that_are_not_shown() {
        let text = "\x1b[41mabove, and a tail that is cut\x1b[1m\nred\n\x1b[0mplain";
        assert_eq!(
            rows(text, (1, 0), 5, 10),
            ["\x1b[0;1;41mred", "\x1b[0mplain"]
        );
    }

    #[test]
    fn nothing_but_colours_leaves_the_captured_text() {
        for (raw, shown) in [
            ("a\x1b]52;c;aGVsbG8=\x07b", "ab"),
            ("a\x1b]0;title\x1b\\b", "ab"),
            (
                "a\x1b]8;;https://example.invalid\x1b\\link\x1b]8;;\x1b\\b",
                "alinkb",
            ),
            ("a\x1bPq#0;2;0;0;0\x1b\\b", "ab"),
            ("a\x1b[2Jb\x1b[?1049hc\x1b[5;5Hd", "abcd"),
            ("a\x1b[>4;1mb\x1b[1$mc", "abc"),
            ("a\x1b(0b\x1bcc", "abc"),
            ("a\x1b]52;c;never ended", "a"),
            (
                "a\x07b\u{9b}31mc\u{202e}d",
                "a\u{fffd}b\u{fffd}31mc\u{fffd}d",
            ),
        ] {
            assert_eq!(one(raw, 40), format!("\x1b[0m{shown}"), "{raw:?}");
        }
    }

    #[test]
    fn random_text_gives_letters_and_colours_only() {
        const PARTS: [&str; 30] = [
            "\x1b",
            "\x1b[",
            "\x1b]",
            "\x1bP",
            "\x1b(",
            "\x1b\\",
            "\x07",
            "\u{9b}",
            "\u{9d}",
            "\u{90}",
            "52;c;",
            "38;5;",
            "58:2::1:2:3",
            "0",
            "31",
            "99999999999",
            ";",
            ":",
            "?",
            "m",
            "H",
            "\x0e",
            "\x0f",
            "\t",
            "q",
            " ",
            "漢",
            "e\u{301}",
            "\u{202e}",
            "\n",
        ];
        let mut seed = 7u64;
        let mut next = |below: usize| {
            // xorshift: the same texts in every run
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for _ in 0..20_000 {
            let text: String = (0..next(24)).map(|_| PARTS[next(PARTS.len())]).collect();
            let width = next(12);
            for row in rows(&text, (next(3), next(9)), 4, width) {
                let mut cells = 0;
                let mut chars = row.chars();
                while let Some(ch) = chars.next() {
                    if ch == '\x1b' {
                        let rest: String = chars.by_ref().take_while(|c| *c != 'm').collect();
                        assert!(rest.starts_with("[0"), "{text:?} gave {row:?}");
                        assert!(
                            rest[1..]
                                .chars()
                                .all(|c| c.is_ascii_digit() || matches!(c, ';' | ':')),
                            "{text:?} gave {row:?}"
                        );
                    } else {
                        assert_eq!(clean_char(ch), ch, "{text:?} gave {row:?}");
                        cells += ch.width().unwrap_or(0);
                    }
                }
                assert!(cells <= width, "{text:?} gave {row:?}");
            }
        }
    }

    #[test]
    fn lines_tabs_and_wide_letters_keep_their_cells() {
        assert_eq!(one("\x0elqk\x0fq", 9), "\x1b[0m┌─┐q");
        assert_eq!(one("a\tb\tc", 20), "\x1b[0ma       b       c");
        assert_eq!(one("a\tb", 5), "\x1b[0ma");
        // Half of a wide letter is not shown.
        assert_eq!(one("ab漢字", 5), "\x1b[0mab漢");
        assert_eq!(one("ab漢字", 6), "\x1b[0mab漢字");
        assert_eq!(one("e\u{301}x", 2), "\x1b[0me\u{301}x");
    }

    #[test]
    fn only_plain_spaces_at_the_end_of_a_row_are_left_out() {
        assert_eq!(one("\x1b[44mbar   ", 6), "\x1b[0;44mbar   ");
        assert_eq!(
            one("bar   \x1b[4m  \x1b[0m  ", 20),
            "\x1b[0mbar   \x1b[0;4m  \x1b[0m"
        );
        assert_eq!(one("\n", 6), "");
    }

    #[test]
    fn an_answer_is_read_or_refused() {
        assert_eq!(Frame::format().split(' ').count(), 13 + MODES.len());
        let good = frame("3 1 1 1 0 0 0 0 0 0", "a\nb");
        assert!(good.bracketed() && good.visible && good.cursor == (3, 1));
        assert_eq!(good.lengths.added, Some(7));
        // An older tmux does not know the counter and the shape of the cursor, and leaves their places empty.
        let older = Frame::parse("3 1 1   5 40  0 80 107 41 2 1 0 0 0 0 0 0\na").unwrap();
        assert!(older.lengths.added.is_none() && older.lengths.above == 5 && older.shape == 0);
        for bad in [
            "",
            "ok",
            "3 1 1 bar 0 0 40 7 0 80 107 41 2 1 0 0 0 0 0\n",
            "3 1 1 bar 0 0 40 7 0 80 107 41 2  0 0 0 0 0 0\n",
            "3 1 1 bar 0 0 40 7 0 80 107 41 2 2 0 0 0 0 0 0\n",
            "x 1 1 bar 0 0 40 7 0 80 107 41 2 1 0 0 0 0 0 0\n",
            "3 1 1 bar 0  40 7 0 80 107 41 2 1 0 0 0 0 0 0\n",
            "3 1 1 bar 0 0 40 7 - 80 107 41 2 1 0 0 0 0 0 0\n",
            "3 1 1 bar 0 0 40 7 0 80 107 41 1 0 0 0 0 0 0\n",
        ] {
            assert!(Frame::parse(bad).is_err(), "{bad:?}");
        }
    }

    /// A terminal has no size before somebody gives it one.
    #[test]
    fn a_terminal_of_any_size_can_show_a_pane() {
        for (x, width, height) in
            (0..12).flat_map(|x| (0..8).flat_map(move |w| (0..4).map(move |h| (x, w, h))))
        {
            let line = format!("{x} 1 1 bar 0 0 3 7 0 11 11 3 1 0 0 0 0 0 0 0");
            let frame = Frame::parse(&format!("{line}\none\n0123456789a\nthree\n")).unwrap();
            assert!(frame.left(width) <= x, "{x} in {width}");
            let size = (width as u16, height as u16);
            let mut screen = Screen::default();
            screen.show(&mut Vec::new(), &frame, size).unwrap();
            // The cursor is in sight. After the last column it waits on the last one.
            let shown = frame.visible && width > 0 && height > 0;
            assert_eq!(screen.cursor.is_some(), shown, "{x} in {width} x {height}");
            for below in [0, 3] {
                let note = (below, "{} lines back");
                screen
                    .show_past(&mut Vec::new(), &frame, note, size)
                    .unwrap();
            }
        }
    }

    #[test]
    fn a_window_grows_by_what_the_pane_needs_and_no_more() {
        let pane = |window: &str| {
            let line = format!("0 0 1 bar 0 0 40 7 0 80 {window} 0 0 0 0 0 0 0\na");
            Frame::parse(&line).unwrap()
        };
        for (window, wanted) in [
            // Alone, under a title, beside a sidebar of 26 columns.
            ("80 40 1", Some((120, 50))),
            ("80 41 1", Some((120, 51))),
            ("107 40 2", Some((147, 50))),
            // Above or below something else, and an answer that cannot be.
            ("80 60 2", None),
            ("70 40 1", None),
            ("80 39 1", None),
        ] {
            assert_eq!(pane(window).window_for((120, 50)), wanted, "{window}");
        }
    }

    #[test]
    fn the_wheel_makes_arrow_keys_only_where_it_was_allowed() {
        let mut screen = Screen::default();
        let mut out = Vec::new();
        for allowed in [false, true, true, false, false] {
            screen.arrows(&mut out, allowed).unwrap();
        }
        assert_eq!(out, b"\x1b[?1007h\x1b[?1007l");
        assert!(Screen::NO_ARROWS.ends_with("\x1b[?1007l"));
    }

    #[test]
    fn the_cursor_has_the_shape_that_the_program_gave_it() {
        let mut screen = Screen::default();
        let mut show = |name: &str| {
            let mut out = Vec::new();
            let frame =
                Frame::parse(&format!("0 0 1 {name} 0 40 7 0 1 1 40 1 0 0 0 0 0 0 0\na")).unwrap();
            screen.show(&mut out, &frame, (4, 1)).unwrap();
            String::from_utf8(out).unwrap()
        };
        // Nobody asked for one: the person's own cursor stays as it is.
        assert!(!show("default 1").contains(" q"));
        assert_eq!(show("bar 0"), "\x1b[6 q");
        assert_eq!(show("bar 0"), "");
        assert_eq!(show("block 1"), "\x1b[1 q");
        assert_eq!(show("underline 0"), "\x1b[4 q");
        assert_eq!(show("default 0"), "\x1b[0 q");
        let mut out = Vec::new();
        Screen::reset(&mut out, false).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("\x1b[0 q"));
    }

    #[test]
    fn a_narrow_terminal_follows_the_cursor_to_the_side() {
        // Thirty columns of a pane with fifty. The view moves by ten, and not beyond the last column.
        let left = |x: usize, wide, seen: bool| {
            Frame {
                wide,
                visible: seen,
                ..frame(&format!("{x} 0 1 0 0 0 0 0 0 0"), "")
            }
            .left(30)
        };
        for (x, first) in [
            (0, 0),
            (29, 0),
            (30, 10),
            (39, 10),
            (40, 20),
            (49, 20),
            (50, 20),
        ] {
            assert_eq!(left(x, 50, true), first, "{x}");
        }
        assert_eq!((left(30, 30, true), left(45, 50, false)), (0, 0));
        // A row that is cut before and behind. The first half of a wide letter, a tab, an accent at the edge.
        let cut = |line: &str, left| Pen::default().row(line, left, 4);
        assert_eq!(cut("abcdefgh", 2), "\x1b[0mcdef");
        assert_eq!(cut("a\u{4e2d}bcdef", 2), "\x1b[0m bcd");
        assert_eq!(cut("a\tbcd", 6), "\x1b[0m  bc");
        assert_eq!(cut("abe\u{301}cd", 3), "\x1b[0mcd");
        assert_eq!(cut("\x1b[31mabcdefgh", 6), "\x1b[0;31mgh");
        // The cursor stands where its letter is, and the mouse is off.
        let mut screen = Screen::default();
        let mut out = Vec::new();
        let seen = Frame {
            wide: 50,
            ..frame("44 0 1 0 0 1 0 0 0 1", &"0123456789".repeat(5))
        };
        screen.show(&mut out, &seen, (30, 2)).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("\x1b[1;1H\x1b[0m\x1b[2K\x1b[0m012345678901234567890123456789"));
        assert!(
            out.ends_with("\x1b[1;25H\x1b[?25h") && !out.contains("\x1b[?1000h"),
            "{out:?}"
        );
    }

    #[test]
    fn a_small_terminal_shows_the_end_of_the_pane_and_always_the_cursor() {
        let tall = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
        let top =
            |cursor: usize, text: &str| frame(&format!("0 {cursor} 1 0 0 0 0 0 0 0"), text).top(4);
        assert_eq!(top(9, tall), 6);
        // The input line of an agent has rows below it.
        assert_eq!(top(7, tall), 6);
        assert_eq!(top(2, tall), 2);
        // A shell at the start of a high pane.
        assert_eq!(top(1, "0\n1\n\n\n\n\n\n"), 0);
        assert_eq!(top(6, "0\n1\n\n\n\n\n\n"), 3);
    }

    #[test]
    fn only_what_changed_is_written_again() {
        let mut screen = Screen::default();
        let mut show = |meta: &str, text: &str, size| {
            let mut out = Vec::new();
            screen.show(&mut out, &frame(meta, text), size).unwrap();
            String::from_utf8(out).unwrap()
        };
        let first = show("1 0 1 1 1 0 0 0 0 0", "a  \nb\n", (4, 2));
        assert_eq!(
            first,
            "\x1b[?25l\x1b[?1h\x1b[?2004h\x1b[5n\x1b[0m\x1b[2J\
             \x1b[1;1H\x1b[0m\x1b[2K\x1b[0ma\x1b[2;1H\x1b[0m\x1b[2K\x1b[0mb\x1b[1;2H\x1b[?25h"
        );
        assert_eq!(
            show("2 1 1 1 1 0 0 0 0 0", "a\nbc\n", (4, 2)),
            "\x1b[?25l\x1b[2;1H\x1b[0m\x1b[2K\x1b[0mbc\x1b[2;3H\x1b[?25h"
        );
        // Nothing new: not one byte, so nothing blinks.
        assert_eq!(show("2 1 1 1 1 0 0 0 0 0", "a\nbc\n", (4, 2)), "");
        // A hidden cursor stays hidden, a mode ends, a new size paints all.
        assert_eq!(
            show("2 1 0 0 1 0 0 0 0 0", "a\nbc\n", (4, 2)),
            "\x1b[?25l\x1b[?2004l\x1b[5n"
        );
        assert!(show("2 1 0 0 1 0 0 0 0 0", "a\nbc\n", (5, 2)).contains("\x1b[2J"));
    }

    #[test]
    fn the_past_has_a_last_row_that_says_so() {
        let mut screen = Screen::default();
        let mut out = Vec::new();
        let seen = frame("1 0 1 1 0 1 0 0 0 1", "\x1b[31mold\nolder\n");
        screen
            .show_past(&mut out, &seen, (2, "{} back"), (12, 4))
            .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("\x1b[1;1H\x1b[0m\x1b[2K\x1b[0;31mold"));
        assert!(out.contains("\x1b[4;1H\x1b[0m\x1b[2K\x1b[0;7m 2 back "));
        // No cursor, and the mouse is not asked for: it marks text here.
        assert!(!out.contains("\x1b[?25h") && !out.contains("\x1b[?1000h"));
        // Nothing is left of the past: the rows with the cursor, as the present shows them.
        let mut out = Vec::new();
        let seen = frame("1 4 1 1 0 1 0 0 0 1", "one\ntwo\nthree\nfour\nfive\n");
        Screen::default()
            .show_past(&mut out, &seen, (0, "{} back"), (12, 4))
            .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("\x1b[1;1H\x1b[0m\x1b[2K\x1b[0mthree"),
            "{out:?}"
        );
        assert!(out.contains("\x1b[4;1H\x1b[0m\x1b[2K\x1b[0;7m 0 back "));
    }

    #[test]
    fn clicks_are_asked_for_only_when_rows_agree() {
        let mut screen = Screen::default();
        let mut out = Vec::new();
        let clicks = "0 3 1 0 0 1 0 0 0 1";
        screen
            .show(&mut out, &frame(clicks, "a\nb\nc\nd"), (4, 4))
            .unwrap();
        assert!(String::from_utf8_lossy(&out).starts_with("\x1b[?25l\x1b[?1006h\x1b[?1000h"));
        out.clear();
        screen
            .show(&mut out, &frame(clicks, "a\nb\nc\nd"), (4, 2))
            .unwrap();
        assert!(String::from_utf8_lossy(&out).starts_with("\x1b[?25l\x1b[?1006l\x1b[?1000l"));
    }
}
