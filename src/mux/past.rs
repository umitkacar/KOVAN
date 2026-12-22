//! Looking back in a pane, for one view alone. tmux's own copy mode would move everybody who looks at the pane.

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
    /// How many lines lie below the last one that is shown.
    below: Option<usize>,
    pane: Lengths,
}

impl Past {
    pub(super) fn below(&self) -> Option<usize> {
        self.below
    }

    /// Whether these keys were meant for the view. `wheel`: the program has not asked for the mouse.
    pub(super) fn takes(&mut self, keys: &[u8], pane: Lengths, rows: usize, wheel: bool) -> bool {
        let looking = self.below.is_some();
        // The wheel is no key. Where it has nothing to show it does nothing, and types nothing either.
        let steps = match turned(keys, wheel || looking) {
            Some(lines) => vec![Lines(lines)],
            None => match steps(keys, looking) {
                Some(steps) => steps,
                // Escape alone goes back to the present. Sent on, it would stop an agent in its work.
                None => return self.below.take().is_some() && keys == b"\x1b",
            },
        };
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

/// How many lines the wheel was turned, up is positive, when nothing else is in this read.
fn turned(keys: &[u8], mouse: bool) -> Option<isize> {
    // On the other screen, which this view uses, a terminal makes arrow keys of the wheel, three or more in one read. No
    // hand types that.
    let arrow = keys.get(..3)?;
    let up = match arrow {
        b"\x1b[A" | b"\x1bOA" => 1,
        b"\x1b[B" | b"\x1bOB" => -1,
        _ => return reported(keys).filter(|_| mouse),
    };
    let count = keys.len() / 3;
    (count > 2 && keys.chunks(3).all(|key| key == arrow)).then_some(up * count as isize)
}

/// The same from reports of the mouse in their new form: `ESC [ < 64 ; column ; row M`, and 65 for down.
fn reported(keys: &[u8]) -> Option<isize> {
    let mut lines = 0;
    let mut rest = keys;
    while !rest.is_empty() {
        let (notch, place) = match rest {
            [0x1b, b'[', b'<', b'6', b'4', b';', place @ ..] => (NOTCH, place),
            [0x1b, b'[', b'<', b'6', b'5', b';', place @ ..] => (-NOTCH, place),
            _ => return None,
        };
        let end = place
            .iter()
            .position(|b| !(b.is_ascii_digit() || *b == b';'))?;
        if place[end] != b'M' {
            return None;
        }
        lines += notch;
        rest = &place[end + 1..];
    }
    Some(lines)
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
            assert!(!past.takes(keys, PANE, 20, true), "{keys:?}");
            assert_eq!(past.below(), None);
        }
        assert!(past.takes(b"\x1b[5;2~", PANE, 20, true));
        assert_eq!((past.below(), past.lines(20)), (Some(19), Some((1, 20))));
        assert!(past.takes(b"\x1b[5~\x1b[A\x1b[A", PANE, 20, true));
        assert_eq!((past.below(), past.lines(20)), (Some(40), Some((-20, -1))));
        // The oldest line stays at the top.
        assert!(past.takes(b"\x1b[H", PANE, 20, true) && past.takes(b"\x1b[5;2~", PANE, 20, true));
        assert_eq!(
            (past.below(), past.lines(20)),
            (Some(120), Some((-100, -81)))
        );
        assert!(past.takes(b"\x1b[F", PANE, 20, true));
        assert_eq!((past.below(), past.lines(20)), (None, None));
    }

    #[test]
    fn a_key_goes_back_to_the_present_and_only_escape_stays_here() {
        for (keys, stays) in [
            (&b"a"[..], false),
            (b"\r", false),
            (b"\x1b[C", false),
            (b"\x1bb", false),
            (b"\x1b", true),
        ] {
            let mut past = Past::default();
            assert!(past.takes(b"\x1b[5;2~", PANE, 20, true));
            assert_eq!(past.takes(keys, PANE, 20, true), stays, "{keys:?}");
            assert_eq!(past.below(), None);
        }
    }

    #[test]
    fn the_wheel_is_for_the_view_and_never_types() {
        let mut past = Past::default();
        // The program has asked for the mouse: the report is its own.
        assert!(!past.takes(b"\x1b[<64;10;5M", PANE, 20, false));
        assert!(past.takes(b"\x1b[<64;10;5M\x1b[<64;10;5M", PANE, 20, true));
        assert_eq!(past.below(), Some(6));
        // The same wheel as four arrow keys at once, up and down. GNOME Terminal does that.
        assert!(past.takes(&b"\x1b[A".repeat(4), PANE, 20, true));
        assert_eq!(past.below(), Some(10));
        assert!(past.takes(&b"\x1bOB".repeat(8), PANE, 20, true));
        assert_eq!(past.below(), Some(2));
        // At the present there is nothing below, and no key for the program either.
        for down in [
            &b"\x1b[<65;10;5M"[..],
            b"\x1b[B\x1b[B\x1b[B",
            b"\x1b[<65;9;9M",
        ] {
            assert!(past.takes(down, PANE, 20, true));
            assert_eq!(past.below(), None);
        }
        // A click is no turn, and a report without its end neither.
        assert_eq!(turned(b"\x1b[<0;10;5M", true), None);
        assert_eq!(turned(b"\x1b[<64;10;5", true), None);
    }

    #[test]
    fn the_lines_stay_while_the_pane_writes_on() {
        let mut past = Past::default();
        assert!(past.takes(b"\x1b[5;2~", PANE, 20, true));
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
        assert!(past.takes(b"\x1b[5;2~", pane(0, 20), 20, true));
        assert_eq!(past.below(), None);
        // A pane that is higher than the view has lines above it on its own screen.
        assert!(past.takes(b"\x1b[5;2~", pane(0, 40), 20, true));
        assert_eq!(past.lines(20), Some((1, 20)));
        assert!(!past.moved(pane(0, 40), 20));
        assert_eq!(past.lines(20), Some((1, 20)));
    }
}
