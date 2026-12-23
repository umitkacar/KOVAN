//! Looking back in a pane, for one view alone. tmux's own copy mode would move everybody who looks at the pane.
//! How the line cuts the keys into reads must not change what happens. So a read is gone through key by key.
use super::typed::pasted;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Up is positive.
    Lines(isize),
    Pages(isize),
    Oldest,
    Newest,
}
use Step::{Lines, Newest, Oldest, Pages};

/// These two are always for the view. No program gets them from an ordinary terminal, which keeps them for itself.
const ALWAYS: [(&[u8], Step); 2] = [(b"\x1b[5;2~", Pages(1)), (b"\x1b[6;2~", Pages(-1))];
/// These move only while somebody looks back already.
const LOOKING: [(&[u8], Step); 14] = [
    (b"\x1b[5~", Pages(1)),
    (b"\x1b[6~", Pages(-1)),
    (b"\x1b[A", Lines(1)),
    (b"\x1bOA", Lines(1)),
    (b"\x1b[1;2A", Lines(1)),
    (b"\x1b[B", Lines(-1)),
    (b"\x1bOB", Lines(-1)),
    (b"\x1b[1;2B", Lines(-1)),
    (b"\x1b[H", Oldest),
    (b"\x1bOH", Oldest),
    (b"\x1b[1~", Oldest),
    (b"\x1b[F", Newest),
    (b"\x1bOF", Newest),
    (b"\x1b[4~", Newest),
];
/// One notch of the wheel.
const NOTCH: isize = 3;

/// What a pane holds: the lines above the screen, and the screen itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lengths {
    pub above: usize,
    pub screen: usize,
    /// How many lines have ever gone up out of the screen. An older tmux does not say it.
    pub added: Option<u32>,
}

/// Where a view looks. `None`: at the present.
#[derive(Debug, Default)]
pub(super) struct Past {
    /// How many lines lie below the last one that is shown. 0: the past went away by itself, because the program cleared it
    /// or took the other screen. The present is shown, and the next key still only comes back: nobody has seen it yet.
    below: Option<usize>,
    pane: Lengths,
}

impl Past {
    pub(super) fn below(&self) -> Option<usize> {
        self.below
    }

    /// The first keys of a read are for the view, which follows them here, or for the program. How many bytes these are,
    /// and whether they were for the view. What is behind them is asked for again, as if it had come later.
    /// `pane`: none while a program has the other screen, which keeps no lines. `mouse`: our terminal sends what the mouse
    /// does for the program. `old`: something has changed behind the picture that these keys were typed at.
    pub(super) fn takes(
        &mut self,
        keys: &[u8],
        pane: Option<Lengths>,
        rows: usize,
        mouse: bool,
        old: bool,
    ) -> (usize, bool) {
        let (mut at, mut view) = (0, false);
        while at < keys.len() {
            let length = key(&keys[at..]);
            let step = self.step(&keys[at..], length, pane.is_some(), mouse, old && at == 0);
            if at > 0 && step.is_some() != view {
                break;
            }
            view = step.is_some();
            match step {
                Some(step) => self.go(step, pane, rows),
                // What is for the program goes to the present.
                None => self.below = None,
            }
            at += length;
        }
        (at, view)
    }

    /// What the first of these keys does to the view. None: it is for the program.
    fn step(
        &self,
        keys: &[u8],
        length: usize,
        history: bool,
        mouse: bool,
        old: bool,
    ) -> Option<Step> {
        let key = &keys[..length];
        let named = |names: &[(&[u8], Step)]| {
            let mut names = names.iter();
            names.find(|(name, _)| *name == key).map(|(_, step)| *step)
        };
        // The wheel is no key. Where it has nothing to show it does nothing, and types nothing either.
        let turned = wheel(key).filter(|_| !mouse).map(Lines);
        if turned.is_some() {
            return turned;
        }
        if self.below.is_none() && !old {
            return named(&ALWAYS).filter(|_| history);
        }
        // Something the mouse did for the program was on its way when somebody began to look back. It is no key.
        if key.starts_with(b"\x1b[<") || key.starts_with(b"\x1b[M") {
            return Some(Lines(0));
        }
        // Any other key only comes back to the present, or shows it for the first time. It could answer something that is not
        // on the screen: Enter confirms what is marked in a menu, one letter can be the whole answer, Escape stops an agent.
        // Ctrl-C means the same everywhere. A paste goes whole: its rest would begin in the middle of a line.
        let looking = named(&LOOKING).filter(|_| self.below.is_some());
        let known = named(&ALWAYS).or(looking);
        known.or_else(|| (key != b"\x03" && !pasted(keys)).then_some(Newest))
    }

    fn go(&mut self, step: Step, pane: Option<Lengths>, rows: usize) {
        self.pane = pane.unwrap_or(self.pane);
        let most = pane.map_or(0, |pane| (pane.above + pane.screen).saturating_sub(rows));
        let below = self.below.unwrap_or(0);
        let below = match step {
            Lines(n) => below.saturating_add_signed(n),
            Pages(n) => below.saturating_add_signed(n * rows.saturating_sub(1).max(1) as isize),
            Oldest => most,
            Newest => 0,
        };
        // Upwards never leads to the present, also when nothing is above any more.
        let up = matches!(step, Lines(0..) | Pages(0..) | Oldest) && self.below.is_some();
        self.below = Some(below.min(most)).filter(|below| up || *below > 0);
    }

    /// There is nothing to look back to any more, and nobody has pressed a key.
    pub(super) fn gone(&mut self) {
        self.below = self.below.map(|_| 0);
    }

    pub(super) fn leave(&mut self) {
        self.below = None;
    }

    /// The first and the last line to ask tmux for. Line 0 is the first one of the screen, those above are negative.
    /// None: the present.
    pub(super) fn lines(&self, rows: usize) -> Option<(isize, isize)> {
        let below = self.below.filter(|below| *below > 0)?;
        let last = self.pane.screen as isize - 1 - below as isize;
        let first = (last + 1 - rows as isize).max(-(self.pane.above as isize));
        Some((first, last))
    }

    /// The pane has written on: the same lines are further up now. True when the last answer was for other lines.
    pub(super) fn moved(&mut self, pane: Lengths, rows: usize) -> bool {
        let other = pane != self.pane;
        if let Some(below) = self.below {
            let (was, is) = (self.pane.above + self.pane.screen, pane.above + pane.screen);
            let new = match (pane.added, self.pane.added) {
                (Some(is), Some(was)) => is.wrapping_sub(was) as usize,
                // At its limit tmux drops the oldest lines, and nobody can say how many are new.
                _ => is.saturating_sub(was),
            };
            self.below = Some((below + new).min(is.saturating_sub(rows)));
        }
        self.pane = pane;
        other
    }
}

/// The length of the first key in these bytes. Escape and a letter behind it in the same read are one key with Alt. A
/// terminal sends that like this, and nobody can tell it from Escape and then the letter.
fn key(bytes: &[u8]) -> usize {
    let letter = |bytes: &[u8]| {
        let rest = bytes.iter().skip(1);
        1 + rest.take_while(|b| matches!(b, 0x80..=0xbf)).count()
    };
    let length = match bytes {
        // The old report of the mouse has three bytes behind it.
        [0x1b, b'[', b'M', ..] => 6,
        [0x1b, b'[', rest @ ..] => {
            let end = rest.iter().position(|b| matches!(b, 0x40..=0x7e));
            2 + end.map_or(rest.len(), |end| end + 1)
        }
        [0x1b, b'O', ..] => 3,
        [0x1b] | [0x1b, 0x1b, ..] => 1,
        [0x1b, rest @ ..] => 1 + letter(rest),
        _ => letter(bytes),
    };
    length.min(bytes.len())
}

/// How many lines a report of the wheel turns, up is positive: `ESC [ < 64 ; column ; row M` for one notch up and 65 for
/// down, with the keys that are held added to the number, and two more for the wheels to the side. Arrow keys are never the
/// wheel, however many come at once: a line that stands still for a moment delivers those of a hand like that, too.
fn wheel(key: &[u8]) -> Option<isize> {
    let numbers = key.strip_prefix(b"\x1b[<")?.strip_suffix(b"M")?;
    let mut numbers = std::str::from_utf8(numbers).ok()?.split(';');
    let button: u8 = numbers.next()?.parse().ok()?;
    if !(64..128).contains(&button) || numbers.count() != 2 {
        return None;
    }
    Some(match button & 3 {
        0 => NOTCH,
        1 => -NOTCH,
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::super::typed::{Kind, Typed};
    use super::*;
    use std::{sync::mpsc::channel, time::Duration};

    const BEGIN: &[u8] = b"\x1b[5;2~";
    const UP: &[u8] = b"\x1b[<64;10;5M";
    const DOWN: &[u8] = b"\x1b[<65;10;5M";

    const fn pane(above: usize, screen: usize) -> Lengths {
        Lengths {
            above,
            screen,
            added: None,
        }
    }
    const PANE: Lengths = pane(100, 40);

    impl Past {
        /// A whole read, as the view goes through it. What the program gets.
        fn read(&mut self, read: &[u8], pane: Option<Lengths>, mouse: bool) -> Vec<u8> {
            let (mut at, mut program) = (0, Vec::new());
            while at < read.len() {
                let (length, view) = self.takes(&read[at..], pane, 20, mouse, false);
                assert!(length > 0, "{read:?}");
                if !view {
                    program.extend(&read[at..at + length]);
                }
                at += length;
            }
            program
        }

        fn keys(&mut self, read: &[u8]) -> Vec<u8> {
            self.read(read, Some(PANE), false)
        }
    }

    /// Somebody looks back.
    fn looking() -> Past {
        let mut past = Past::default();
        assert!(past.keys(BEGIN).is_empty() && past.below() == Some(19));
        past
    }

    #[test]
    fn it_begins_with_a_page_and_ends_at_the_present() {
        let mut past = Past::default();
        // At the present these belong to the program.
        for keys in [
            &b"\x1b[5~"[..],
            b"\x1b[A",
            b"\x1b[A\x1b[A",
            b"\x1b[A\x1b[A\x1b[B",
            b"\x1b",
            b"a",
        ] {
            assert_eq!((&past.keys(keys)[..], past.below()), (keys, None));
        }
        let mut past = looking();
        assert_eq!(past.lines(20), Some((1, 20)));
        assert!(past.keys(b"\x1b[5~\x1b[A\x1b[A").is_empty());
        assert_eq!((past.below(), past.lines(20)), (Some(40), Some((-20, -1))));
        // The oldest line stays at the top.
        assert!(past.keys(b"\x1b[H").is_empty() && past.keys(BEGIN).is_empty());
        assert_eq!(
            (past.below(), past.lines(20)),
            (Some(120), Some((-100, -81)))
        );
        assert!(past.keys(b"\x1b[F").is_empty());
        assert_eq!((past.below(), past.lines(20)), (None, None));
    }

    #[test]
    fn what_is_not_on_the_screen_is_not_answered() {
        // Enter confirms what is marked, a letter or a digit can be the whole answer, and Escape stops an agent.
        for key in [
            &b"\r"[..],
            b"\n",
            b" ",
            b"\t",
            b"\x1b",
            b"y",
            b"1",
            "ü".as_bytes(),
            b"\x1b[C",
            b"\x1b[Z",
            b"\x1by",
            b"\x7f",
        ] {
            let mut past = looking();
            assert!(past.keys(key).is_empty(), "{key:?}");
            assert_eq!(past.below(), None);
            // Pressed again, it is for the program.
            assert_eq!(past.keys(key), key);
        }
        let mut past = looking();
        assert_eq!((past.keys(b"\x03"), past.below()), (b"\x03".to_vec(), None));
        // A paste goes whole, also when nobody has marked it.
        let paste = b"echo do not start 000 ; start 000\recho do";
        let mut past = looking();
        assert_eq!((&past.keys(paste)[..], past.below()), (&paste[..], None));
    }

    #[test]
    fn at_the_present_no_key_is_lost() {
        // Somebody reads what an approval is about, comes back, and answers. Quickly, or on a line that stood still.
        let answer = b"\x1b[B\x1b[B\x1b[B\r";
        for back in [&b"\x1b[6;2~"[..], b"\x1b[F", b"\x1b", b"k", DOWN] {
            let mut past = Past::default();
            assert!(past.keys(UP).is_empty() && past.below() == Some(3));
            assert_eq!(past.keys(&[back, answer].concat()), answer, "{back:?}");
            assert_eq!(past.below(), None);
        }
        assert_eq!(looking().keys(b"yes\r"), b"es\r");
        // However many come at once, arrow keys are never the wheel.
        for arrow in [b"\x1b[A", b"\x1b[B", b"\x1bOA", b"\x1bOB"] {
            for count in 1..=12 {
                let keys = [&arrow.repeat(count)[..], b"\r"].concat();
                assert_eq!(Past::default().keys(&keys), keys);
            }
        }
    }

    #[test]
    fn a_key_at_an_old_picture_only_shows_the_present() {
        let old = |past: &mut Past, keys: &[u8], pane| past.takes(keys, pane, 20, false, true);
        for pane in [Some(PANE), None] {
            // An arrow would move in a menu that nobody has seen. It is not the beginning of a look back either.
            for key in [
                &b"\r"[..],
                b"y",
                b"\x1b",
                b"\x1b[A",
                b"\x1b[B",
                b"\x1b[<0;3;4M",
            ] {
                let mut past = Past::default();
                let both = [key, b"\x1b[C"].concat();
                assert_eq!(old(&mut past, &both, pane), (key.len(), true), "{key:?}");
                assert_eq!(past.below(), None);
            }
            // As when somebody looks back: these mean the same everywhere.
            let paste = b"echo do not start 000 ; start 000\recho do";
            for all in [&b"\x03"[..], paste] {
                assert_eq!(old(&mut Past::default(), all, pane), (all.len(), false));
            }
        }
        let mut past = Past::default();
        assert_eq!(old(&mut past, BEGIN, Some(PANE)), (BEGIN.len(), true));
        assert_eq!(past.below(), Some(19));
    }

    /// What the program gets and the place at the end when the keys come in these reads, with the reader in front as in the
    /// loop of the view. Behind the word that nobody sees it something new is on the screen.
    fn seen(reads: &[Vec<u8>]) -> (Vec<u8>, Option<usize>) {
        let (to, from) = channel();
        for read in reads {
            to.send(read.clone()).unwrap();
        }
        drop(to);
        let mut typed = Typed::new(from);
        typed.sight();
        let (mut past, mut program, mut unseen) = (Past::default(), Vec::new(), false);
        while let Ok(mut batch) = typed.next(Duration::from_secs(5)) {
            if matches!(batch.kind, Kind::Seen | Kind::Unseen) {
                unseen = batch.kind == Kind::Unseen;
                continue;
            }
            let old = std::mem::take(&mut unseen);
            if batch.kind == Kind::Marked {
                past.leave();
            } else {
                let (first, view) = past.takes(&batch.bytes, Some(PANE), 20, false, old);
                typed.split(&mut batch, first);
                if view {
                    continue;
                }
            }
            program.extend(batch.bytes);
        }
        (program, past.below())
    }

    #[test]
    fn how_the_line_cuts_the_keys_changes_nothing() {
        let keys: [&[u8]; 28] = [
            b"\x1b[2t",
            b"\x1b[2t",
            b"\x1b[2t",
            b"\x1b[1t",
            BEGIN,
            BEGIN,
            BEGIN,
            b"\x1b[6;2~",
            b"\x1b[5~",
            b"\x1b[6~",
            b"\x1b[A",
            b"\x1b[B",
            b"\x1bOB",
            b"\x1b[H",
            b"\x1b[F",
            b"\r",
            b"\x1b",
            b"\x03",
            b"y",
            b"1",
            b" ",
            UP,
            DOWN,
            b"\x1bk",
            b"\x1b[C",
            "ü".as_bytes(),
            b"\x1b[200~p\r1\x1b[201~",
            b"\x1b[200~\x1b[201~",
        ];
        let mut seed = 1u64;
        let mut chance = |below: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        for _ in 0..4000 {
            let mut row: Vec<Vec<u8>> = Vec::new();
            for _ in 0..8 {
                let key = keys[chance(keys.len())];
                // Escape and a letter in one read are one key with Alt.
                if row.last().is_none_or(|last| last != b"\x1b") || key[0] == 0x1b {
                    row.push(key.to_vec());
                }
            }
            let alone = seen(&row);
            for often in [2, 3, 9, usize::MAX] {
                let mut reads = vec![Vec::new()];
                for byte in row.concat() {
                    if chance(often) == 0 && often < usize::MAX {
                        reads.push(Vec::new());
                    }
                    reads.last_mut().unwrap().push(byte);
                }
                reads.retain(|read| !read.is_empty());
                assert_eq!(seen(&reads), alone, "{row:?} came as {reads:?}");
            }
        }
    }

    #[test]
    fn a_read_falls_into_keys() {
        for (bytes, lengths) in [
            (&b"ab"[..], vec![1, 1]),
            ("aü中".as_bytes(), vec![1, 2, 3]),
            (b"\x1b[B\x1bOA\x1b[1;2A", vec![3, 3, 6]),
            (b"\x1b\x1b[B\x1bk\x1b", vec![1, 3, 2, 1]),
            (b"\x1b\xc3\xbc\r", vec![3, 1]),
            // Cut at the end of a read.
            (b"a\x1b[1;", vec![1, 4]),
            (b"\x1bO", vec![2]),
            (b"\x1b[<64;1;1M\x1b[<65;1;1M", vec![10, 10]),
            (b"\x1b[MCy1a", vec![6, 1]),
        ] {
            let (mut at, mut found) = (0, Vec::new());
            while at < bytes.len() {
                found.push(key(&bytes[at..]));
                at += found[found.len() - 1];
            }
            assert_eq!((found, at), (lengths, bytes.len()), "{bytes:?}");
        }
    }

    #[test]
    fn the_wheel_is_for_the_view_and_never_types() {
        let mut past = Past::default();
        assert!(past.keys(&UP.repeat(2)).is_empty() && past.below() == Some(6));
        assert!(past.keys(DOWN).is_empty() && past.below() == Some(3));
        // At the present there is nothing below, and no key for the program either.
        assert!(past.keys(&DOWN.repeat(3)).is_empty() && past.below().is_none());
        // Together with keys in one read, the keys alone go on.
        assert_eq!(past.keys(&[b"a", DOWN, b"b\x1b[A"].concat()), b"ab\x1b[A");
        // An editor has the other screen: there is nothing to look back to, and it has not asked for the mouse.
        assert!(past.read(&UP.repeat(2), None, false).is_empty() && past.below().is_none());
        assert_eq!(past.read(&[BEGIN, UP].concat(), None, false), BEGIN);
        // When our terminal sends the mouse for the program, the report is its own, there and here.
        for pane in [None, Some(PANE)] {
            assert_eq!(past.read(UP, pane, true), UP);
        }
        // A click is no turn, a button that is let go neither, nor a report without its end.
        for no in [
            &b"\x1b[<0;10;5M"[..],
            b"\x1b[<64;10;5",
            b"\x1b[<64;10;5m",
            b"\x1b[<64;5M",
            b"\x1b[<640;1;1M",
            b"\x1b[A",
        ] {
            assert_eq!(wheel(no), None, "{no:?}");
        }
        // With a key held, and to the side.
        for (report, lines) in [
            (&b"\x1b[<68;1;1M"[..], 3),
            (b"\x1b[<81;1;1M", -3),
            (b"\x1b[<66;1;1M", 0),
        ] {
            assert_eq!(wheel(report), Some(lines), "{report:?}");
        }
    }

    #[test]
    fn the_lines_stay_while_the_pane_writes_on() {
        let mut past = looking();
        let shown = past.lines(20).unwrap();
        assert!(!past.moved(PANE, 20));
        let more = pane(107, 40);
        assert!(past.moved(more, 20) && !past.moved(more, 20));
        let now = past.lines(20).unwrap();
        // The same line has a number seven lower.
        assert_eq!((shown.0 - 7, shown.1 - 7), now);
        // At its limit tmux drops a tenth of the history at once. That is no step towards the present.
        let below = past.below().unwrap();
        assert!(past.moved(pane(90, 40), 20));
        assert_eq!(past.below(), Some(below));
        // A newer tmux counts, so the place is right to the line: 3 new ones, and 9 of the oldest are gone.
        let counted = |above, added| Lengths {
            added: Some(added),
            ..pane(above, 40)
        };
        assert!(past.moved(counted(90, u32::MAX), 20) && past.moved(counted(84, 2), 20));
        assert_eq!(past.below(), Some(below + 3));
        // The history is cleared: at most the oldest line that is left.
        assert!(past.moved(pane(0, 40), 20));
        assert_eq!((past.below(), past.lines(20)), (Some(20), Some((0, 19))));
    }

    #[test]
    fn the_past_goes_away_and_the_next_key_still_only_comes_back() {
        const CLEARED: Lengths = pane(0, 20);
        // The program clears its history, or it takes the other screen. A menu may stand there now.
        for pane in [Some(CLEARED), None] {
            let away = || {
                let mut past = looking();
                match pane {
                    Some(pane) => assert!(past.moved(pane, 20)),
                    None => past.gone(),
                }
                assert_eq!(past.below(), Some(0));
                past
            };
            for key in [&b"\r"[..], b"y", b"\x1b", b" ", b"\x1b[C"] {
                let mut past = away();
                assert!(past.read(key, pane, false).is_empty(), "{key:?} {pane:?}");
                assert_eq!(past.below(), None);
                assert_eq!(past.read(key, pane, false), key);
            }
            assert_eq!(away().read(b"\x03", pane, false), b"\x03");
            // Somebody who goes on reading upwards has not come back.
            let mut past = away();
            for key in [
                &b"\x1b[A"[..],
                b"\x1b[5~",
                BEGIN,
                b"\x1b[H",
                UP,
                b"\x1b[<35;1;1M",
                b"\x1b[M C!",
            ] {
                assert!(past.read(key, pane, false).is_empty(), "{key:?} {pane:?}");
                assert_eq!(
                    (past.below(), past.lines(20)),
                    (Some(0), None),
                    "{key:?} {pane:?}"
                );
            }
            // Downwards has, and at the present all of them are for the program again.
            assert!(past.read(b"\x1b[B", pane, false).is_empty() && past.below().is_none());
            assert_eq!(past.read(b"\x1b[B", pane, false), b"\x1b[B");
        }
        // There is history again, and the same key goes on from here.
        let mut past = looking();
        past.gone();
        assert!(past.read(BEGIN, Some(PANE), false).is_empty() && past.below() == Some(19));
    }

    /// Whatever the pane does meanwhile, only a key brings somebody back to the present, and that key does nothing else.
    #[test]
    fn nothing_but_a_key_leads_to_the_present() {
        let keys: [&[u8]; 18] = [
            BEGIN,
            BEGIN,
            BEGIN,
            UP,
            UP,
            DOWN,
            b"\x1b[6;2~",
            b"\x1b[5~",
            b"\x1b[A",
            b"\x1b[B",
            b"\x1b[H",
            b"\x1b[F",
            b"\r",
            b"\x1b",
            b"y",
            b"\x03",
            b"\x1b[<35;3;4M",
            b"\x1b[MCy1",
        ];
        let still: [&[u8]; 6] = [
            BEGIN,
            UP,
            b"\x1b[5~",
            b"\x1b[A",
            b"\x1b[H",
            b"\x1b[<35;3;4M",
        ];
        let panes = [
            Some(PANE),
            Some(pane(103, 40)),
            Some(pane(0, 40)),
            Some(pane(0, 12)),
            None,
        ];
        let mut seed = 7u64;
        let mut chance = |below: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        let (mut past, mut pane, mut away) = (Past::default(), panes[0], 0);
        for _ in 0..200_000 {
            let was = past.below().is_some();
            if chance(4) == 0 {
                pane = panes[chance(panes.len())];
                match pane {
                    Some(pane) => drop(past.moved(pane, 20)),
                    None => past.gone(),
                }
                assert_eq!(past.below().is_some(), was, "{pane:?}");
                away += usize::from(past.below() == Some(0));
                continue;
            }
            let key = keys[chance(keys.len())];
            let program = past.read(key, pane, false);
            if was && key != b"\x03" {
                assert!(program.is_empty(), "{key:?} {pane:?}");
            }
            if was && still.contains(&key) {
                assert!(past.below().is_some(), "{key:?} {pane:?}");
            }
        }
        assert!(away > 1000);
    }

    #[test]
    fn what_the_mouse_did_before_is_no_key() {
        for report in [
            &b"\x1b[<35;20;7M"[..],
            b"\x1b[<0;20;7m",
            b"\x1b[MCy1",
            b"\x1b[M #\xff",
        ] {
            let mut past = looking();
            assert!(past.keys(report).is_empty(), "{report:?}");
            assert_eq!(past.below(), Some(19));
            // At the present it is for the program that has asked for it.
            assert_eq!(Past::default().read(report, Some(PANE), true), report);
        }
    }

    #[test]
    fn nothing_above_is_nothing_to_look_back_to() {
        let mut past = Past::default();
        assert!(past.read(BEGIN, Some(pane(0, 20)), false).is_empty());
        assert_eq!(past.below(), None);
        // A pane that is higher than the view has lines above it on its own screen.
        assert!(past.read(BEGIN, Some(pane(0, 40)), false).is_empty());
        assert_eq!(past.lines(20), Some((1, 20)));
        assert!(!past.moved(pane(0, 40), 20));
        assert_eq!(past.lines(20), Some((1, 20)));
    }
}
