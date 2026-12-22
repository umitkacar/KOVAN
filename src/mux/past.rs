//! Looking back in a pane, for one view alone. tmux's own copy mode would move everybody who looks at the pane.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Up is positive.
    Lines(isize),
    Pages(isize),
    Oldest,
    Newest,
}
use Step::{Lines, Newest, Oldest, Pages};

impl Step {
    /// Not away from the present.
    fn forward(&self) -> bool {
        matches!(self, Newest | Lines(..=0) | Pages(..=0))
    }
}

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
/// A key that is held to come back does not stop at the last line. So long it goes on belonging to the view.
const HELD: Duration = Duration::from_millis(300);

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
    /// How many lines lie below the last one that is shown.
    below: Option<usize>,
    pane: Lengths,
    /// The last step towards the present.
    forward: Option<Instant>,
}

impl Past {
    pub(super) fn below(&self) -> Option<usize> {
        self.below
    }

    /// Whether these keys were meant for the view. What is left in `keys` otherwise is for the program. `pane`: none while a
    /// program has the other screen, which keeps no lines. `mouse`: our terminal sends what the mouse does for the program.
    pub(super) fn takes(
        &mut self,
        keys: &mut Vec<u8>,
        pane: Option<Lengths>,
        rows: usize,
        mouse: bool,
    ) -> bool {
        // The wheel is no key. Where it has nothing to show it does nothing, and types nothing either.
        let turned = if mouse { None } else { wheel(keys) };
        let Some(pane) = pane else {
            return keys.is_empty();
        };
        let looking = self.below.is_some();
        let held = !looking && self.forward.is_some_and(|at| at.elapsed() < HELD);
        let steps = match turned {
            Some(lines) if keys.is_empty() => Some(vec![Lines(lines)]),
            _ => steps(keys, looking)
                .or_else(|| steps(keys, held).filter(|steps| steps.iter().all(Step::forward))),
        };
        let Some(steps) = steps else {
            // The present comes back first.
            return self.below.take().is_some() && !goes_on(keys);
        };
        if looking || held {
            self.forward = steps.iter().all(Step::forward).then(Instant::now);
        }
        self.pane = pane;
        let most = (pane.above + pane.screen).saturating_sub(rows);
        let mut below = self.below.unwrap_or(0);
        for step in steps {
            below = match step {
                Lines(n) => below.saturating_add_signed(n),
                Pages(n) => below.saturating_add_signed(n * rows.saturating_sub(1).max(1) as isize),
                Oldest => most,
                Newest => 0,
            }
            .min(most);
        }
        self.below = (below > 0).then_some(below);
        true
    }

    pub(super) fn leave(&mut self) {
        self.below = None;
    }

    /// The first and the last line to ask tmux for. Line 0 is the first one of the screen, those above are negative.
    pub(super) fn lines(&self, rows: usize) -> Option<(isize, isize)> {
        let last = self.pane.screen as isize - 1 - self.below? as isize;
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
            let below = (below + new).min(is.saturating_sub(rows));
            self.below = (below > 0).then_some(below);
        }
        self.pane = pane;
        other
    }
}

/// The steps in one read, when nothing else is in it.
fn steps(keys: &[u8], looking: bool) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        let mut known = ALWAYS.iter().chain(LOOKING.iter().filter(|_| looking));
        let (key, step) = known.find(|(key, _)| rest.starts_with(key))?;
        steps.push(*step);
        rest = &rest[key.len()..];
    }
    (!steps.is_empty()).then_some(steps)
}

/// Whether keys that end the look into the past are sent. Text and Ctrl-C mean the same wherever somebody looks. Enter, the
/// space bar, the arrows and Escape act on what is marked or runs at the present, and that is not on the screen.
fn goes_on(keys: &[u8]) -> bool {
    let text = |b: &u8| *b >= b' ' && *b != 0x7f;
    keys == b"\x03" || (keys.iter().all(text) && keys.iter().any(|b| *b != b' '))
}

/// Takes the reports of the wheel out of these keys and says how many lines they turn, up is positive. None: there was none.
/// Arrow keys are never the wheel, however many come at once: a line that stands still for a moment delivers those of a hand
/// like that, too.
fn wheel(keys: &mut Vec<u8>) -> Option<isize> {
    let mut lines = None;
    let mut at = 0;
    while at < keys.len() {
        if let Some((length, turned)) = report(&keys[at..]) {
            keys.drain(at..at + length);
            *lines.get_or_insert(0) += turned;
        } else {
            at += 1;
        }
    }
    lines
}

/// `ESC [ < 64 ; column ; row M` for one notch up and 65 for down, with the keys that are held added to the number, and two
/// more for the wheels to the side. The length of the report, and its lines.
fn report(bytes: &[u8]) -> Option<(usize, isize)> {
    let rest = bytes.strip_prefix(b"\x1b[<")?;
    let end = rest
        .iter()
        .position(|b| !(b.is_ascii_digit() || *b == b';'))?;
    let mut numbers = std::str::from_utf8(&rest[..end]).ok()?.split(';');
    let button: u8 = numbers.next()?.parse().ok()?;
    if rest[end] != b'M' || numbers.count() != 2 || !(64..128).contains(&button) {
        return None;
    }
    let lines = match button & 3 {
        0 => NOTCH,
        1 => -NOTCH,
        _ => 0,
    };
    Some((3 + end + 1, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn pane(above: usize, screen: usize) -> Lengths {
        Lengths {
            above,
            screen,
            added: None,
        }
    }
    const PANE: Lengths = pane(100, 40);

    impl Past {
        /// The same for keys that are not needed afterwards.
        fn takes_all(&mut self, keys: &[u8], pane: Lengths, rows: usize, mouse: bool) -> bool {
            self.takes(&mut keys.to_vec(), Some(pane), rows, mouse)
        }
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
            b"\x1b[5;2~a",
            b"\x1b[<64;1;1Ma",
        ] {
            assert!(!past.takes_all(keys, PANE, 20, false), "{keys:?}");
            assert_eq!(past.below(), None);
        }
        assert!(past.takes_all(b"\x1b[5;2~", PANE, 20, false));
        assert_eq!((past.below(), past.lines(20)), (Some(19), Some((1, 20))));
        assert!(past.takes_all(b"\x1b[5~\x1b[A\x1b[A", PANE, 20, false));
        assert_eq!((past.below(), past.lines(20)), (Some(40), Some((-20, -1))));
        // The oldest line stays at the top.
        assert!(past.takes_all(b"\x1b[H", PANE, 20, false));
        assert!(past.takes_all(b"\x1b[5;2~", PANE, 20, false));
        assert_eq!(
            (past.below(), past.lines(20)),
            (Some(120), Some((-100, -81)))
        );
        assert!(past.takes_all(b"\x1b[F", PANE, 20, false));
        assert_eq!((past.below(), past.lines(20)), (None, None));
    }

    #[test]
    fn what_acts_on_something_marked_only_goes_back() {
        for (keys, stays) in [
            (&b"a"[..], false),
            ("ü".as_bytes(), false),
            (b"fix it", false),
            (b"\x03", false),
            // A menu may have come up since. What is marked there would be confirmed or moved unseen.
            (b"\r", true),
            (b"\n", true),
            (b" ", true),
            (b"\t", true),
            (b"\x1b[C", true),
            (b"\x1b[Z", true),
            (b"\x1bb", true),
            (b"\x7f", true),
            (b"yes\r", true),
            // Sent on, it would stop an agent in its work.
            (b"\x1b", true),
        ] {
            let mut past = Past::default();
            assert!(past.takes_all(b"\x1b[5;2~", PANE, 20, false));
            assert_eq!(past.takes_all(keys, PANE, 20, false), stays, "{keys:?}");
            assert_eq!(past.below(), None);
            // The next one is for the program again.
            assert!(!past.takes_all(keys, PANE, 20, false), "{keys:?}");
        }
    }

    #[test]
    fn arrow_keys_are_never_the_wheel() {
        // A line that stood still delivers many at once, and Enter behind them. A menu has to see each of them.
        for arrow in [b"\x1b[A", b"\x1b[B", b"\x1bOA", b"\x1bOB"] {
            for count in 1..=12 {
                let mut past = Past::default();
                assert!(!past.takes_all(&arrow.repeat(count), PANE, 20, false));
                assert!(!past.takes_all(b"\r", PANE, 20, false) && past.below().is_none());
            }
        }
    }

    #[test]
    fn the_wheel_is_for_the_view_and_never_types() {
        let mut past = Past::default();
        // Our terminal sends the mouse for the program: the report is its own.
        assert!(!past.takes_all(b"\x1b[<64;10;5M", PANE, 20, true));
        assert!(past.takes_all(b"\x1b[<64;10;5M\x1b[<64;10;5M", PANE, 20, false));
        assert_eq!(past.below(), Some(6));
        assert!(past.takes_all(b"\x1b[<65;10;5M", PANE, 20, false));
        assert_eq!(past.below(), Some(3));
        // At the present there is nothing below, and no key for the program either.
        for _ in 0..3 {
            assert!(past.takes_all(b"\x1b[<65;10;5M", PANE, 20, false));
            assert_eq!(past.below(), None);
        }
        // A click is no turn, a button that is let go neither, nor a report without its end.
        for no in [
            &b"\x1b[<0;10;5M"[..],
            b"\x1b[<64;10;5",
            b"\x1b[<64;10;5m",
            b"\x1b[<64;5M",
            b"\x1b[<640;1;1M",
        ] {
            assert_eq!(wheel(&mut no.to_vec()), None, "{no:?}");
        }
        // With a key held, and to the side.
        for (keys, lines) in [
            (&b"\x1b[<68;1;1M"[..], 3),
            (b"\x1b[<81;1;1M", -3),
            (b"\x1b[<66;1;1M\x1b[<67;1;1M", 0),
        ] {
            assert_eq!(wheel(&mut keys.to_vec()), Some(lines), "{keys:?}");
        }
    }

    #[test]
    fn a_report_of_the_wheel_is_never_typed() {
        let mut past = Past::default();
        // Together with keys in one read, the keys alone go on.
        let mut keys = b"a\x1b[<64;1;1Mb\x1b[<65;1;1M\x1b[A".to_vec();
        assert!(!past.takes(&mut keys, Some(PANE), 20, false));
        assert_eq!((&keys[..], past.below()), (&b"ab\x1b[A"[..], None));
        // An editor has the other screen: there is nothing to look back to, and it has not asked for the mouse.
        let mut keys = b"\x1b[<64;1;1M\x1b[<64;1;1M".to_vec();
        assert!(past.takes(&mut keys, None, 20, false) && past.below().is_none());
        let mut keys = b"\x1b[5;2~\x1b[<64;1;1M".to_vec();
        assert!(!past.takes(&mut keys, None, 20, false));
        assert_eq!(keys, b"\x1b[5;2~");
        // When it has asked, the report is its own, there and here.
        for pane in [None, Some(PANE)] {
            let mut keys = b"\x1b[<64;1;1M".to_vec();
            assert!(!past.takes(&mut keys, pane, 20, true));
            assert_eq!(keys, b"\x1b[<64;1;1M");
        }
    }

    #[test]
    fn a_key_that_is_held_to_come_back_stops_at_the_present() {
        let mut past = Past::default();
        assert!(past.takes_all(b"\x1b[<64;1;1M", PANE, 20, false));
        for _ in 0..12 {
            assert!(past.takes_all(b"\x1b[B", PANE, 20, false));
        }
        assert_eq!(past.below(), None);
        // Another key is no held one, and after a rest it is a new one.
        assert!(
            !past.takes_all(b"\x1b[A", PANE, 20, false) && !past.takes_all(b"\r", PANE, 20, false)
        );
        std::thread::sleep(HELD);
        assert!(!past.takes_all(b"\x1b[B", PANE, 20, false));
        // At the present nobody comes back from anywhere.
        assert!(past.takes_all(b"\x1b[6;2~", PANE, 20, false));
        assert!(!past.takes_all(b"\x1b[B", PANE, 20, false));
    }

    #[test]
    fn the_lines_stay_while_the_pane_writes_on() {
        let mut past = Past::default();
        assert!(past.takes_all(b"\x1b[5;2~", PANE, 20, false));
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
        // The history is cleared: at most the oldest line that is left, and with nothing above it the present.
        assert!(past.moved(pane(0, 40), 20));
        assert_eq!((past.below(), past.lines(20)), (Some(20), Some((0, 19))));
        assert!(past.moved(pane(0, 20), 20));
        assert_eq!(past.below(), None);
    }

    #[test]
    fn nothing_above_is_nothing_to_look_back_to() {
        let mut past = Past::default();
        assert!(past.takes_all(b"\x1b[5;2~", pane(0, 20), 20, false));
        assert_eq!(past.below(), None);
        // A pane that is higher than the view has lines above it on its own screen.
        assert!(past.takes_all(b"\x1b[5;2~", pane(0, 40), 20, false));
        assert_eq!(past.lines(20), Some((1, 20)));
        assert!(!past.moved(pane(0, 40), 20));
        assert_eq!(past.lines(20), Some((1, 20)));
    }
}
