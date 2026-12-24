//! The two switches as a screen. It asks and changes by the same two functions as the command, and decides nothing.
//! To forbid takes one key. To allow takes a yes as well, and that is a letter: a held Enter repeats itself. The question
//! stands only when the terminal is quiet, so nothing that was typed or pasted before it is an answer.
use super::{agent_above, change, read, Holder, Settings, Switch};
use crate::i18n::{fill, Lang, Msg};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, Stylize},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{self, Write},
    time::Duration,
};
use unicode_width::UnicodeWidthChar;

const NIGHT: u8 = 234;
const HOT: u8 = 237;
const TEXT: u8 = 253;
const DIM: u8 = 246;
const HONEY: u8 = 222;

/// Another terminal, or the owner of the computer, may change a file at any time.
const AGAIN: Duration = Duration::from_secs(2);

enum Deed {
    Stay,
    Back,
    Set(Switch, bool),
}

struct Row {
    text: String,
    color: u8,
    /// The switch that this row belongs to.
    switch: Option<usize>,
}

struct View {
    now: Settings,
    selected: usize,
    /// The switch that waits for a yes.
    asked: Option<Switch>,
    /// Why the last key has changed nothing.
    said: String,
    /// An agent has started this KOVAN, so nothing is changed from here.
    fenced: bool,
    lang: Lang,
    /// The switch behind each line of the last picture.
    lines: Vec<Option<usize>>,
    /// The last picture had no room for everything.
    short: bool,
    /// The last picture had no room for the whole question. Nobody says yes to a part of it.
    cut: bool,
}

fn cells(text: &str) -> usize {
    text.chars().filter_map(|c| c.width()).sum()
}

/// The text in lines of at most `width` cells. A path is one long word and is cut where the line ends.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line");
        let used = cells(line);
        if used > 0 && used + 1 + cells(word) <= width {
            line.push(' ');
        } else if used > 0 {
            lines.push(String::new());
        }
        for c in word.chars() {
            let line = lines.last_mut().expect("one line");
            if cells(line) + c.width().unwrap_or(0) > width {
                lines.push(String::new());
            }
            lines.last_mut().expect("one line").push(c);
        }
    }
    lines
}

impl View {
    fn new(now: Settings, lang: Lang, fenced: bool) -> Self {
        Self {
            now,
            selected: 0,
            asked: None,
            said: String::new(),
            fenced,
            lang,
            lines: Vec::new(),
            short: false,
            cut: false,
        }
    }

    fn name(&self, switch: Switch) -> &'static str {
        match switch {
            Switch::Worktrees => Msg::SettingsWorktrees,
            Switch::Links => Msg::SettingsLinks,
        }
        .text(self.lang)
    }

    /// What counts now. A question about something that has changed meanwhile falls.
    fn fresh(&mut self, now: Settings) {
        if self.asked.is_some() && (now.seen != self.now.seen || now.states != self.now.states) {
            self.asked = None;
            self.said = Msg::SettingsChangedMeanwhile.text(self.lang).into();
        }
        self.now = now;
    }

    fn done(&mut self, result: io::Result<Settings>) {
        match result {
            Ok(now) => {
                self.now = now;
                if self.short && self.now.states[self.selected].allowed {
                    self.said = Msg::SettingsNotYet.text(self.lang).into();
                }
            }
            Err(e) => self.said = e.to_string(),
        }
    }

    /// Enter on the selected switch.
    fn turn(&mut self) -> Deed {
        let state = &self.now.states[self.selected];
        let switch = state.switch;
        if !matches!(state.holder, Holder::Nobody | Holder::Person) {
            self.said = self.now.held(switch, self.lang);
        } else if self.fenced {
            self.said = Msg::SettingsAgentAbove.text(self.lang).into();
        } else if state.allowed {
            return Deed::Set(switch, false);
        } else {
            self.asked = Some(switch);
        }
        Deed::Stay
    }

    fn key(&mut self, key: KeyEvent) -> Deed {
        use KeyCode::*;
        if key.kind == KeyEventKind::Release {
            return Deed::Stay;
        }
        let asked = self.asked.take();
        self.said.clear();
        let other = KeyModifiers::CONTROL | KeyModifiers::ALT;
        if key.modifiers.intersects(other) {
            let leave = key.code == Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
            return if leave { Deed::Back } else { Deed::Stay };
        }
        if let Some(switch) = asked {
            let yes = match self.lang {
                Lang::En => matches!(key.code, Char('y' | 'Y')),
                Lang::Tr => matches!(key.code, Char('e' | 'E' | 'y' | 'Y')),
            };
            // Every other key only takes the question away.
            return if yes && !self.cut {
                Deed::Set(switch, true)
            } else {
                Deed::Stay
            };
        }
        match key.code {
            Esc | Char('q') => return Deed::Back,
            Up | Char('k') => self.selected = self.selected.saturating_sub(1),
            Down | Char('j') => self.selected = (self.selected + 1).min(Switch::ALL.len() - 1),
            // A space is in every sentence, so it does nothing here.
            Enter => return self.turn(),
            _ => {}
        }
        Deed::Stay
    }

    /// A click selects a switch, and on the selected one it does what Enter does. It never answers a question.
    fn click(&mut self, line: usize) -> Deed {
        self.said.clear();
        if self.asked.take().is_some() {
            return Deed::Stay;
        }
        match self.lines.get(line).copied().flatten() {
            Some(index) if index == self.selected => self.turn(),
            Some(index) => {
                self.selected = index;
                Deed::Stay
            }
            None => Deed::Stay,
        }
    }

    /// The list. `room` is given when the whole does not fit: then both switches stand there with what counts, and
    /// the selected one says as much more as there is room for.
    fn body(&self, width: usize, room: Option<usize>) -> Vec<Row> {
        let t = |msg: Msg| msg.text(self.lang);
        let part = |text: &str, indent: usize, color: u8, switch: Option<usize>| -> Vec<Row> {
            wrap(text, width.saturating_sub(indent))
                .into_iter()
                .map(|line| Row {
                    text: format!("{}{line}", " ".repeat(indent)),
                    color,
                    switch,
                })
                .collect()
        };
        let widest = Switch::ALL.map(|s| cells(self.name(s))).into_iter().max();
        let column = 2 + widest.unwrap_or(0) + 3;
        let mark = |on: bool| if on { "●" } else { "○" };
        let mut list: Vec<(Vec<Row>, Vec<Row>)> = Vec::new();
        for (index, state) in self.now.states.iter().enumerate() {
            let here = index == self.selected;
            let choice = format!(
                "{} {}   {} {}",
                mark(!state.allowed),
                t(Msg::SettingsForbidden),
                mark(state.allowed),
                t(Msg::SettingsUse)
            );
            let name = format!(
                "{}{}",
                if here { "▸ " } else { "  " },
                self.name(state.switch)
            );
            let row = |text| Row {
                text,
                color: if here { HONEY } else { TEXT },
                switch: Some(index),
            };
            let head = if column + cells(&choice) <= width {
                let gap = " ".repeat(column - cells(&name));
                vec![row(format!("{name}{gap}{choice}"))]
            } else {
                vec![row(name), row(format!("    {choice}"))]
            };
            let mut more = part(
                &self.now.held(state.switch, self.lang),
                4,
                TEXT,
                Some(index),
            );
            if state.switch == Switch::Links && state.allowed && !self.now.states[0].allowed {
                more.extend(part(t(Msg::SettingsNoEffect), 4, TEXT, Some(index)));
            }
            let what = match state.switch {
                Switch::Worktrees => Msg::SettingsWorktreesWhat,
                Switch::Links => Msg::SettingsLinksWhat,
            };
            more.extend(part(t(what), 4, DIM, Some(index)));
            list.push((head, more));
        }
        if let Some(room) = room {
            let heads: usize = list.iter().map(|(head, _)| head.len()).sum();
            for (index, (_, more)) in list.iter_mut().enumerate() {
                let left = if index == self.selected {
                    room.saturating_sub(heads)
                } else {
                    0
                };
                more.truncate(left);
            }
        }
        let mut rows: Vec<Row> = list
            .into_iter()
            .flat_map(|(head, more)| head.into_iter().chain(more))
            .collect();
        if room.is_none() {
            rows.extend(part("", 0, DIM, None));
            if !self.now.unknown.is_empty() {
                let keys = self.now.unknown.join(", ");
                let words = fill(t(Msg::SettingsNotKnown), &[&keys]);
                rows.extend(part(&words, 2, TEXT, None));
            }
            rows.extend(part(t(Msg::SettingsNotYet), 2, TEXT, None));
            rows.extend(part(t(Msg::SettingsLimit), 2, DIM, None));
        }
        rows
    }

    fn draw(&mut self, (cols, rows): (u16, u16)) -> io::Result<Vec<u8>> {
        let (width, height) = (usize::from(cols), usize::from(rows));
        let lang = self.lang;
        let foot = match self.asked {
            Some(switch) => fill(Msg::SettingsAsk.text(lang), &[self.name(switch)]),
            None => self.said.clone(),
        };
        // An answer that is owed comes first: it stands whole above the keys, and the list gets what is left.
        let mut foot = if foot.is_empty() {
            Vec::new()
        } else {
            wrap(&foot, width.saturating_sub(4))
        };
        let most = height.saturating_sub(3).max(1);
        self.cut = foot.len() > most || height < 3;
        foot.truncate(most);
        let room = height.saturating_sub(2 + foot.len());
        let mut body = self.body(width, None);
        self.short = body.len() > room;
        if self.short {
            body = self.body(width, Some(room));
            // In a window without room for both, the selected one is seen.
            let first = body
                .iter()
                .position(|row| row.switch == Some(self.selected));
            let first = first.unwrap_or(0).min(body.len().saturating_sub(room));
            body.drain(..first);
            body.truncate(room);
        }
        let mut out = Vec::new();
        self.lines = vec![None; height];
        let mut put = |y: usize, text: &str, fg: u8, bg: u8, bold: bool| -> io::Result<()> {
            if y >= height {
                return Ok(());
            }
            let mut line = String::new();
            let mut used = 0;
            for c in text.chars() {
                let n = c.width().unwrap_or(0);
                if used + n > width {
                    break;
                }
                used += n;
                line.push(c);
            }
            line.push_str(&" ".repeat(width - used));
            let line = line.with(Color::AnsiValue(fg)).on(Color::AnsiValue(bg));
            let line = if bold { line.bold() } else { line };
            queue!(out, MoveTo(0, y as u16), Print(line))
        };
        let title = format!(" ⬢ KOVAN   {}", Msg::SettingsTitle.text(lang));
        put(0, &title, HONEY, HOT, true)?;
        for y in 0..room {
            match body.get(y) {
                Some(row) => {
                    self.lines[y + 1] = row.switch;
                    put(y + 1, &row.text, row.color, NIGHT, row.color == HONEY)?;
                }
                None => put(y + 1, "", TEXT, NIGHT, false)?,
            }
        }
        for (i, line) in foot.iter().enumerate() {
            put(1 + room + i, &format!("  {line}"), HONEY, HOT, true)?;
        }
        if height > 1 {
            put(height - 1, Msg::SettingsKeys.text(lang), TEXT, HOT, false)?;
        }
        Ok(out)
    }
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            DisableMouseCapture,
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

/// Show the switches until the person goes back.
pub(in crate::mux) fn open(lang: Lang) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let _reset = Reset;
    let mut out = io::stdout();
    // With its marks a paste is one event, and no letter of it can be a yes.
    execute!(
        out,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        Hide
    )?;
    let mut view = View::new(read(), lang, agent_above());
    let mut old = Vec::new();
    loop {
        let frame = view.draw(terminal::size()?)?;
        if frame != old {
            out.write_all(&frame)?;
            out.flush()?;
            old = frame;
        }
        let stood = view.asked.is_some();
        let deed = if event::poll(AGAIN)? {
            match event::read()? {
                // The terminal may have cut the picture, also when the size is the old one again.
                Event::Resize(..) => {
                    old.clear();
                    Deed::Stay
                }
                Event::Key(key) => view.key(key),
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    view.click(m.row.into())
                }
                _ => Deed::Stay,
            }
        } else {
            Deed::Stay
        };
        match deed {
            Deed::Back => return Ok(()),
            Deed::Set(switch, allow) => {
                let result = change(switch, allow, &view.now, lang);
                view.done(result);
            }
            Deed::Stay => {}
        }
        if !stood && view.asked.is_some() {
            // A paste out of Home has no marks: its "y" would come right behind its Enter.
            if !crate::mux::home::typed_out()? {
                view.asked = None;
            }
            old.clear();
        }
        view.fresh(read());
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Fault, State};
    use super::*;
    use crate::i18n::untranslated;

    fn settings(worktrees: (bool, Holder), links: (bool, Holder)) -> Settings {
        let state = |switch, (allowed, holder)| State {
            switch,
            allowed,
            holder,
        };
        Settings {
            states: [
                state(Switch::Worktrees, worktrees),
                state(Switch::Links, links),
            ],
            unknown: Vec::new(),
            path: Some("/h/.config/kovan/settings.toml".into()),
            owner_path: "/etc/kovan/settings.toml".into(),
            seen: None,
        }
    }
    fn nobody() -> Settings {
        settings((false, Holder::Nobody), (false, Holder::Nobody))
    }
    fn press(view: &mut View, code: KeyCode) -> Deed {
        view.key(KeyEvent::from(code))
    }
    fn set(deed: Deed) -> Option<(Switch, bool)> {
        match deed {
            Deed::Set(switch, allow) => Some((switch, allow)),
            _ => None,
        }
    }
    /// The picture as lines of text.
    fn shown(view: &mut View, size: (u16, u16)) -> Vec<String> {
        let frame = String::from_utf8(view.draw(size).unwrap()).unwrap();
        let codes = regex::Regex::new("\x1b\\[[0-9;?]*[A-Za-z]").unwrap();
        let at = regex::Regex::new("\x1b\\[[0-9]+;1H").unwrap();
        let mut lines: Vec<_> = at
            .split(&frame)
            .map(|line| codes.replace_all(line, "").trim_end().to_owned())
            .collect();
        lines.remove(0);
        lines
    }
    /// One line without the breaks, to look for a sentence that is wrapped.
    fn flat(view: &mut View, size: (u16, u16)) -> String {
        let text = shown(view, size).join(" ");
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn to_allow_takes_a_yes_and_to_forbid_does_not() {
        for (lang, yes) in [(Lang::En, 'y'), (Lang::Tr, 'e'), (Lang::Tr, 'y')] {
            let mut view = View::new(nobody(), lang, false);
            // A held Enter repeats itself and must not answer its own question.
            for _ in 0..7 {
                assert_eq!(set(press(&mut view, KeyCode::Enter)), None);
            }
            assert!(
                view.asked.is_some(),
                "seven times Enter: asked, taken away, asked"
            );
            assert_eq!(
                set(press(&mut view, KeyCode::Char(yes))),
                Some((Switch::Worktrees, true))
            );
            // The letter alone is no wish, and a space is none either.
            assert_eq!(set(press(&mut view, KeyCode::Char(yes))), None);
            assert_eq!(set(press(&mut view, KeyCode::Char(' '))), None);
            assert_eq!(view.asked, None);
            // Another key takes the question away and does nothing else.
            for other in [
                KeyCode::Down,
                KeyCode::Esc,
                KeyCode::Char('q'),
                KeyCode::Char('x'),
            ] {
                press(&mut view, KeyCode::Enter);
                assert!(matches!(press(&mut view, other), Deed::Stay));
                assert_eq!((view.selected, view.asked), (0, None));
                assert_eq!(set(press(&mut view, KeyCode::Char(yes))), None);
            }
            let both = settings((true, Holder::Person), (true, Holder::Person));
            let mut view = View::new(both, lang, false);
            press(&mut view, KeyCode::Down);
            assert_eq!(
                set(press(&mut view, KeyCode::Enter)),
                Some((Switch::Links, false))
            );
        }
        // In English the first letter of the Turkish yes is none.
        let mut view = View::new(nobody(), Lang::En, false);
        press(&mut view, KeyCode::Enter);
        assert_eq!(set(press(&mut view, KeyCode::Char('e'))), None);
        // Ctrl-Y is no yes, and Ctrl-C leaves.
        press(&mut view, KeyCode::Enter);
        let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert!(matches!(view.key(control('y')), Deed::Stay));
        assert!(matches!(view.key(control('c')), Deed::Back));
    }

    #[test]
    fn a_click_selects_then_acts_and_never_says_yes() {
        let mut view = View::new(nobody(), Lang::En, false);
        shown(&mut view, (80, 24));
        let line = |view: &View, index| view.lines.iter().position(|l| *l == Some(index)).unwrap();
        let links = line(&view, 1);
        assert_eq!(set(view.click(links)), None);
        assert_eq!((view.selected, view.asked), (1, None));
        view.click(links);
        assert_eq!(view.asked, Some(Switch::Links));
        assert_eq!(set(view.click(links)), None);
        assert_eq!(view.asked, None);
        // A line without a switch, and one that is not there.
        for nothing in [0, 23, 99] {
            assert!(matches!(view.click(nothing), Deed::Stay));
            assert_eq!((view.selected, view.asked), (1, None));
        }
    }

    #[test]
    fn what_is_held_does_not_move_and_says_who_holds_it() {
        let holders = [
            Holder::Owner(None),
            Holder::Owner(Some(Fault::UnknownKey("worktree".into()))),
            Holder::Variable(false),
            Holder::Variable(true),
            Holder::Broken(Fault::NotToml),
            Holder::Broken(Fault::NoHome),
        ];
        for lang in [Lang::En, Lang::Tr] {
            for holder in holders.clone() {
                let now = settings((false, holder.clone()), (false, Holder::Nobody));
                let mut view = View::new(now, lang, false);
                assert_eq!(set(press(&mut view, KeyCode::Enter)), None);
                assert_eq!(view.asked, None, "{holder:?}");
                assert_eq!(view.said, view.now.held(Switch::Worktrees, lang));
                let words = view.said.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(flat(&mut view, (80, 24)).contains(&words), "{words}");
            }
            // Under an agent the state is shown, and nothing is asked.
            let mut view = View::new(nobody(), lang, true);
            assert_eq!(set(press(&mut view, KeyCode::Enter)), None);
            assert_eq!(view.asked, None);
            assert!(flat(&mut view, (100, 24)).contains(Msg::SettingsAgentAbove.text(lang)));
        }
    }

    #[test]
    fn a_question_falls_when_the_file_has_changed() {
        let mut view = View::new(nobody(), Lang::En, false);
        press(&mut view, KeyCode::Enter);
        view.fresh(nobody());
        assert!(view.asked.is_some(), "nothing has changed");
        let mut other = nobody();
        other.seen = Some(b"# a note\n".to_vec());
        view.fresh(other);
        assert_eq!(view.asked, None);
        assert_eq!(set(press(&mut view, KeyCode::Char('y'))), None);
        // A lock that comes while the question stands.
        press(&mut view, KeyCode::Enter);
        let locked = || settings((false, Holder::Owner(None)), (false, Holder::Owner(None)));
        view.fresh(locked());
        assert_eq!(view.asked, None);
        // A refusal is shown until the next key.
        view.done(Err(io::Error::other("no room")));
        assert!(flat(&mut view, (80, 24)).contains("no room"));
        press(&mut view, KeyCode::Down);
        assert!(!flat(&mut view, (80, 24)).contains("no room"));
    }

    #[test]
    fn both_languages_fit_from_40_columns_and_the_question_is_whole() {
        const NONE: [String; 0] = [];
        // Words of the file and of git.
        const NAMES: [&str; 1] = ["git"];
        for size in [(40, 9), (40, 24), (60, 16), (80, 24), (140, 40)] {
            for selected in [0, 1] {
                let picture = |lang| {
                    let mut view = View::new(nobody(), lang, false);
                    view.selected = selected;
                    let plain = shown(&mut view, size);
                    assert_eq!(plain.len(), usize::from(size.1), "{size:?}");
                    assert!(plain.iter().all(|line| cells(line) <= usize::from(size.0)));
                    let own = view.name(Switch::ALL[selected]);
                    assert!(
                        plain.iter().any(|l| l.contains(&format!("▸ {own}"))),
                        "{plain:?}"
                    );
                    assert!(plain.last().unwrap().contains("Esc"));
                    // What counts for both is seen in every window that Home takes.
                    let counts = format!("● {}", Msg::SettingsForbidden.text(lang));
                    let both = plain.iter().filter(|line| line.contains(&counts)).count();
                    assert_eq!(both, 2, "{size:?} {plain:?}");
                    press(&mut view, KeyCode::Enter);
                    let ask = fill(Msg::SettingsAsk.text(lang), &[own]);
                    let ask = ask.split_whitespace().collect::<Vec<_>>().join(" ");
                    let asked = flat(&mut view, size);
                    assert!(asked.contains(&ask), "{size:?} {asked}");
                    format!("{} {asked}", plain.join(" "))
                };
                let (en, tr) = (picture(Lang::En), picture(Lang::Tr));
                assert_eq!(untranslated(&en, &tr, &NAMES), NONE, "{en}\n{tr}");
            }
        }
        // Smaller than any window that Home takes: no panic, and no yes to a part of the question.
        for size in [(0, 0), (1, 1), (5, 2), (12, 3), (80, 2), (40, 4)] {
            let mut view = View::new(nobody(), Lang::Tr, false);
            press(&mut view, KeyCode::Enter);
            view.draw(size).unwrap();
            assert_eq!(set(press(&mut view, KeyCode::Char('e'))), None, "{size:?}");
        }
    }

    #[test]
    fn links_without_worktrees_say_that_they_have_no_effect() {
        for lang in [Lang::En, Lang::Tr] {
            let words = Msg::SettingsNoEffect.text(lang);
            let on = || Holder::Person;
            let mut alone = View::new(settings((false, on()), (true, on())), lang, false);
            assert!(flat(&mut alone, (80, 24)).contains(words));
            let mut both = View::new(settings((true, on()), (true, on())), lang, false);
            assert!(!flat(&mut both, (80, 24)).contains(words));
        }
    }

    #[test]
    fn where_the_whole_does_not_fit_a_yes_says_that_it_has_no_effect_yet() {
        for lang in [Lang::En, Lang::Tr] {
            let words = Msg::SettingsNotYet.text(lang);
            for (size, said) in [((40, 9), true), ((80, 24), false)] {
                let mut view = View::new(nobody(), lang, false);
                shown(&mut view, size);
                view.done(Ok(settings(
                    (true, Holder::Person),
                    (false, Holder::Nobody),
                )));
                assert_eq!(view.said == words, said, "{size:?}");
                assert!(flat(&mut view, size).contains(words), "{size:?}");
                view.done(Ok(nobody()));
                press(&mut view, KeyCode::Down);
                assert!(view.said.is_empty());
            }
        }
    }

    #[test]
    fn a_long_path_is_cut_into_lines_and_nothing_of_it_is_lost() {
        let path = format!("/{}", "ağaç/".repeat(30));
        for width in [1, 7, 40] {
            let lines = wrap(&format!("held by {path} now"), width);
            assert!(lines.iter().all(|line| cells(line) <= width));
            let joined: String = lines.concat().split_whitespace().collect();
            assert_eq!(joined, format!("heldby{path}now"));
        }
        assert_eq!(wrap("", 10), [""]);
    }
}
