//! What our own terminal sends, in batches that can be judged.
//! Keys mean the same in every paste mode. A paste does not, so each batch knows under which mode it was made.
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// Our terminal obeys a new mode a moment after it was asked. This question goes behind the wish for paste
/// marks. Terminals answer in order, so what comes in before the answer was made without marks.
pub(super) const QUESTION: &str = "\x1b[5n";
const ANSWER: &[u8] = b"\x1b[0n";
/// A terminal that has not answered by then never does.
const SILENT: Duration = Duration::from_secs(3);
/// How long the first part of a mark waits for its rest. One byte is also the Escape key, two are Alt and a
/// bracket, three or more are no key at all.
const ESCAPE: Duration = Duration::from_millis(30);
const CUT: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Keys,
    /// A part of a paste between its marks.
    Marked,
    /// A line end between other bytes: a paste without marks, or many keys at once.
    Lines,
}

#[derive(Debug, PartialEq)]
pub(super) struct Batch {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    /// Made before our terminal knew that the program wants paste marks.
    early: bool,
}

impl Batch {
    /// Whether this was made under another paste mode than the one of the pane now.
    pub(super) fn outdated(&self, marks_wanted: bool) -> bool {
        match self.kind {
            Kind::Keys => false,
            // Marks that nobody wants any more would arrive as text.
            Kind::Marked => !marks_wanted,
            // Each line end would act as Enter in a program that wants marks to prevent just that.
            Kind::Lines => marks_wanted && self.early,
        }
    }
}

pub(super) struct Typed {
    from: Receiver<Vec<u8>>,
    ready: VecDeque<Batch>,
    /// The last bytes, for a mark that is cut in two, and whether a paste is open.
    tail: Vec<u8>,
    open: bool,
    unanswered: usize,
    asked: Instant,
}

impl Typed {
    pub(super) fn new(from: Receiver<Vec<u8>>) -> Self {
        Self {
            from,
            ready: VecDeque::new(),
            tail: Vec::new(),
            open: false,
            unanswered: 0,
            asked: Instant::now(),
        }
    }

    /// Our terminal was asked for paste marks just now, with the question behind it.
    pub(super) fn asked(&mut self) {
        self.unanswered += 1;
        self.asked = Instant::now();
    }

    pub(super) fn next(&mut self, wait: Duration) -> Result<Batch, RecvTimeoutError> {
        let end = Instant::now() + wait;
        loop {
            if let Some(batch) = self.ready.pop_front() {
                return Ok(batch);
            }
            let bytes = self.whole(end.saturating_duration_since(Instant::now()))?;
            let mut rest = &bytes[..];
            while let Some(at) = rest.windows(ANSWER.len()).position(|part| part == ANSWER) {
                self.keep(&rest[..at]);
                self.unanswered = self.unanswered.saturating_sub(1);
                rest = &rest[at + ANSWER.len()..];
            }
            self.keep(rest);
        }
    }

    /// The next bytes. The first part of a mark is not given out ahead of its rest, because nobody can say
    /// yet whether the pane may have it.
    fn whole(&self, wait: Duration) -> Result<Vec<u8>, RecvTimeoutError> {
        let mut bytes = self.from.recv_timeout(wait)?;
        // No mark comes in more parts than it has bytes. Somebody can hold Escape down.
        for _ in 0..PASTE_START.len() {
            let cut = (1..PASTE_START.len()).rev().find(|n| {
                [PASTE_START, PASTE_END, ANSWER]
                    .iter()
                    .any(|mark| *n < mark.len() && bytes.ends_with(&mark[..*n]))
            });
            let hold = match cut {
                None => break,
                Some(1) => ESCAPE,
                Some(_) => CUT,
            };
            match self.from.recv_timeout(hold) {
                Ok(rest) => bytes.extend(rest),
                Err(_) => break,
            }
        }
        Ok(bytes)
    }

    fn keep(&mut self, bytes: &[u8]) {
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
        let line_end = bytes.iter().any(|b| matches!(b, b'\r' | b'\n'));
        self.ready.push_back(Batch {
            bytes: bytes.to_vec(),
            kind: if marked {
                Kind::Marked
            } else if line_end && bytes.len() > 1 {
                Kind::Lines
            } else {
                Kind::Keys
            },
            early: self.unanswered > 0 && self.asked.elapsed() < SILENT,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};
    use Kind::{Keys, Lines, Marked};

    const WAIT: Duration = Duration::from_secs(5);

    fn terminal() -> (Sender<Vec<u8>>, Typed) {
        let (tx, rx) = channel();
        (tx, Typed::new(rx))
    }

    fn kinds(batches: &[&[u8]]) -> Vec<Kind> {
        let (tx, mut typed) = terminal();
        batches
            .iter()
            .map(|b| {
                tx.send(b.to_vec()).unwrap();
                typed.next(WAIT).unwrap().kind
            })
            .collect()
    }

    #[test]
    fn a_batch_is_keys_a_marked_paste_or_lines() {
        let letter = "\u{11f}".as_bytes();
        assert_eq!(
            kinds(&[b"a", b"\r", b"\n", b"\x1b[A", letter, b"ab"]),
            [Keys; 6]
        );
        assert_eq!(kinds(&[b"a\rb", b"ls\n", b"x"]), [Lines, Lines, Keys]);
        assert_eq!(
            kinds(&[b"\x1b[200~one\n", b"\r", b"two\x1b[201~", b"\r"]),
            [Marked, Marked, Marked, Keys]
        );
    }

    #[test]
    fn the_first_part_of_a_mark_waits_for_its_rest() {
        let (tx, mut typed) = terminal();
        for whole in [
            &b"\x1b[200~one\n"[..],
            b"two\x1b[201~",
            b"\x1b[2~",
            b"\x1b[20~",
        ] {
            let start = whole.iter().position(|b| *b == 0x1b).unwrap();
            for cut in start + 1..(start + 6).min(whole.len()) {
                tx.send(whole[..cut].to_vec()).unwrap();
                tx.send(whole[cut..].to_vec()).unwrap();
                assert_eq!(typed.next(WAIT).unwrap().bytes, whole, "cut at {cut}");
            }
        }
        for part in [&b"a\x1b"[..], b"[20", b"0~b"] {
            tx.send(part.to_vec()).unwrap();
        }
        assert_eq!(typed.next(WAIT).unwrap().bytes, b"a\x1b[200~b");
        // A key that is complete does not wait. Escape waits a moment and comes alone.
        for key in [&b"\x1b[A"[..], b"x", b"\x1bb", b"\x1b[<0;3;4M"] {
            tx.send(key.to_vec()).unwrap();
            tx.send(b"next".to_vec()).unwrap();
            assert_eq!(typed.next(WAIT).unwrap().bytes, key);
            assert_eq!(typed.next(WAIT).unwrap().bytes, b"next");
        }
        let started = Instant::now();
        tx.send(b"\x1b".to_vec()).unwrap();
        assert_eq!(typed.next(WAIT).unwrap().bytes, b"\x1b");
        assert!(started.elapsed() >= ESCAPE);
        // The terminal is gone: what it sent last still counts, then the end.
        tx.send(b"\x1b[2".to_vec()).unwrap();
        drop(tx);
        assert_eq!(typed.next(WAIT).unwrap().bytes, b"\x1b[2");
        assert_eq!(typed.next(WAIT), Err(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn a_paste_is_refused_under_another_mode_than_it_was_made_in() {
        let (tx, mut typed) = terminal();
        let send = |bytes: &[u8], typed: &mut Typed| {
            tx.send(bytes.to_vec()).unwrap();
            typed.next(WAIT).unwrap()
        };
        // Nobody asked for marks: lines are lines. Marks that are not wanted are refused.
        assert!(!send(b"one\rtwo\r", &mut typed).outdated(false));
        assert!(send(b"\x1b[200~one\x1b[201~", &mut typed).outdated(false));
        assert!(!send(b"\x1b[200~one\x1b[201~", &mut typed).outdated(true));
        // Our terminal was told, and has not answered yet. A key is never outdated.
        typed.asked();
        assert!(send(b"one\rtwo\r", &mut typed).outdated(true));
        assert!(!send(b"\r", &mut typed).outdated(true));
        // The answer goes to nobody. What came before it is old, what comes behind it is new.
        let old = send(b"one\rtwo\r\x1b[0na\rb", &mut typed);
        assert_eq!(
            (&old.bytes[..], old.outdated(true)),
            (&b"one\rtwo\r"[..], true)
        );
        let new = typed.next(WAIT).unwrap();
        assert_eq!((&new.bytes[..], new.outdated(true)), (&b"a\rb"[..], false));
        // Two wishes need two answers, also when an answer is cut in two.
        typed.asked();
        typed.asked();
        tx.send(b"\x1b[0n\x1b[0".to_vec()).unwrap();
        tx.send(b"na\rb".to_vec()).unwrap();
        assert!(!typed.next(WAIT).unwrap().outdated(true));
        // An answer alone is no batch. A terminal that never answers does not stop the lines for ever.
        tx.send(b"\x1b[0n".to_vec()).unwrap();
        assert_eq!(
            typed.next(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout)
        );
        typed.asked();
        typed.asked = Instant::now() - SILENT;
        tx.send(b"a\rb".to_vec()).unwrap();
        assert!(!typed.next(WAIT).unwrap().outdated(true));
    }
}
