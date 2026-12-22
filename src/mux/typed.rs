//! What our own terminal sends, in batches that can be judged.
//! Keys mean the same in every paste mode. A paste does not, so each batch knows whether our terminal made
//! paste marks at that time.
use std::{
    collections::VecDeque,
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
/// On the way out: how long nothing has to come before the terminal counts as done, and how long it may go on.
const STILL: Duration = Duration::from_millis(500);
const ENDLESS: Duration = Duration::from_secs(20);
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

    /// Throws away what our terminal was sending when the view ended. The rest of a paste would reach the next
    /// program in the terminal, and a shell would run its lines. The question went out just now: what comes
    /// before its answer is from before. False: the terminal has not come to an end.
    pub(super) fn drain(self) -> bool {
        let mut due = self.given_up + self.wishes.len() + 1;
        let end = Instant::now() + ENDLESS;
        let mut tail = self.held;
        while Instant::now() < end {
            while let Some(at) = tail.windows(ANSWER.len()).position(|part| part == ANSWER) {
                tail.drain(..at + ANSWER.len());
                due -= 1;
                if due == 0 {
                    return true;
                }
            }
            tail.drain(..tail.len().saturating_sub(ANSWER.len() - 1));
            match self.from.recv_timeout(STILL) {
                Ok(bytes) => tail.extend(bytes),
                // It does not answer, or it is gone. Nothing is on its way.
                Err(_) => return true,
            }
        }
        false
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
            } else if self.given_up > 0 {
                self.given_up -= 1;
            } else if let Some(marks) = self.wishes.pop_front() {
                self.marks = marks;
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

    #[test]
    fn on_the_way_out_everything_up_to_the_answer_is_thrown_away() {
        let (terminal, mut typed) = Terminal::open();
        // One answer is still due from before, and one belongs to the question of the way out.
        typed.asked(true);
        for _ in 0..300 {
            terminal.sends(b"echo line\r");
        }
        terminal.sends(b"\x1b[0nmore\r\x1b[0");
        terminal.sends(b"n");
        let started = Instant::now();
        assert!(typed.drain());
        assert!(started.elapsed() < STILL);
        // A terminal that does not answer: done when nothing comes any more.
        let (terminal, typed) = Terminal::open();
        terminal.sends(b"text");
        let started = Instant::now();
        assert!(typed.drain());
        assert!(started.elapsed() >= STILL);
        drop(terminal);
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
