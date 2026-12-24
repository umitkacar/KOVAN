//! `kovan start` after a server has gone: the layout that was kept is offered before the new session is opened, and not after
//! it was left. An offer and never a force: without a person at a terminal, and without an Enter, nothing comes back.
use super::{agents, ago, made, path, rebuild, Instance, Window};
use crate::i18n::{fill, Lang, Msg};
use crate::mux::Mux;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use rustix::process::{test_kill_process, Pid};
use std::{
    fs,
    io::{self, Write},
    time::{Duration, Instant},
};

/// So long a question stands before a key can answer it.
const SEEN: Duration = Duration::from_millis(300);

/// So long an empty server may take to end.
const ENDS: Duration = Duration::from_secs(2);

/// A kept layout of one session, of a server that is proven to have ended.
pub(in crate::mux) struct Kept {
    checkpoint: String,
    session: String,
    windows: usize,
    panes: usize,
    age: Duration,
}

pub(in crate::mux) enum Answer {
    Back,
    Empty,
    /// Ctrl-C: the person wants neither now, and is asked again at the next start.
    Leave,
}

impl Instance {
    /// What the newest earlier server of this socket has kept of `session`. None when it is alive, or when nobody can say: it
    /// was kept on another computer, or its number is in use, also when somebody else has it now.
    pub(in crate::mux) fn kept(&self, session: &str) -> Option<Kept> {
        let previous = self.previous().ok()?;
        let newest = previous.first()?.0.clone();
        let mut parts = newest.strip_prefix(&self.prefix)?.splitn(3, '-');
        let (start, pid) = (parts.next()?, parts.next()?);
        let process = pid.parse().ok().and_then(Pid::from_raw)?;
        let earlier = Self {
            server: self.server.clone(),
            prefix: self.prefix.clone(),
            own: format!("{}{start}-{pid}-", self.prefix),
        };
        let checkpoint = earlier.name(session);
        let age = previous.iter().find(|(name, _)| *name == checkpoint)?.1;
        // What cannot be read or would be refused is not offered.
        let file = path(&self.server, &checkpoint).ok()?;
        let data = fs::read(&file).ok()?;
        if !agents::made(&file, &data)?.ended(&made::here()?, || runs(process)) {
            return None;
        }
        let windows: Vec<Window> = serde_json::from_slice(&data).ok()?;
        super::validate(&windows).ok()?;
        Some(Kept {
            checkpoint,
            session: session.to_owned(),
            windows: windows.len(),
            panes: windows.iter().map(|w| w.panes.len()).sum(),
            age,
        })
    }
}

impl Kept {
    fn text(&self, lang: Lang) -> String {
        let minutes = self.age.as_secs() / 60;
        let age = match (lang, minutes) {
            (Lang::En, _) => ago(self.age),
            (Lang::Tr, 0) => "az önce".to_owned(),
            (Lang::Tr, m) if m < 120 => format!("{m} dakika önce"),
            (Lang::Tr, m) if m < 48 * 60 => format!("{} saat önce", m / 60),
            (Lang::Tr, m) => format!("{} gün önce", m / 60 / 24),
        };
        fill(
            Msg::LastKept.text(lang),
            &[
                &self.session,
                &self.windows.to_string(),
                &self.panes.to_string(),
                &age,
            ],
        )
    }

    pub(in crate::mux) fn ask(&self) -> io::Result<Answer> {
        let lang = Lang::from_env();
        let mut out = io::stdout();
        write!(out, "{}", self.text(lang))?;
        out.flush()?;
        crossterm::terminal::enable_raw_mode()?;
        let answer = answer();
        crossterm::terminal::disable_raw_mode()?;
        writeln!(out)?;
        answer
    }

    /// Builds the layout under a name of its own, and gives it the good name at the end. When a step fails the name is free and
    /// the checkpoint is as it was. When somebody has begun a session of that name meanwhile, they keep it. `own`: the server is
    /// KOVAN's, and reads no settings of the person. False when the person wants to stay outside: the layout stands all the same.
    pub(in crate::mux) fn bring_back(&self, mux: &Mux, own: bool) -> io::Result<bool> {
        let lang = Lang::from_env();
        let lock = Mux::launch_lock()?;
        let there = format!("={}", self.session);
        if mux.query(&["-N", "has-session", "-t", &there]).is_ok() {
            eprintln!("{}", fill(Msg::LastTaken.text(lang), &[&self.session]));
            return Ok(true);
        }
        let name = format!("recovered-{}", std::process::id());
        let back = rebuild(mux, &self.checkpoint, &name, &self.session, own)?;
        mux.query(&["-N", "rename-session", "-t", &back.sid, &self.session])?;
        if back.whole && agents::forget(&back.file).is_ok() {
            println!("The automatic checkpoint {} is retired.", self.checkpoint);
        }
        // Nobody else waits while a person reads.
        drop(lock);
        if back.to_read {
            // The session covers the screen, and these lines with it.
            print!("{}", Msg::LastOpen.text(lang));
            io::stdout().flush()?;
            crossterm::terminal::enable_raw_mode()?;
            let read = answer();
            crossterm::terminal::disable_raw_mode()?;
            println!();
            if matches!(read?, Answer::Leave) {
                println!("{}", fill(Msg::LastStands.text(lang), &[&self.session]));
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn runs(process: Pid) -> bool {
    test_kill_process(process) != Err(rustix::io::Errno::SRCH)
}

impl Instance {
    /// Takes away the empty session that has just been made to ask this server who it is, so that nobody can sit in it while a
    /// question stands. The server goes with it, and the next one on the same socket has to come after its end.
    pub(in crate::mux) fn step_back(&self, sid: &str) -> io::Result<()> {
        let stays = self
            .server
            .query(&["-N", "show-options", "-sv", "exit-empty"]);
        self.server.query(&["-N", "kill-session", "-t", sid])?;
        let pid = self.own[self.prefix.len()..].split('-').nth(1);
        let process = pid.and_then(|pid| pid.parse().ok()).and_then(Pid::from_raw);
        let Some(process) = process.filter(|_| stays.is_ok_and(|set| set == "on")) else {
            return Ok(());
        };
        let asked = Instant::now();
        while runs(process) && asked.elapsed() < ENDS {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}

/// Enter alone is a yes, `n` a no. Something else and an Enter is neither, as when a line for the shell was still on its way.
fn answer() -> io::Result<Answer> {
    // What was typed before the question stood there is no answer to it, nor what comes before anybody can have read it.
    let shown = Instant::now();
    while let Some(left) = SEEN.checked_sub(shown.elapsed()) {
        if event::poll(left)? {
            event::read()?;
        }
    }
    let mut other = false;
    loop {
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c' | 'd') if control => return Ok(Answer::Leave),
            KeyCode::Enter if !other => return Ok(Answer::Back),
            KeyCode::Enter => other = false,
            KeyCode::Char('n' | 'N') if !other => return Ok(Answer::Empty),
            KeyCode::Char(_) => other = true,
            _ => {}
        }
    }
}
