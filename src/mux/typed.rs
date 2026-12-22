//! What our own terminal sends, in batches that can be judged.
//! Keys mean the same in every paste mode. A paste does not, so each batch knows whether our terminal made
//! paste marks at that time.
use crate::i18n::{Lang, Msg};
use std::{
    collections::{hash_map::RandomState, VecDeque},
    hash::BuildHasher,
    io::Write,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

const PASTE_START: &[u8] = b"\x1b[200~";
pub(super) const PASTE_END: &[u8] = b"\x1b[201~";
/// Our terminal obeys a new paste mode a moment after it was asked. This question goes behind each such wish.
/// Terminals answer in order: what comes in before the answer was made under the old mode, what comes behind
/// it under the new one.
pub(super) const QUESTION: &str = "\x1b[5n";
const ANSWER: &[u8] = b"\x1b[0n";
/// A terminal that has not answered by then never does.
const SILENT: Duration = Duration::from_secs(2);
/// On the way out: the moment without a byte that ends it, the first pause before we ask again, and how long a
/// terminal may be silent that did answer before.
const QUIET: Duration = Duration::from_millis(100);
const STILL: Duration = Duration::from_millis(500);
const GONE: Duration = Duration::from_secs(30);
/// Letters without a pause and without paste marks. No hand types so many.
const BURST: usize = 256;
/// Two bytes or more of a mark are no key, so they may wait for the rest at any time.
const CUT: Duration = Duration::from_secs(1);
/// More letters than a hand types between two reads. A long paste comes in parts, and the first part may hold
/// no line end.
const HAND: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Keys,
    /// A part of a paste between its marks.
    Marked,
    /// A line end between other bytes, or many letters: a paste without marks, or many keys at once.
    Lines,
}

#[derive(Debug, PartialEq)]
pub(super) struct Batch {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    /// Whether a paste goes on behind this: its end mark has not come yet.
    pub open: bool,
    /// Whether our terminal put marks around a paste when it made this.
    marks: bool,
}

impl Batch {
    /// Whether this was made under another paste mode than the one of the pane now.
    pub(super) fn outdated(&self, marks_wanted: bool) -> bool {
        match self.kind {
            Kind::Keys => false,
            // Marks that nobody wants any more would arrive as text.
            Kind::Marked => !marks_wanted,
            // Each line end would act as Enter in a program that wants marks to prevent just that.
            Kind::Lines => marks_wanted && !self.marks,
        }
    }
}

pub(super) struct Typed {
    from: Receiver<Vec<u8>>,
    ready: VecDeque<Batch>,
    /// Read, but not given out yet: the first part of a mark, and until when it waits for the rest.
    held: Vec<u8>,
    held_until: Instant,
    /// The last bytes given out, for a mark that is cut in two, and whether a paste is open.
    tail: Vec<u8>,
    open: bool,
    /// Whether our terminal makes marks, by its last answer. Behind it what it was asked for since then, and how
    /// many answers would come too late to be waited for.
    marks: bool,
    wishes: VecDeque<bool>,
    given_up: usize,
    asked: Instant,
    /// Whether our terminal has ever answered.
    answers: bool,
    /// What came without marks since the last pause, and when it was a paste the last time.
    burst: usize,
    last: Instant,
    pasted: Option<Instant>,
}

fn chance() -> u64 {
    RandomState::new().hash_one(QUESTION)
}

/// Puts the cursor into three places by chance and asks each time where it is. The three answers in a row: a text would
/// have to hold some billions of them.
fn places(out: &mut impl Write) -> Option<Vec<u8>> {
    let (columns, rows) = crossterm::terminal::size().unwrap_or((80, 24));
    let (mut asks, mut answers) = (String::new(), String::new());
    for _ in 0..3 {
        let chance = chance();
        // An answer from the first row could be a key with a name.
        let row = rows.min(2 + (chance % u64::from(rows.max(2) - 1)) as u16);
        let column = 1 + ((chance >> 32) % u64::from(columns.max(1))) as u16;
        asks += &format!("\x1b[{row};{column}H\x1b[6n");
        answers += &format!("\x1b[{row};{column}R");
    }
    out.write_all(asks.as_bytes()).ok()?;
    out.flush().ok()?;
    Some(answers.into_bytes())
}

/// Four letters that are on every keyboard and look like no other.
fn new_word() -> String {
    const LETTERS: &[u8; 16] = b"bcdfghjkmnprstvz";
    let chance = chance();
    (0..4)
        .map(|n| LETTERS[(chance >> (4 * n)) as usize % LETTERS.len()] as char)
        .collect()
}

/// Whether a person has typed the word, letter by letter or at once, and nothing else since its first letter.
fn says(word: &str, said: &mut Vec<u8>, bytes: &[u8]) -> bool {
    let new = bytes.iter().map(u8::to_ascii_lowercase);
    let new: Vec<_> = new.filter(|b| !matches!(b, b'\r' | b'\n')).collect();
    said.extend(&new);
    if !word.as_bytes().starts_with(said) {
        *said = new;
    }
    if !word.as_bytes().starts_with(said) {
        said.clear();
    }
    said == word.as_bytes()
}

/// One line at the bottom.
fn tell(out: &mut impl Write, text: &str) {
    let _ = write!(out, "\x1b[999;1H\x1b[2K\x1b[0;7m {text} \x1b[0m").and_then(|()| out.flush());
}

/// The length of the first part of a mark or an answer at the end of these bytes.
fn cut(bytes: &[u8]) -> usize {
    let begins = |n: &usize| {
        [PASTE_START, PASTE_END, ANSWER]
            .iter()
            .any(|mark| *n < mark.len() && bytes.ends_with(&mark[..*n]))
    };
    (1..PASTE_START.len()).rev().find(begins).unwrap_or(0)
}

/// How many letters are in these bytes. Keys with a name and reports of the mouse are no letters.
fn letters(bytes: &[u8]) -> usize {
    let mut count = 0;
    let mut at = 0;
    while at < bytes.len() {
        at += match &bytes[at..] {
            // The old report of a click: three bytes behind it.
            [0x1b, b'[', b'M', ..] => 6,
            [0x1b, b'[', rest @ ..] => {
                3 + rest
                    .iter()
                    .take_while(|b| !(0x40..0x7f).contains(*b))
                    .count()
            }
            [0x1b, b'O', ..] => 3,
            [0x1b, ..] => 2,
            _ => {
                count += 1;
                1
            }
        };
    }
    count
}

fn kind(bytes: &[u8], marked: bool) -> Kind {
    let line_end = bytes.iter().any(|b| matches!(b, b'\r' | b'\n'));
    // Alt and Enter are two bytes and one key.
    let one_key = bytes.len() == 1 || matches!(bytes, [0x1b, _]);
    if marked {
        Kind::Marked
    } else if (line_end && !one_key) || letters(bytes) > HAND {
        Kind::Lines
    } else {
        Kind::Keys
    }
}

impl Typed {
    pub(super) fn new(from: Receiver<Vec<u8>>) -> Self {
        let now = Instant::now();
        Self {
            from,
            ready: VecDeque::new(),
            held: Vec::new(),
            held_until: now,
            tail: Vec::new(),
            open: false,
            marks: false,
            wishes: VecDeque::new(),
            given_up: 0,
            asked: now,
            answers: false,
            burst: 0,
            last: now,
            pasted: None,
        }
    }

    /// Our terminal was asked to make paste marks, or to leave them, just now, with the question behind it.
    pub(super) fn asked(&mut self, marks: bool) {
        self.wishes.push_back(marks);
        self.asked = Instant::now();
    }

    pub(super) fn next(&mut self, wait: Duration) -> Result<Batch, RecvTimeoutError> {
        let end = Instant::now() + wait;
        loop {
            if let Some(batch) = self.ready.pop_front() {
                return Ok(batch);
            }
            if !self.wishes.is_empty() && self.asked.elapsed() >= SILENT {
                self.marks = self.wishes[self.wishes.len() - 1];
                self.given_up += self.wishes.len();
                self.wishes.clear();
            }
            let now = Instant::now();
            let holds = !self.held.is_empty();
            if holds && now >= self.held_until {
                let bytes = std::mem::take(&mut self.held);
                self.give(&bytes);
                continue;
            }
            let until = if holds { end.min(self.held_until) } else { end };
            match self.from.recv_timeout(until.saturating_duration_since(now)) {
                Ok(bytes) => {
                    self.held.extend(bytes);
                    self.sort();
                }
                // Our terminal is gone. What it sent last still counts.
                Err(RecvTimeoutError::Disconnected) if holds => self.held_until = now,
                Err(RecvTimeoutError::Timeout) if until < end => (),
                Err(why) => return Err(why),
            }
        }
    }

    /// Throws away what our terminal still sends when the view ends. The rest of a paste would reach the next
    /// program in the terminal, and a shell would run its lines.
    ///
    /// What comes before the answer to a question is from before. A tmux between us and the terminal answers for
    /// itself, though, while the paste is still on its way to it. So no paste may be open either, and nothing may
    /// come for a moment. A paste without marks has no end that anybody could see: when one was cut, a person has to
    /// say that it is over, with a word that no paste can know.
    /// False: that was in doubt, and nothing has come for long.
    pub(super) fn drain(mut self, out: &mut impl Write, lang: Lang) -> bool {
        let begun = Instant::now();
        let (mut last, mut told) = (begun, false);
        let (mut quiet, mut pause) = (QUIET, STILL);
        let mut answer = places(out);
        let mut answered = false;
        let (mut word, mut said) = (None::<String>, Vec::new());
        let mut seen = std::mem::take(&mut self.tail);
        let mut bytes = std::mem::take(&mut self.held);
        self.pasted = self.pasted.filter(|at| at.elapsed() < GONE);
        loop {
            let marked = self.open;
            for &byte in &bytes {
                if answered {
                    // Somebody between us has answered, or a hand types on.
                    quiet = STILL;
                }
                seen.push(byte);
                if seen.ends_with(PASTE_START) {
                    self.open = true;
                } else if seen.ends_with(PASTE_END) {
                    self.open = false;
                } else if answer.as_ref().is_some_and(|answer| seen.ends_with(answer)) {
                    (answered, answer) = (true, None);
                }
                if seen.len() > 128 {
                    seen.drain(..64);
                }
            }
            if !marked && !self.open {
                self.count(&bytes);
            }
            let by_hand = word
                .as_ref()
                .is_some_and(|word| says(word, &mut said, &bytes));
            let over = answered && !self.open;
            // Nobody to ask: only a silence can say that it is over.
            let deaf = !answered && !self.open && (answer.is_none() || !self.answers);
            let sure = by_hand || ((over || deaf) && self.pasted.is_none());
            if !told && word.is_none() && !bytes.is_empty() && begun.elapsed() >= SILENT {
                told = true;
                tell(out, Msg::StillSending.text(lang));
            }
            let wait = if by_hand {
                QUIET
            } else if word.is_some() && !sure {
                pause
            } else if over {
                quiet
            } else if deaf {
                SILENT
            } else {
                pause
            };
            let left = GONE.saturating_sub(last.elapsed());
            bytes = match self.from.recv_timeout(wait.min(left)) {
                Ok(bytes) => {
                    last = Instant::now();
                    bytes
                }
                // Our terminal is gone, or it has come to its end.
                Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) if sure => return true,
                Err(RecvTimeoutError::Timeout) if last.elapsed() >= GONE => return false,
                Err(RecvTimeoutError::Timeout) => {
                    if word.is_none() && (over || deaf || last.elapsed() >= SILENT) {
                        let new = new_word();
                        tell(out, &Msg::PasteMayCome.text(lang).replace("{}", &new));
                        word = Some(new);
                    } else if !answered {
                        // Only the last question counts, so that no answer is on its way when we leave.
                        answer = places(out);
                    }
                    pause *= 2;
                    Vec::new()
                }
            };
        }
    }

    /// Counts what comes without paste marks and without a pause. So much at once is a paste.
    fn count(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let now = Instant::now();
        if now - self.last >= QUIET {
            self.burst = 0;
        }
        self.last = now;
        self.burst += letters(bytes);
        if self.burst >= BURST {
            self.pasted = Some(now);
        }
    }

    /// Takes a batch of keys back that tmux refused, because the program had changed its paste mode.
    /// One byte of a mark looks like the Escape key. The answer to the wish that went out since then says which
    /// of the two it was.
    pub(super) fn again(&mut self, batch: Batch) {
        if self.ready.is_empty() {
            let behind = std::mem::replace(&mut self.held, batch.bytes);
            self.held.extend(behind);
            self.sort();
        } else {
            self.ready.push_front(batch);
        }
    }

    /// Gives out what is read, as far as it can be judged.
    fn sort(&mut self) {
        let mut bytes = std::mem::take(&mut self.held);
        // The same bytes are text when no answer is due, or in the middle of a paste.
        while self.given_up + self.wishes.len() > 0 {
            let Some(at) = bytes.windows(ANSWER.len()).position(|part| part == ANSWER) else {
                break;
            };
            self.give(&bytes[..at]);
            if self.open {
                self.give(ANSWER);
            } else {
                self.answers = true;
                if self.given_up > 0 {
                    self.given_up -= 1;
                } else if let Some(marks) = self.wishes.pop_front() {
                    self.marks = marks;
                }
            }
            bytes.drain(..at + ANSWER.len());
        }
        let cut = cut(&bytes);
        let waits = !self.wishes.is_empty();
        if cut > 1 || (cut == 1 && waits) {
            self.held = bytes.split_off(bytes.len() - cut);
            self.held_until = if waits {
                self.asked + SILENT
            } else {
                Instant::now() + CUT
            };
        }
        self.give(&bytes);
    }

    fn give(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut marked = self.open;
        self.tail.extend(bytes);
        for part in self.tail.windows(PASTE_START.len()) {
            if part == PASTE_START {
                (self.open, marked) = (true, true);
            } else if part == PASTE_END {
                (self.open, marked) = (false, true);
            }
        }
        self.tail
            .drain(..self.tail.len().saturating_sub(PASTE_START.len() - 1));
        if marked {
            (self.burst, self.pasted) = (0, None);
        } else {
            self.count(bytes);
            if self.burst <= 4 {
                // One key after a pause: a hand. Everything comes in order, so the paste before it is over.
                self.pasted = None;
            }
        }
        self.ready.push_back(Batch {
            bytes: bytes.to_vec(),
            kind: kind(bytes, marked),
            open: self.open,
            marks: self.marks,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};
    use Kind::{Keys, Lines, Marked};

    const WAIT: Duration = Duration::from_secs(5);
    const SHORT: Duration = Duration::from_millis(60);

    struct Terminal(Sender<Vec<u8>>);

    impl Terminal {
        fn open() -> (Self, Typed) {
            let (tx, rx) = channel();
            (Self(tx), Typed::new(rx))
        }

        fn sends(&self, bytes: &[u8]) {
            self.0.send(bytes.to_vec()).unwrap();
        }
    }

    fn got(typed: &mut Typed) -> (Vec<u8>, Kind) {
        let batch = typed.next(WAIT).unwrap();
        (batch.bytes, batch.kind)
    }

    #[test]
    fn a_batch_is_keys_a_marked_paste_or_lines() {
        let (terminal, mut typed) = Terminal::open();
        for (bytes, kind) in [
            (&b"a"[..], Keys),
            (b"\r", Keys),
            (b"\n", Keys),
            (b"\x1b[A", Keys),
            ("\u{11f}".as_bytes(), Keys),
            (b"\x1b[<0;3;4M", Keys),
            (b"a\rb", Lines),
            (b"ls\n", Lines),
            (b"\x1b[200~one\n", Marked),
            (b"\r", Marked),
            (b"two\x1b[201~", Marked),
            (b"\r", Keys),
        ] {
            terminal.sends(bytes);
            assert_eq!(got(&mut typed), (bytes.to_vec(), kind));
        }
    }

    #[test]
    fn a_long_paste_is_known_by_its_first_part() {
        // The reader gives out 256 bytes at most, so the line end can be in the next part, or alone.
        assert_eq!(kind(&[b'a'; 256], false), Lines);
        assert_eq!(kind(&[b'a'; HAND], false), Keys);
        // Many reports of the mouse in one read, new and old, and a row of arrows are keys.
        assert_eq!(kind(&b"\x1b[<35;120;40M".repeat(19), false), Keys);
        assert_eq!(kind(&b"\x1b[M #!".repeat(42), false), Keys);
        assert_eq!(kind(&b"\x1b[A\x1bOB".repeat(40), false), Keys);
        // Alt and Enter are one key, also while an answer is on its way.
        assert_eq!(kind(b"\x1b\r", false), Keys);
        assert_eq!(kind(b"\x1b\rx", false), Lines);
    }

    #[test]
    fn a_paste_is_refused_under_another_mode_than_it_was_made_in() {
        let (terminal, mut typed) = Terminal::open();
        let next = |bytes: &[u8], typed: &mut Typed| {
            terminal.sends(bytes);
            typed.next(WAIT).unwrap()
        };
        // Nobody asked for marks: lines are lines. Marks that are not wanted are refused.
        assert!(!next(b"one\rtwo\r", &mut typed).outdated(false));
        assert!(next(b"\x1b[200~one\x1b[201~", &mut typed).outdated(false));
        assert!(!next(b"\x1b[200~one\x1b[201~", &mut typed).outdated(true));
        // Our terminal was told, and has not answered yet. A key is never outdated.
        typed.asked(true);
        assert!(next(b"one\rtwo\r", &mut typed).outdated(true));
        assert!(!next(b"\r", &mut typed).outdated(true));
        // The answer goes to nobody. What came before it is old, what comes behind it is new.
        let old = next(b"one\rtwo\r\x1b[0na\rb", &mut typed);
        assert_eq!(old.bytes, b"one\rtwo\r");
        assert!(old.outdated(true));
        let new = typed.next(WAIT).unwrap();
        assert_eq!(new.bytes, b"a\rb");
        assert!(!new.outdated(true));
        // Off and on again: two wishes need two answers, also when one is cut in two.
        typed.asked(false);
        typed.asked(true);
        assert!(next(b"\x1b[0na\rb\x1b[0", &mut typed).outdated(true));
        assert!(!next(b"nc\rd", &mut typed).outdated(true));
        // An answer alone is no batch.
        typed.asked(false);
        terminal.sends(b"\x1b[0n");
        assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
    }

    #[test]
    fn the_answer_says_whether_one_byte_was_escape_or_a_part_of_a_mark() {
        let paste = b"\x1b[200~one\r\x1b[201~";
        for at in 1..PASTE_START.len() {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(true);
            terminal.sends(b"\x1b[0n");
            assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
            // The program left the marks, and our terminal has not heard of it.
            typed.asked(false);
            terminal.sends(&paste[..at]);
            assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout), "{at}");
            terminal.sends(&paste[at..]);
            let batch = typed.next(WAIT).unwrap();
            assert_eq!((&batch.bytes[..], batch.kind), (&paste[..], Marked));
            assert!(batch.outdated(false));
        }
        // The Escape key: the answer comes behind it, so no rest can come.
        let (terminal, mut typed) = Terminal::open();
        typed.asked(true);
        terminal.sends(b"\x1b");
        assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
        terminal.sends(b"\x1b[0n");
        assert_eq!(got(&mut typed), (b"\x1b".to_vec(), Keys));
        // Without an open question Escape does not wait.
        let started = Instant::now();
        terminal.sends(b"\x1b");
        assert_eq!(got(&mut typed), (b"\x1b".to_vec(), Keys));
        assert!(started.elapsed() < SHORT);
    }

    #[test]
    fn a_refused_escape_is_looked_at_again() {
        let (terminal, mut typed) = Terminal::open();
        typed.asked(true);
        terminal.sends(b"\x1b[0n\x1b");
        let batch = typed.next(WAIT).unwrap();
        // tmux refused it: the program wants no marks any more, and our terminal was told so.
        typed.asked(false);
        typed.again(batch);
        assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
        terminal.sends(b"[200~one\r");
        assert_eq!(got(&mut typed), (b"\x1b[200~one\r".to_vec(), Marked));
        // Other keys come back at once, and in order.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"a");
        let batch = typed.next(WAIT).unwrap();
        terminal.sends(b"b");
        typed.asked(true);
        typed.again(batch);
        assert_eq!(got(&mut typed), (b"a".to_vec(), Keys));
        assert_eq!(got(&mut typed), (b"b".to_vec(), Keys));
    }

    #[test]
    fn an_answer_that_nobody_waits_for_is_text() {
        let (terminal, mut typed) = Terminal::open();
        let paste = b"\x1b[200~ab\x1b[0ncd\x1b[201~";
        terminal.sends(paste);
        assert_eq!(got(&mut typed), (paste.to_vec(), Marked));
        // An answer is due: in the middle of a paste the same bytes are still text, behind it they are the answer.
        typed.asked(true);
        terminal.sends(b"\x1b[200~ab\x1b[0ncd\x1b[201~\x1b[0nk");
        let mut all = Vec::new();
        while !all.ends_with(b"k") {
            let batch = typed.next(WAIT).unwrap();
            all.extend(batch.bytes);
        }
        assert_eq!(all, b"\x1b[200~ab\x1b[0ncd\x1b[201~k");
        assert!(typed.marks && typed.wishes.is_empty());
    }

    #[test]
    fn a_batch_knows_whether_its_paste_goes_on() {
        let (terminal, mut typed) = Terminal::open();
        for (bytes, open) in [
            (&b"a"[..], false),
            (b"\x1b[200~one", true),
            (b"two", true),
            (b"\x1b[201~", false),
            (b"\x1b[200~one\x1b[201~", false),
        ] {
            terminal.sends(bytes);
            assert_eq!(typed.next(WAIT).unwrap().open, open);
        }
    }

    /// Our side of a terminal that says where its cursor is, or keeps that to itself. A person types the word there.
    struct Asked {
        to: Sender<Vec<u8>>,
        answers: bool,
        written: Vec<u8>,
        word: bool,
    }

    impl Write for Asked {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.written.extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            let text = String::from_utf8(std::mem::take(&mut self.written)).unwrap();
            if self.answers && text.ends_with("\x1b[6n") {
                let places = text.replace("H\x1b[6n", "R");
                self.to.send(places.into_bytes()).unwrap();
            }
            if let Some((_, word)) = text.split_once("Type ") {
                self.word = true;
                // The first letter twice: a slip of the finger.
                for letter in word[..1].bytes().chain(word[..4].bytes()) {
                    self.to.send(vec![letter]).unwrap();
                }
            }
            Ok(())
        }
    }

    /// How long the way out takes, and whether it needed the word.
    fn drained(typed: Typed, terminal: &Terminal, answers: bool) -> (Duration, bool) {
        let begun = Instant::now();
        let mut out = Asked {
            to: terminal.0.clone(),
            answers,
            written: Vec::new(),
            word: false,
        };
        assert!(typed.drain(&mut out, Lang::En));
        (begun.elapsed(), out.word)
    }

    #[test]
    fn on_the_way_out_everything_up_to_the_answer_is_thrown_away() {
        for (start, end, word) in [(PASTE_START, PASTE_END, false), (b"", b"", true)] {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(true);
            terminal.sends(start);
            for _ in 0..300 {
                terminal.sends(b"echo line\r\x1b[0n\x1b[7;7R");
            }
            terminal.sends(end);
            // Without marks nobody can see the end of a paste. A person says it.
            let (time, asked) = drained(typed, &terminal, true);
            assert!((QUIET..STILL).contains(&time), "{time:?}");
            assert_eq!(asked, word);
            assert!(terminal.0.send(Vec::new()).is_err());
        }
    }

    #[test]
    fn an_early_answer_does_not_end_a_paste() {
        // A tmux between us and the terminal answers at once, while the paste is still on its way to it.
        let (terminal, typed) = Terminal::open();
        terminal.sends(PASTE_START);
        let writer = terminal.0.clone();
        let paste = std::thread::spawn(move || {
            for part in [&b"one\r"[..], b"two\r", b"three\r", PASTE_END] {
                std::thread::sleep(QUIET * 2);
                writer.send(part.to_vec()).unwrap();
            }
        });
        let (time, asked) = drained(typed, &terminal, true);
        paste.join().unwrap();
        assert!(time > QUIET * 8 && !asked, "{time:?} {asked}");
    }

    #[test]
    fn a_paste_is_so_much_at_once_and_a_hand_is_behind_it() {
        let (terminal, mut typed) = Terminal::open();
        let mut pasted = |bytes: &[u8]| {
            terminal.sends(bytes);
            while typed.next(SHORT).is_ok() {}
            typed.pasted.is_some()
        };
        assert!(!pasted(b"a line\r"));
        assert!(!pasted(&b"\x1b[<35;120;40M".repeat(40)));
        assert!(pasted(&[b'a'; BURST]));
        std::thread::sleep(QUIET);
        assert!(!pasted(b"x"));
        assert!(!pasted(&[PASTE_START, &[b'a'; BURST], PASTE_END].concat()));
    }

    #[test]
    fn a_silence_ends_it_only_for_a_terminal_that_never_answers() {
        let (terminal, typed) = Terminal::open();
        terminal.sends(b"text");
        let (time, asked) = drained(typed, &terminal, false);
        assert!(
            (SILENT..SILENT * 2).contains(&time) && !asked,
            "{time:?} {asked}"
        );
        // This one did answer before, and is silent now. A person ends it.
        let (terminal, mut typed) = Terminal::open();
        typed.asked(true);
        terminal.sends(ANSWER);
        assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
        let (time, asked) = drained(typed, &terminal, false);
        assert!(time > SILENT && asked, "{time:?} {asked}");
    }
    #[test]
    fn a_silent_terminal_counts_as_obeying() {
        let (terminal, mut typed) = Terminal::open();
        typed.asked(true);
        typed.asked = Instant::now() - SILENT;
        terminal.sends(b"a\rb");
        assert!(!typed.next(WAIT).unwrap().outdated(true));
        // Its answer comes after all. It says nothing of the next wish, and does not reach the pane.
        typed.asked(false);
        typed.asked(true);
        terminal.sends(b"\x1b[0nx");
        assert_eq!(got(&mut typed), (b"x".to_vec(), Keys));
        assert_eq!(typed.wishes.len(), 2);
        // A part of a mark does not wait for ever, and not longer than our terminal lives.
        typed.asked = Instant::now() + SHORT - SILENT;
        terminal.sends(b"\x1b");
        assert_eq!(got(&mut typed), (b"\x1b".to_vec(), Keys));
        terminal.sends(b"\x1b[2");
        drop(terminal);
        assert_eq!(got(&mut typed), (b"\x1b[2".to_vec(), Keys));
        assert_eq!(typed.next(WAIT), Err(RecvTimeoutError::Disconnected));
    }
}
