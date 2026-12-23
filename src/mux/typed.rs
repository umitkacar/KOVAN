//! What our own terminal sends, in batches that can be judged.
//! Keys mean the same in every paste mode. A paste does not, so each batch knows whether our terminal made
//! paste marks at that time.
use crate::i18n::{Lang, Msg};
use std::{
    collections::{hash_map::RandomState, VecDeque},
    hash::BuildHasher,
    io::Write,
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    time::{Duration, Instant},
};

const PASTE_START: &[u8] = b"\x1b[200~";
pub(super) const PASTE_END: &[u8] = b"\x1b[201~";
/// Our terminal obeys a new paste mode a moment after it was asked. This question goes behind each such wish.
/// Terminals answer in order: what comes in before the answer was made under the old mode, what comes behind
/// it under the new one.
pub(super) const QUESTION: &str = "\x1b[5n";
const ANSWER: &[u8] = b"\x1b[0n";
/// Asked once, before the first picture: make paste marks, do you make them now, leave them, and the question. A terminal
/// passes over a mode that it does not know, and answers the question all the same. Some show a letter of what they do not
/// know, and the first picture clears it.
pub(super) const FIRST: &str = "\x1b[?2004h\x1b[?2004$p\x1b[?2004l\x1b[5n";
/// The length of its word on a mode, and the numbers of the two that it is asked about: the marks, and whether it makes
/// arrow keys of the wheel.
const WORD: usize = 11;
const MARKS: &[u8] = b"2004";
const ARROWS: &[u8] = b"1007";
/// What a terminal says of its window: it is open, or closed to an icon. With `--sight` the one around us says these words
/// by itself, whenever somebody begins to see it or nobody does any more. No key sends them.
const SEEN: &[u8] = b"\x1b[1t";
const UNSEEN: &[u8] = b"\x1b[2t";
/// Our answer to the first of the two, when somebody wants one: the picture of now stands on the screen. What came before it
/// can be as old as the rest was, also bytes that came behind the word: another size draws the old picture anew. Terminals
/// pass over a number that they do not know. These four digits are KOVA on the keys of a phone.
pub(super) const PRESENT: &str = "\x1b]5682;present\x1b\\";
/// A terminal that has not answered by then never does.
const SILENT: Duration = Duration::from_secs(2);
/// On the way out: the moment without a byte that ends it, the first pause before we ask again, and how long a
/// terminal may be silent that did answer before.
const QUIET: Duration = Duration::from_millis(100);
const STILL: Duration = Duration::from_millis(500);
const GONE: Duration = Duration::from_secs(30);
/// Half a key is no key, so it may wait for its rest at any time. What a line has cut comes at once behind it.
const CUT: Duration = Duration::from_secs(1);
/// Escape alone is a key, too. It waits only as long as nobody notices.
const ESCAPE: Duration = Duration::from_millis(25);
/// More letters than a hand types between two reads. A long paste comes in parts, and the first part may hold
/// no line end.
const HAND: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Keys,
    /// A part of a paste between its marks.
    Marked,
    /// Text behind a line end, or many letters: a paste without marks, or many keys at once.
    Lines,
    /// No bytes. Our terminal says that nobody sees it any more, or that somebody does again.
    Unseen,
    Seen,
    /// No bytes. Our terminal has another size, or the view shall end.
    Woken,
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
            Kind::Keys | Kind::Unseen | Kind::Seen | Kind::Woken => false,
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
    /// Whether it has said that it makes marks when it is asked to.
    obeys: bool,
    /// Whether it has said that it made arrow keys of the wheel before we asked it not to.
    arrows: bool,
    /// Whether it makes marks now, by its own word. Text without them is typed by hand then.
    proven: bool,
    /// Text came without marks and without that word. It can be a part of a paste, and nobody sees where such a paste
    /// ends, also when our terminal makes marks for the next one.
    loose: bool,
    /// Whether the last text was a part of a paste without marks, and whether what is read now has come at once behind it.
    paste: bool,
    at_once: bool,
    /// How long we have waited since something came. The time in which we did something else is no silence.
    silent: Duration,
    /// Whether our terminal says who sees it.
    sight: bool,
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

/// Four digits, because they are on every keyboard.
fn new_code() -> String {
    (1000 + chance() % 9000).to_string()
}

/// Whether a person has typed the code: the first digit after a rest, and then nothing else but the others and Enter.
fn says(code: &str, said: &mut Vec<u8>, keys: &[u8], rested: bool) -> bool {
    let keys = keys.strip_suffix(b"\r").unwrap_or(keys);
    if !keys.is_empty() {
        let begun = !said.is_empty();
        said.extend(keys);
        if !(begun && code.as_bytes().starts_with(said)) {
            said.clear();
            if rested && code.as_bytes().starts_with(keys) {
                said.extend(keys);
            }
        }
    }
    said == code.as_bytes()
}

/// One line at the bottom.
fn tell(out: &mut impl Write, text: &str) {
    let _ = write!(out, "\x1b[999;1H\x1b[2K\x1b[0;7m {text} \x1b[0m").and_then(|()| out.flush());
}

/// How many bytes at the end of these are the beginning of something that has not come whole yet: a key with a name, a mark,
/// an answer, a report of the mouse, or a letter of more than one byte. Escape alone is the beginning of one, or a key.
fn cut(bytes: &[u8]) -> usize {
    // The old report of the mouse has three bytes behind it. In a large terminal they look like parts of letters.
    if let Some(at) = bytes.windows(3).rposition(|part| part == b"\x1b[M") {
        match bytes.len() - at {
            3..=5 => return bytes.len() - at,
            6 => return 0,
            _ => (),
        }
    }
    let rest = |b: &u8| matches!(b, 0x80..=0xbf);
    let known = bytes.iter().rev().take_while(|b| rest(b)).count();
    let (before, last) = bytes.split_at(bytes.len() - known);
    let letter = match before.last() {
        Some(0xc0..=0xdf) => 1,
        Some(0xe0..=0xef) => 2,
        Some(0xf0..=0xf7) => 3,
        _ => 0,
    };
    if last.len() < letter {
        // With Alt when Escape stands before it.
        let alt = before[..before.len() - 1].ends_with(b"\x1b");
        return 1 + known + usize::from(alt);
    }
    let Some(at) = bytes.iter().rposition(|b| *b == 0x1b) else {
        return 0;
    };
    let whole = match &bytes[at + 1..] {
        [] | [b'O'] => false,
        // Numbers and signs, and then the letter or `~` that ends it.
        [b'[', rest @ ..] => rest.len() > 30 || rest.iter().any(|b| !matches!(b, b' '..=b'?')),
        _ => true,
    };
    if whole {
        0
    } else {
        bytes.len() - at
    }
}

/// Whether these bytes begin with its word on a mode: `ESC [ ? mode ; state $ y`. Whether it is the one for the arrows, and
/// whether the mode is on. The states are: 0 not known, 1 on, 2 off, 3 always on, 4 always off.
fn word(bytes: &[u8]) -> Option<(bool, bool)> {
    let word = bytes.get(..WORD)?.strip_prefix(b"\x1b[?")?;
    let (mode, state) = word.split_at(4);
    let [b';', state @ b'0'..=b'4', b'$', b'y'] = state else {
        return None;
    };
    (mode == MARKS || mode == ARROWS).then_some((mode == ARROWS, matches!(state, b'1' | b'3')))
}

/// How many letters are in these bytes, spaces and line ends among them. Keys with a name, control keys and reports of the
/// mouse are no letters.
fn letters(bytes: &[u8]) -> usize {
    count(bytes, |_| true)
}

fn count(bytes: &[u8], wanted: fn(&u8) -> bool) -> usize {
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
            // Control keys, and the rest of a letter that takes more than one byte.
            [0..=8 | 11 | 12 | 14..=31 | 0x7f..=0xbf, ..] => 1,
            [byte, ..] => {
                count += usize::from(wanted(byte));
                1
            }
            [] => 1,
        };
    }
    count
}

fn line_end(byte: &u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

/// More than a hand types: a paste, or the first part of one, also when nobody has marked it.
pub(super) fn pasted(bytes: &[u8]) -> bool {
    letters(bytes) > HAND
}

/// Whether text goes on behind a line end. A few letters and Enter are no paste: a hand that types quickly, or a line that
/// stands still for a moment, gives them in one read, and they mean the same as one by one.
fn goes_on(bytes: &[u8]) -> bool {
    let first = bytes.iter().position(line_end);
    first.is_some_and(|at| count(&bytes[at + 1..], |byte| !line_end(byte)) > 0)
}

fn kind(bytes: &[u8]) -> Kind {
    if goes_on(bytes) || pasted(bytes) {
        Kind::Lines
    } else {
        Kind::Keys
    }
}

/// The last part of a paste can be as short as something typed, and its Enter would run it. `follows`: these bytes came at
/// once behind another part of a paste without marks.
fn kind_behind(bytes: &[u8], follows: bool) -> Kind {
    if follows && bytes.iter().any(line_end) {
        Kind::Lines
    } else {
        kind(bytes)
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
            obeys: false,
            arrows: false,
            proven: false,
            loose: false,
            paste: false,
            at_once: false,
            silent: Duration::ZERO,
            sight: false,
        }
    }

    /// Our terminal says whether somebody sees it. Until its first word somebody does.
    pub(super) fn sight(&mut self) {
        self.sight = true;
    }

    /// Whether the wheel made arrow keys on the other screen before we came.
    pub(super) fn arrows(&self) -> bool {
        self.arrows
    }

    /// Our terminal was asked to make paste marks, or to leave them, just now, with the question behind it.
    pub(super) fn asked(&mut self, marks: bool) {
        self.wishes.push_back(marks);
        self.asked = Instant::now();
        self.proven = false;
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
            let until = if holds { end.min(self.held_until) } else { end };
            let read = match self.from.try_recv() {
                // Only when nothing lies here. A computer under load comes back late, and the rest of the key has come
                // long ago: an arrow would become Escape, which stops an agent, and two letters.
                Err(_) if holds && now >= self.held_until => {
                    let bytes = std::mem::take(&mut self.held);
                    self.give(&bytes);
                    continue;
                }
                Err(TryRecvError::Empty) => {
                    let read = self.from.recv_timeout(until.saturating_duration_since(now));
                    self.silent += now.elapsed();
                    read
                }
                Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
                Ok(bytes) => Ok(bytes),
            };
            match read {
                Ok(bytes) if bytes.is_empty() => return Ok(self.event(Kind::Woken)),
                Ok(bytes) => {
                    // Behind an Escape that has waited long enough a letter is a key of its own.
                    let late = now >= self.held_until && self.held == b"\x1b";
                    if late && !matches!(bytes[0], b'[' | b'O') {
                        self.held.clear();
                        self.give(b"\x1b");
                    }
                    self.at_once = std::mem::take(&mut self.silent) < QUIET;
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
    /// The view leaves by itself only with a proof that nothing is on its way: its question is answered, no paste is
    /// open, nothing has come for a moment, and there was no text that could be a part of a paste without marks. Such
    /// a paste has no end that anybody could see, and a tmux between us and the terminal answers for itself while it is
    /// still coming. So a person says that it is over, with a code that no paste can know.
    /// False: nobody said it, and nothing has come for long.
    pub(super) fn drain(mut self, out: &mut impl Write, lang: Lang) -> bool {
        let begun = Instant::now();
        let (mut last, mut told) = (begun, false);
        let (mut quiet, mut pause) = (QUIET, STILL);
        let mut answer = places(out);
        let mut answered = false;
        let mut doubt = self.loose;
        let (mut code, mut said, mut rested) = (None::<String>, Vec::new(), false);
        let mut seen = std::mem::take(&mut self.tail);
        let mut bytes = std::mem::take(&mut self.held);
        // The beginning of an answer or a key that the line has cut. Its rest comes with the next read.
        let mut half = Vec::new();
        loop {
            // What came outside of a paste, and whether a part of one came too.
            let (mut keys, mut paste) = (std::mem::take(&mut half), self.open);
            for &byte in &bytes {
                if answered {
                    // Somebody between us has answered, or a hand types on.
                    quiet = STILL;
                }
                seen.push(byte);
                if !self.open {
                    keys.push(byte);
                }
                if seen.ends_with(PASTE_START) {
                    (self.open, paste) = (true, true);
                    keys.truncate(keys.len().saturating_sub(PASTE_START.len()));
                } else if seen.ends_with(PASTE_END) {
                    (self.open, paste) = (false, true);
                } else if answer.as_ref().is_some_and(|answer| seen.ends_with(answer)) {
                    (answered, answer) = (true, None);
                }
                if seen.len() > 128 {
                    seen.drain(..64);
                }
            }
            if !bytes.is_empty() {
                half = keys.split_off(keys.len() - cut(&keys));
            }
            // Our terminal makes no marks from here on.
            doubt |= letters(&keys) > 0;
            if matches!(keys.last(), Some(b'R' | b'n' | b'y')) && letters(&keys) == 0 {
                // A late answer of our terminal is no key.
                keys.clear();
            }
            if paste {
                // Nobody types a paste, and it ends what somebody had begun to type.
                said.clear();
                keys.clear();
            }
            let by_hand = code
                .as_ref()
                .is_some_and(|code| says(code, &mut said, &keys, rested));
            let over = answered && !self.open;
            // Nobody to ask: only a silence can say that it is over.
            let deaf = !answered && !self.open && (answer.is_none() || !self.answers);
            let sure = by_hand || ((over || deaf) && !doubt);
            if !told && code.is_none() && !bytes.is_empty() && begun.elapsed() >= SILENT {
                told = true;
                tell(out, Msg::StillSending.text(lang));
            }
            let wait = if by_hand {
                STILL
            } else if code.is_some() && !sure {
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
                Ok(bytes) if bytes.is_empty() => bytes,
                Ok(bytes) => {
                    rested = last.elapsed() >= STILL;
                    last = Instant::now();
                    bytes
                }
                // Our terminal is gone, or it has come to its end.
                Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) if sure => return true,
                Err(RecvTimeoutError::Timeout) if last.elapsed() >= GONE => return false,
                Err(RecvTimeoutError::Timeout) => {
                    if self.open {
                        // Its end mark may still come. Until then a code would be a part of it.
                        if !told && last.elapsed() >= SILENT {
                            told = true;
                            tell(out, Msg::StillSending.text(lang));
                        }
                    } else if code.is_none() && (over || deaf || last.elapsed() >= SILENT) {
                        let new = new_code();
                        tell(out, &Msg::PasteMayCome.text(lang).replace("{}", &new));
                        code = Some(new);
                    }
                    if !answered {
                        // Only the last question counts, so that no answer is on its way when we leave.
                        answer = places(out);
                    }
                    pause *= 2;
                    Vec::new()
                }
            };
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

    /// Keeps the first bytes of a batch without marks. The others come next, as if they had been read later.
    pub(super) fn split(&mut self, batch: &mut Batch, first: usize) {
        if first < batch.bytes.len() {
            // It was no paste by itself, but by what came before it. That holds for each part.
            let follows = batch.kind == Kind::Lines && kind(&batch.bytes) == Kind::Keys;
            let bytes = batch.bytes.split_off(first);
            batch.kind = kind_behind(&batch.bytes, follows);
            self.ready.push_front(Batch {
                kind: kind_behind(&bytes, follows),
                bytes,
                ..*batch
            });
        }
    }

    /// Not a key, but it has its place among them.
    fn event(&self, kind: Kind) -> Batch {
        Batch {
            bytes: Vec::new(),
            kind,
            open: self.open,
            marks: self.marks,
        }
    }

    /// Gives out what is read, as far as it can be judged.
    fn sort(&mut self) {
        let mut bytes = std::mem::take(&mut self.held);
        // The same bytes are text when no answer is due, or in the middle of a paste.
        loop {
            let due = self.given_up + self.wishes.len() > 0;
            // Its words come before its first answer, and not again.
            let found = (0..bytes.len()).find_map(|at| {
                let rest = &bytes[at..];
                if self.sight && (rest.starts_with(SEEN) || rest.starts_with(UNSEEN)) {
                    return Some((at, None, SEEN.len()));
                }
                let word = word(rest).filter(|_| due && !self.answers);
                let answer = (due && rest.starts_with(ANSWER)).then_some(ANSWER.len());
                Some((at, word, word.map(|_| WORD).or(answer)?))
            });
            let Some((at, word, length)) = found else {
                break;
            };
            self.give(&bytes[..at]);
            let found = &bytes[at..at + length];
            if self.open {
                self.give(found);
            } else if found == SEEN || found == UNSEEN {
                let kind = if found == SEEN {
                    Kind::Seen
                } else {
                    Kind::Unseen
                };
                self.ready.push_back(self.event(kind));
            } else if let Some((arrows, on)) = word {
                if arrows {
                    self.arrows = on;
                } else {
                    self.obeys = on;
                }
            } else {
                self.answers = true;
                if self.given_up > 0 {
                    self.given_up -= 1;
                } else if let Some(marks) = self.wishes.pop_front() {
                    self.marks = marks;
                    self.proven = self.obeys && marks && self.wishes.is_empty();
                }
            }
            bytes.drain(..at + length);
        }
        let cut = cut(&bytes);
        if cut > 0 {
            self.held = bytes.split_off(bytes.len() - cut);
            self.held_until = if !self.wishes.is_empty() {
                self.asked + SILENT
            } else if self.held == b"\x1b" {
                Instant::now() + ESCAPE
            } else {
                Instant::now() + CUT
            };
        }
        self.give(&bytes);
    }

    /// A paste with marks is a batch of its own. What stands before and behind it in the same read are keys.
    fn give(&mut self, mut bytes: &[u8]) {
        let find =
            |bytes: &[u8], mark: &[u8]| bytes.windows(mark.len()).position(|part| part == mark);
        while !bytes.is_empty() {
            let keys = if self.open {
                0
            } else {
                find(bytes, PASTE_START).unwrap_or(bytes.len())
            };
            let length = if keys > 0 {
                keys
            } else {
                find(bytes, PASTE_END).map_or(bytes.len(), |end| end + PASTE_END.len())
            };
            let (first, rest) = bytes.split_at(length);
            self.batch(first);
            bytes = rest;
        }
    }

    fn batch(&mut self, bytes: &[u8]) {
        let mut marked = self.open;
        let known = self.tail.len();
        self.tail.extend(bytes);
        // Where the text without marks begins in it.
        let mut behind = known;
        for (at, part) in self.tail.windows(PASTE_START.len()).enumerate() {
            if part == PASTE_START {
                (self.open, marked) = (true, true);
            } else if part == PASTE_END {
                (self.open, marked) = (false, true);
                behind = at + PASTE_END.len();
            }
        }
        if marked {
            // Everything comes in order. What came before a paste with marks is over.
            self.loose = false;
        }
        if !self.open && !self.proven && letters(&self.tail[behind..]) > 0 {
            self.loose = true;
        }
        self.tail
            .drain(..self.tail.len().saturating_sub(PASTE_START.len() - 1));
        let follows = self.paste && self.at_once;
        let kind = if marked {
            Kind::Marked
        } else {
            kind_behind(bytes, follows)
        };
        self.paste = kind == Kind::Lines || (follows && kind == Kind::Keys);
        // What else is in the same read has come with this.
        self.at_once = true;
        self.ready.push_back(Batch {
            bytes: bytes.to_vec(),
            kind,
            open: self.open,
            marks: self.marks,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};
    use Kind::{Keys, Lines, Marked, Seen, Unseen, Woken};

    const WAIT: Duration = Duration::from_secs(5);
    const SHORT: Duration = Duration::from_millis(60);

    /// Not known, on, off, always on, always off.
    const WORDS: [&[u8]; 5] = [
        b"\x1b[?2004;0$y",
        b"\x1b[?2004;1$y",
        b"\x1b[?2004;2$y",
        b"\x1b[?2004;3$y",
        b"\x1b[?2004;4$y",
    ];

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

    /// Nothing comes for a moment, and the view waits all the time.
    fn rest(typed: &mut Typed) {
        assert_eq!(typed.next(QUIET), Err(RecvTimeoutError::Timeout));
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
            (b"ls\rcd\r", Lines),
            (b"\ra", Lines),
            // Typed by hand, and the line has put it into one read.
            (b"ls\n", Keys),
            (b"q\r", Keys),
            (b"\x1b[A\r", Keys),
            (b"\r\r", Keys),
            (b"\r\x1b[B\r", Keys),
            (b"\x1b[200~one\n", Marked),
            (b"\r", Marked),
            (b"two\x1b[201~", Marked),
            (b"\r", Keys),
        ] {
            terminal.sends(bytes);
            assert_eq!(got(&mut typed), (bytes.to_vec(), kind));
            if kind == Lines {
                rest(&mut typed);
            }
        }
    }

    #[test]
    fn the_last_part_of_a_paste_is_no_typing() {
        let long = [b'a'; 256];
        for (parts, kinds) in [
            (vec![&b"reboot\r"[..]], vec![Lines]),
            (vec![b"reb", b"oot\r"], vec![Keys, Lines]),
            (vec![b"\r"], vec![Lines]),
            // Somebody has pressed an arrow at the same moment. It is a key, and what comes behind it is still the paste.
            (vec![b"\x1b[A", b"x\r"], vec![Keys, Lines]),
        ] {
            let (terminal, mut typed) = Terminal::open();
            terminal.sends(&long);
            for part in &parts {
                terminal.sends(part);
            }
            assert_eq!(got(&mut typed).1, Lines);
            // It waits for us while we do something else, for longer than a hand rests.
            std::thread::sleep(QUIET + SHORT);
            for (part, kind) in parts.iter().zip(kinds) {
                assert_eq!(got(&mut typed), (part.to_vec(), kind));
            }
            // After a rest it is somebody who types.
            rest(&mut typed);
            terminal.sends(b"ls\r");
            assert_eq!(got(&mut typed), (b"ls\r".to_vec(), Keys));
            terminal.sends(b"cd\r");
            assert_eq!(got(&mut typed), (b"cd\r".to_vec(), Keys));
        }
        // It comes while we do something else, and we had waited for it in vain for a moment.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(&long);
        assert_eq!(got(&mut typed).1, Lines);
        assert_eq!(typed.next(QUIET / 10), Err(RecvTimeoutError::Timeout));
        std::thread::sleep(QUIET + SHORT);
        terminal.sends(b"reboot\r");
        std::thread::sleep(QUIET / 10);
        assert_eq!(got(&mut typed), (b"reboot\r".to_vec(), Lines));
        // The view takes something out of the middle of it. Each part is judged as before.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(&long);
        terminal.sends(b"reb\x1b[<64;1;1Moot\r");
        assert_eq!(got(&mut typed).1, Lines);
        let mut batch = typed.next(WAIT).unwrap();
        typed.split(&mut batch, 3);
        assert_eq!((&batch.bytes[..], batch.kind), (&b"reb"[..], Keys));
        let mut batch = typed.next(WAIT).unwrap();
        typed.split(&mut batch, 10);
        assert_eq!(got(&mut typed), (b"oot\r".to_vec(), Lines));
        // Behind a paste with marks somebody types again at once.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"\x1b[200~one\rtwo\r\x1b[201~q\r");
        assert_eq!(got(&mut typed).1, Marked);
        assert_eq!(got(&mut typed), (b"q\r".to_vec(), Keys));
    }

    #[test]
    fn a_long_paste_is_known_by_its_first_part() {
        // The reader gives out 256 bytes at most, so the line end can be in the next part, or alone.
        assert_eq!(kind(&[b'a'; 256]), Lines);
        assert_eq!(kind(&[b'a'; HAND]), Keys);
        // Many reports of the mouse in one read, new and old, and a row of arrows are keys.
        assert_eq!(kind(&b"\x1b[<35;120;40M".repeat(19)), Keys);
        assert_eq!(kind(&b"\x1b[M #!".repeat(42)), Keys);
        assert_eq!(kind(&b"\x1b[A\x1bOB".repeat(40)), Keys);
        // Alt and Enter are one key, also while an answer is on its way.
        assert_eq!(kind(b"\x1b\r"), Keys);
        assert_eq!(kind(b"\x1b\rx"), Lines);
        assert_eq!(kind(b"one\r\x1b\ra\r"), Lines);
        assert_eq!(kind(b"one\r\x1b\r\r"), Keys);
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
        rest(&mut typed);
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
    fn its_word_on_the_marks_reaches_nobody() {
        for at in 1..WORDS[1].len() {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(true);
            terminal.sends(b"a");
            assert_eq!(got(&mut typed), (b"a".to_vec(), Keys));
            terminal.sends(&WORDS[1][..at]);
            assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout), "{at}");
            terminal.sends(&WORDS[1][at..]);
            terminal.sends(b"b");
            assert_eq!(got(&mut typed), (b"b".to_vec(), Keys), "{at}");
            assert!(typed.obeys && !typed.proven);
        }
        // In the middle of a paste it is text, and says nothing. Behind the first answer it is no word any more.
        let (terminal, mut typed) = Terminal::open();
        typed.asked(true);
        let paste = [PASTE_START, WORDS[1], PASTE_END].concat();
        terminal.sends(&paste);
        let mut all = Vec::new();
        while all.len() < paste.len() {
            all.extend(typed.next(WAIT).unwrap().bytes);
        }
        assert!(all == paste && !typed.obeys);
        terminal.sends(ANSWER);
        typed.asked(true);
        terminal.sends(WORDS[1]);
        assert_eq!(got(&mut typed).0, WORDS[1]);
        assert!(!typed.obeys);
    }

    #[test]
    fn it_says_whether_the_wheel_made_arrow_keys() {
        for (state, on) in [(0, false), (1, true), (2, false), (3, true), (4, false)] {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(false);
            let word = format!("\x1b[?1007;{state}$y");
            // Both words and the answer in one read, and then in two.
            let (first, rest) = word.as_bytes().split_at(5);
            terminal.sends(first);
            terminal.sends(&[rest, WORDS[1], ANSWER, b"k"].concat());
            assert_eq!(got(&mut typed), (b"k".to_vec(), Keys), "{state}");
            assert!(typed.arrows() == on && typed.obeys, "{state}");
            // Afterwards it is text.
            typed.asked(true);
            terminal.sends(b"\x1b[?1007;1$y");
            assert_eq!(got(&mut typed).0, b"\x1b[?1007;1$y");
            assert_eq!(typed.arrows(), on);
        }
        // Another mode, or something else: nobody has asked for it.
        for other in [
            &b"\x1b[?1006;1$y"[..],
            b"\x1b[?1007;5$y",
            b"\x1b[?1007;1$z",
            b"\x1b[?1007;1",
        ] {
            assert_eq!(word(other), None);
        }
    }

    #[test]
    fn our_terminal_says_whether_somebody_sees_it() {
        // Nobody has said that it does: a program in a terminal like that may want these bytes.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(UNSEEN);
        assert_eq!(got(&mut typed), (UNSEEN.to_vec(), Keys));
        let (terminal, mut typed) = Terminal::open();
        typed.sight();
        for (word, kind) in [(UNSEEN, Unseen), (SEEN, Seen), (UNSEEN, Unseen)] {
            terminal.sends(word);
            assert_eq!(got(&mut typed), (Vec::new(), kind));
        }
        // Between keys, cut anywhere, and with the answer to a question: each at its place, and the keys arrive as they are.
        for at in 1..SEEN.len() {
            typed.asked(true);
            terminal.sends(&[b"a\x1b", &SEEN[..at]].concat());
            terminal.sends(&[&SEEN[at..], b"b", ANSWER, UNSEEN, b"c"].concat());
            let (mut keys, mut row) = (Vec::new(), Vec::new());
            while !keys.ends_with(b"c") {
                let batch = typed.next(WAIT).unwrap();
                keys.extend(batch.bytes);
                if batch.kind != Keys {
                    row.push((batch.kind, keys.clone()));
                }
            }
            assert_eq!(keys, b"a\x1bbc", "{at}");
            assert_eq!(
                row,
                [(Seen, b"a\x1b".to_vec()), (Unseen, b"a\x1bb".to_vec())]
            );
            assert!(typed.marks);
        }
        // In the middle of a paste it is text.
        terminal.sends(b"\x1b[200~one\x1b[1ttwo\x1b[201~");
        let mut all = Vec::new();
        while !all.ends_with(PASTE_END) {
            all.extend(typed.next(WAIT).unwrap().bytes);
        }
        assert_eq!(all, b"\x1b[200~one\x1b[1ttwo\x1b[201~");
    }

    #[test]
    fn an_empty_read_ends_the_wait_and_changes_nothing() {
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"\x1b[<64;1");
        terminal.sends(b"");
        assert_eq!(got(&mut typed), (Vec::new(), Woken));
        // Half a key goes on waiting for its rest.
        terminal.sends(b";1M");
        assert_eq!(got(&mut typed), (b"\x1b[<64;1;1M".to_vec(), Keys));
        // On the way out it is no byte that somebody sent.
        terminal.sends(b"");
        let (time, asked) = drained(typed, &terminal, true);
        assert!(time < STILL && !asked, "{time:?} {asked}");
    }

    #[test]
    fn a_batch_in_two_parts_is_judged_as_if_it_had_come_in_two_reads() {
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"ab\rcd");
        terminal.sends(b"e");
        let mut batch = typed.next(WAIT).unwrap();
        assert_eq!(batch.kind, Lines);
        typed.split(&mut batch, 5);
        assert_eq!((&batch.bytes[..], batch.kind), (&b"ab\rcd"[..], Lines));
        typed.split(&mut batch, 2);
        assert_eq!((&batch.bytes[..], batch.kind), (&b"ab"[..], Keys));
        let mut rest = typed.next(WAIT).unwrap();
        assert_eq!((&rest.bytes[..], rest.kind), (&b"\rcd"[..], Lines));
        typed.split(&mut rest, 1);
        assert_eq!((&rest.bytes[..], rest.kind), (&b"\r"[..], Keys));
        // tmux has refused it: it comes first again.
        typed.again(rest);
        for (bytes, kind) in [(&b"\r"[..], Keys), (b"cd", Keys), (b"e", Keys)] {
            assert_eq!(got(&mut typed), (bytes.to_vec(), kind));
        }
    }

    #[test]
    fn a_rest_that_lies_here_already_is_never_too_late() {
        for (key, first) in [
            (&b"\x1b[A"[..], 1),
            (b"\x1bOB", 1),
            (b"\x1b[200~p\r1\x1b[201~", 1),
            (b"\x1b[1;2A", 4),
            ("\u{11f}".as_bytes(), 1),
        ] {
            let (terminal, mut typed) = Terminal::open();
            // The computer did something else for longer than half a key waits.
            typed.held.extend(&key[..first]);
            typed.held_until = Instant::now();
            terminal.sends(&key[first..]);
            assert_eq!(got(&mut typed).0, key);
            rest(&mut typed);
        }
        // Escape is a key, however late we look, and a letter that was typed behind it is another one.
        for lies_here in [false, true] {
            let (terminal, mut typed) = Terminal::open();
            typed.held.extend(b"\x1b");
            typed.held_until = Instant::now();
            if lies_here {
                terminal.sends(b"y");
            }
            assert_eq!(got(&mut typed), (b"\x1b".to_vec(), Keys));
            if !lies_here {
                terminal.sends(b"y");
            }
            assert_eq!(got(&mut typed), (b"y".to_vec(), Keys));
        }
    }

    #[test]
    fn half_a_key_waits_for_its_rest() {
        for key in [
            &b"\x1b[<64;120;40M"[..],
            b"\x1b[MCy1",
            b"\x1b[M \xc5\xc5",
            b"\x1b[M \xe4\x1b",
            b"\x1b[6;2~",
            b"\x1b[A",
            b"\x1bOA",
            "ü".as_bytes(),
            "中".as_bytes(),
            "\x1b😀".as_bytes(),
        ] {
            for at in 1..key.len() {
                let (terminal, mut typed) = Terminal::open();
                terminal.sends(&[b"a", &key[..at]].concat());
                assert_eq!(got(&mut typed), (b"a".to_vec(), Keys), "{key:?} {at}");
                terminal.sends(&key[at..]);
                assert_eq!(got(&mut typed), (key.to_vec(), Keys), "{key:?} {at}");
            }
        }
        // Something that never ends does not wait for ever, and what is whole does not wait.
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"\x1b[<12");
        assert_eq!(typed.next(SHORT), Err(RecvTimeoutError::Timeout));
        assert_eq!(got(&mut typed), (b"\x1b[<12".to_vec(), Keys));
        for whole in [
            &b"\x1b[A"[..],
            b"\x1bk",
            b"ab",
            "aü".as_bytes(),
            b"\xbf",
            b"\xe4bc",
            b"\x1b[M \xc5\xc5",
            b"\x1b[M \xc5\xc5a",
        ] {
            assert_eq!(cut(whole), 0, "{whole:?}");
        }
    }

    #[test]
    fn a_paste_is_a_batch_of_its_own() {
        let (terminal, mut typed) = Terminal::open();
        terminal.sends(b"\r\x1b[200~one\r\x1b[201~k\x1b[200~two\x1b[201~\x1b[200~three");
        terminal.sends(b"\r\x1b[201~\x1b[B");
        for (bytes, kind, open) in [
            (&b"\r"[..], Keys, false),
            (b"\x1b[200~one\r\x1b[201~", Marked, false),
            (b"k", Keys, false),
            (b"\x1b[200~two\x1b[201~", Marked, false),
            (b"\x1b[200~three", Marked, true),
            (b"\r\x1b[201~", Marked, false),
            (b"\x1b[B", Keys, false),
        ] {
            let batch = typed.next(WAIT).unwrap();
            assert_eq!(
                (&batch.bytes[..], batch.kind, batch.open),
                (bytes, kind, open)
            );
        }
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

    /// Our side of a terminal that says where its cursor is, or keeps that to itself. A person types the code there.
    struct Asked {
        to: Sender<Vec<u8>>,
        answers: bool,
        /// How many bytes of an answer come in one read.
        piece: usize,
        written: Vec<u8>,
        code: bool,
        /// What the person does when the code is asked for: each thing after its own rest.
        types: fn(&str) -> Vec<(Duration, String)>,
    }

    const REST: Duration = Duration::from_millis(600);

    /// A slip of the finger, and then the code.
    fn a_slip(code: &str) -> Vec<(Duration, String)> {
        let mut all = vec![(REST, "x".to_owned())];
        all.push((REST, code[..1].to_owned()));
        all.extend(code[1..].chars().map(|c| (Duration::ZERO, c.to_string())));
        all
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
                for piece in places.as_bytes().chunks(self.piece) {
                    self.to.send(piece.to_vec()).unwrap();
                }
            }
            if let Some((_, code)) = text.split_once("Type ") {
                self.code = true;
                let (to, all) = (self.to.clone(), (self.types)(&code[..4]));
                std::thread::spawn(move || {
                    for (rest, keys) in all {
                        std::thread::sleep(rest);
                        let _ = to.send(keys.into_bytes());
                    }
                });
            }
            Ok(())
        }
    }

    /// How long the way out takes, and whether it needed the code.
    fn drained(typed: Typed, terminal: &Terminal, answers: bool) -> (Duration, bool) {
        drained_by(typed, terminal, answers, a_slip)
    }

    fn drained_by(
        typed: Typed,
        terminal: &Terminal,
        answers: bool,
        types: fn(&str) -> Vec<(Duration, String)>,
    ) -> (Duration, bool) {
        let begun = Instant::now();
        let mut out = Asked {
            to: terminal.0.clone(),
            answers,
            piece: usize::MAX,
            written: Vec::new(),
            code: false,
            types,
        };
        assert!(typed.drain(&mut out, Lang::En));
        (begun.elapsed(), out.code)
    }

    #[test]
    fn on_the_way_out_everything_up_to_the_answer_is_thrown_away() {
        for (start, end, code) in [(PASTE_START, PASTE_END, false), (b"", b"", true)] {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(true);
            terminal.sends(start);
            for _ in 0..300 {
                terminal.sends(b"echo line\r\x1b[0n\x1b[7;7R");
            }
            terminal.sends(end);
            // Without marks nobody can see the end of a paste. A person says it.
            let (time, asked) = drained(typed, &terminal, true);
            let limit = if code { SILENT * 2 } else { STILL };
            assert!(
                (QUIET..limit).contains(&time) && asked == code,
                "{time:?} {asked}"
            );
            assert!(terminal.0.send(Vec::new()).is_err());
        }
    }

    #[test]
    fn an_answer_that_the_line_cuts_is_no_text() {
        for piece in 1..12 {
            let (terminal, typed) = Terminal::open();
            terminal.sends(b"\x1b[A");
            let begun = Instant::now();
            let mut out = Asked {
                to: terminal.0.clone(),
                answers: true,
                piece,
                written: Vec::new(),
                code: false,
                types: a_slip,
            };
            assert!(typed.drain(&mut out, Lang::En));
            assert!(!out.code && begun.elapsed() < SILENT, "{piece}");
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
    fn text_without_marks_is_a_doubt_where_a_paste_could_have_none() {
        let mouse = b"\x1b[<35;120;40M\x1b[M #!";
        for (reads, doubt) in [
            // Keys with a name, control keys and the mouse are no text. One letter is.
            (vec![&b"\x1b[A\x1bOB\x03\x7f\x1d"[..], mouse], false),
            (vec![b"x"], true),
            (vec![b"\r"], true),
            // A paste with marks proves that everything before it is over, as soon as it begins.
            (
                vec![b"x", PASTE_START, b"one\r", PASTE_END, b"\x1b[A"],
                false,
            ),
            (vec![PASTE_START, PASTE_END, b"x"], true),
            (vec![b"\x1b[200~one\r\x1b[201~x"], true),
            (vec![b"\x1b[200~one\r\x1b[201~\x1b[A"], false),
            (vec![b"x\x1b[200~one\r\x1b[201~"], false),
        ] {
            let (terminal, mut typed) = Terminal::open();
            for bytes in &reads {
                terminal.sends(bytes);
            }
            while typed.next(SHORT).is_ok() {}
            assert_eq!(typed.loose, doubt, "{reads:?}");
        }
        // A terminal that has said that it makes marks: there a letter is typed by hand. One that only answers may have
        // passed over the wish.
        for (word, sure) in WORDS
            .into_iter()
            .zip([false, true, false, true, false])
            .chain([(&b""[..], false)])
        {
            let (terminal, mut typed) = Terminal::open();
            typed.asked(false);
            typed.asked(true);
            if !word.is_empty() {
                terminal.sends(word);
            }
            terminal.sends(ANSWER);
            terminal.sends(ANSWER);
            terminal.sends(b"by hand");
            assert_eq!(got(&mut typed), (b"by hand".to_vec(), Keys));
            assert_eq!(typed.loose, !sure, "{word:?}");
            if sure {
                let (time, asked) = drained(typed, &terminal, true);
                assert!(time < STILL && !asked, "{time:?} {asked}");
            }
        }
        // Text from before its answer can be the beginning of a slow paste, and what comes behind the answer the rest of it.
        // After the wish to leave the marks there is no such word either.
        for wishes in [&[true][..], &[true, false]] {
            let (terminal, mut typed) = Terminal::open();
            for wish in wishes {
                typed.asked(*wish);
            }
            terminal.sends(b"early");
            while typed.next(SHORT).is_ok() {}
            terminal.sends(ANSWER);
            terminal.sends(b"late");
            while typed.next(SHORT).is_ok() {}
            assert!(typed.loose);
        }
    }

    #[test]
    fn a_paste_ends_what_somebody_had_begun_to_type() {
        fn paste() -> String {
            "\x1b[200~one\r\x1b[201~".to_owned()
        }
        // Two digits, a paste, and the other two; the whole code, and a paste before it could count, which takes its time
        // to end. Only the code at the end counts.
        let halves: fn(&str) -> Vec<(Duration, String)> = |code| {
            vec![
                (REST, code[..2].to_owned()),
                (Duration::ZERO, paste()),
                (REST, code[2..].to_owned()),
                (REST * 2, code.to_owned()),
            ]
        };
        let whole: fn(&str) -> Vec<(Duration, String)> = |code| {
            vec![
                (REST, code.to_owned()),
                (QUIET, paste()[..8].to_owned()),
                (REST * 2, paste()[8..].to_owned()),
                (REST, code.to_owned()),
            ]
        };
        for types in [halves, whole] {
            let (terminal, typed) = Terminal::open();
            terminal.sends(b"x");
            let (time, asked) = drained_by(typed, &terminal, true, types);
            assert!(asked && time > REST * 4 + STILL, "{time:?}");
        }
        // A short paste in one read, and nothing behind it: no doubt at all.
        let (terminal, typed) = Terminal::open();
        terminal.sends(paste().as_bytes());
        let (time, asked) = drained(typed, &terminal, true);
        assert!(!asked && time < SILENT, "{time:?}");
    }

    #[test]
    fn the_code_counts_after_a_rest_and_alone() {
        let typed = |reads: &[(&[u8], bool)]| {
            let mut said = Vec::new();
            let mut sure = false;
            for (keys, rested) in reads {
                sure = says("1123", &mut said, keys, *rested);
            }
            sure
        };
        assert!(typed(&[
            (b"1", true),
            (b"1", false),
            (b"2", true),
            (b"3", false)
        ]));
        assert!(typed(&[(b"1123\r", true)]) && typed(&[(b"1123", true), (b"\r", false)]));
        // In the middle of something, behind a wrong key, or with something behind it.
        assert!(!typed(&[(b"1123", false)]) && !typed(&[(b"line-1123", true)]));
        assert!(!typed(&[(b"11", true), (b"9", false), (b"23", false)]));
        assert!(!typed(&[(b"1123", true), (b"4", false)]));
        assert!(typed(&[(b"9", true), (b"1123", true)]));
    }

    #[test]
    fn a_paste_without_its_end_is_waited_for_and_takes_no_code() {
        let (terminal, typed) = Terminal::open();
        terminal.sends(b"\x1b[200~one\r");
        let end = terminal.0.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SILENT * 2);
            end.send(PASTE_END.to_vec()).unwrap();
        });
        let (time, asked) = drained(typed, &terminal, true);
        assert!(time > SILENT * 2 && !asked, "{time:?} {asked}");
    }

    #[test]
    fn a_silence_ends_it_only_for_a_terminal_that_never_answers() {
        let (terminal, typed) = Terminal::open();
        terminal.sends(b"\x1b[A");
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
