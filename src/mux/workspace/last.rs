//! `kovan start` after a server has gone: the layout that was kept is offered before the new session is opened, and not after
//! it was left. An offer and never a force: without a person at a terminal, and without an Enter, nothing comes back.
use super::{agents, ago, made, made::Why, path, rebuild, Back, Instance, Window};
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
        let (start, pid) = self.server_of(&newest)?;
        let earlier = Self {
            server: self.server.clone(),
            prefix: self.prefix.clone(),
            own: format!("{}{start}-{pid}-", self.prefix),
        };
        let checkpoint = earlier.name(session);
        let age = previous.iter().find(|(name, _)| *name == checkpoint)?.1;
        let (windows, _, why) = self.layout(&checkpoint);
        if why.is_some() {
            return None;
        }
        Some(Kept {
            checkpoint,
            session: session.to_owned(),
            windows: windows.len(),
            panes: windows.iter().map(|w| w.panes.len()).sum(),
            age,
        })
    }

    /// The start and the number of the server that wrote this checkpoint.
    pub(super) fn server_of<'a>(&self, checkpoint: &'a str) -> Option<(&'a str, &'a str)> {
        let mut parts = checkpoint.strip_prefix(&self.prefix)?.splitn(3, '-');
        Some((parts.next()?, parts.next()?))
    }

    /// What a checkpoint of this socket holds, its bytes, and why it is not offered. It looks at none of the folders: one can lie
    /// on a computer that does not answer.
    pub(super) fn layout(&self, checkpoint: &str) -> (Vec<Window>, Vec<u8>, Option<Why>) {
        let read = || {
            let file = path(&self.server, checkpoint).ok()?;
            let data = fs::read(&file).ok()?;
            let windows: Vec<Window> = serde_json::from_slice(&data).ok()?;
            super::validate(&windows).ok()?;
            Some((file, data, windows))
        };
        let Some((file, data, windows)) = read() else {
            return (vec![], vec![], Some(Why::Unreadable));
        };
        let process = self
            .server_of(checkpoint)
            .and_then(|(_, pid)| Pid::from_raw(pid.parse().ok()?));
        let ended = match (agents::made(&file, &data), made::here(), process) {
            (Some(made), Some(here), Some(process)) => made.ended(&here, || runs(process)),
            _ => Err(Why::Unknown),
        };
        (windows, data, ended.err())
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
        let Some(back) = in_place(mux, &self.checkpoint, &self.session, own, true)? else {
            eprintln!("{}", fill(Msg::LastTaken.text(lang), &[&self.session]));
            return Ok(true);
        };
        if back.whole && back.kept && agents::forget(&back.file).is_ok() {
            println!("The automatic checkpoint {} is retired.", self.checkpoint);
        }
        // Nobody else waits while a person reads.
        drop(lock);
        if !back.whole || !back.offers.is_empty() {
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

/// The layout under a name of its own first, and under the good one when it stands. None when somebody has that name already:
/// they keep it, and nothing is built. The caller holds the launch lock.
pub(super) fn in_place(
    mux: &Mux,
    checkpoint: &str,
    session: &str,
    own: bool,
    say: bool,
) -> io::Result<Option<Back>> {
    // KOVAN keeps sessions with any name that tmux takes. One that was kept in just this checkpoint may have it again.
    if !named_so(checkpoint, session) {
        crate::mux::session_name(session)?;
    }
    let names = mux.query(&["-N", "list-sessions", "-F", "#{session_name}"]);
    if names.is_ok_and(|names| names.lines().any(|name| name == session)) {
        return Ok(None);
    }
    let name = format!("recovered-{}", std::process::id());
    let mut back = rebuild(mux, checkpoint, &name, session, own, say)?;
    // tmux reads a format in the new name, and a format can start a program.
    let plain = super::super::literal(session);
    mux.query(&["-N", "rename-session", "-t", &back.sid, "--", &plain])
        .map_err(|e| {
            io::Error::other(format!(
                "everything stands in {name}, but not as {session}: {e}"
            ))
        })?;
    // Some signs come out otherwise. The program that asked would look for a session that is not there.
    let named = mux.query(&[
        "-N",
        "display-message",
        "-p",
        "-t",
        &format!("{}:", back.sid),
        "#{session_name}",
    ])?;
    if named != session {
        return Err(io::Error::other(format!(
            "everything stands in {named}, but not as {session}"
        )));
    }
    // Its sidebar has kept it under the first name and looks again in 30 seconds. When the server ends before that, nobody would
    // ask about `session` any more, so the checkpoint that it came from stays until the new one stands.
    let sidebar = super::first_sidebar(mux, &back.sid);
    if !super::disabled() && !matches!(sidebar, Ok(None)) {
        let kept = Instance::of(mux, &back.sid).map(|instance| {
            instance.keep_now(session)?;
            let first = path(&instance.server, &instance.name(&name))?;
            if first.exists() {
                agents::forget(&first)?;
            }
            Ok::<_, io::Error>(())
        });
        back.kept = matches!(kept, Some(Ok(())));
    }
    Ok(Some(back))
}

/// Whether an automatic checkpoint was kept of a session with this name.
fn named_so(checkpoint: &str, session: &str) -> bool {
    let mut parts = checkpoint.splitn(5, '-');
    let own: Vec<&str> = parts.by_ref().take(4).collect();
    let printable = !session.is_empty() && !session.chars().any(char::is_control);
    own.len() == 4 && own[0] == "auto" && printable && {
        let by = Instance {
            server: Mux {
                socket: vec![],
                anchor: None,
            },
            prefix: String::new(),
            own: own.join("-") + "-",
        };
        by.name(session) == checkpoint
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
