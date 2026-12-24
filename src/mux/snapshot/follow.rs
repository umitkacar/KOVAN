//! `kovan snapshot … --follow`: one program for each server that stays and answers, in the place of one for each reading.
//!
//! It never speaks first. The other side writes `now N` or `wait N` and gets one document with that number in it, so the age
//! of a reading still counts from its request: an answer that lay in a pipe while a computer slept is an old one by itself.
use super::{host_id, read};
use crate::mux::{cache::forget, machines::Operator, Mux};
use std::{
    env,
    io::{self, BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender},
    thread,
    time::{Duration, Instant},
};

/// A `wait` is read after this time at the latest. Whoever asks adds it to the time that a reading may take: the window
/// of KOVAN gives a `wait` this second and two more.
const HOLD: Duration = Duration::from_secs(1);
/// The exit code for another server in the place of the first. Every failure has 1.
const OTHER_SERVER: i32 = 3;
/// Whoever has not asked for so long has forgotten us.
const ALONE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Request {
    number: u64,
    /// `now`: the proof behind a terminal hangs on it, so it is read at once and whole.
    now: bool,
}

impl Request {
    fn parse(line: &str) -> Option<Self> {
        let (word, number) = line.split_once(' ')?;
        let now = match word {
            "now" => true,
            "wait" => false,
            _ => return None,
        };
        // One spelling for each number: no sign, no zero in front.
        let plain = number.bytes().all(|b| b.is_ascii_digit()) && !number.starts_with('0');
        let number = number.parse().ok().filter(|_| plain)?;
        Some(Self { number, now })
    }
}

/// Lines from `from` until its end. What is no request ends the program, and so does a number that does not grow.
fn listen(from: impl Read, to: &SyncSender<io::Result<Request>>) {
    let (mut line, mut last) = (Vec::new(), 0);
    for byte in BufReader::with_capacity(64, from).bytes() {
        let read = match byte {
            Ok(b'\n') => {
                let request = std::str::from_utf8(&line).ok().and_then(Request::parse);
                line.clear();
                request.filter(|request| request.number > last)
            }
            Ok(byte) if line.len() < 32 => {
                line.push(byte);
                continue;
            }
            _ => None,
        };
        let good = read.map(|request| last = request.number).is_some();
        let said = read.ok_or_else(|| {
            io::Error::other("expected `now N` or `wait N`, each N greater than the last")
        });
        if to.send(said).is_err() || !good {
            return;
        }
    }
}

/// This program on the disk. After an update it is another one, and an old reader must not live on behind it.
fn program() -> Option<(u64, u64, i64, i64)> {
    let file = env::current_exe().and_then(|path| path.metadata()).ok()?;
    Some((file.dev(), file.ino(), file.mtime(), file.mtime_nsec()))
}

fn alone() -> Duration {
    // Only a debug build knows a word for the tests.
    if cfg!(debug_assertions) {
        let word = env::var(concat!("KOVAN_TEST", "_ALONE_MS"));
        if let Some(ms) = word.ok().and_then(|ms| ms.parse().ok()) {
            return Duration::from_millis(ms);
        }
    }
    ALONE
}

pub(super) fn run(mux: &Mux, [names, clients, views, operator]: [bool; 4]) -> io::Result<()> {
    let (own, host, alone) = (program(), host_id(), alone());
    let (to, requests) = sync_channel(8);
    thread::spawn(move || listen(io::stdin().lock(), &to));
    let mut server = None;
    loop {
        let mut request = match requests.recv_timeout(alone) {
            Ok(request) => request?,
            Err(_) => return Ok(()),
        };
        let until = Instant::now() + HOLD;
        // One answer, for the newest request. The one before it has been given up by whoever asked.
        loop {
            let rest = if request.now {
                Duration::ZERO
            } else {
                until.saturating_duration_since(Instant::now())
            };
            match requests.recv_timeout(rest) {
                Ok(newer) => request = newer?,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
        if own.is_none() || program() != own {
            return Ok(());
        }
        if request.now {
            // Nothing of an earlier reading, not even a classification that is still young.
            forget();
        }
        // Read anew each time: a grant that is taken back ends with the next answer.
        let grant = operator.then(Operator::load_labels).transpose()?;
        let mut document = read(mux, host.clone(), names, clients, views, grant.as_ref())?;
        if let Some(row) = document.panes.first() {
            let this = (row.pin.server, row.pin.started);
            if *server.get_or_insert(this) != this {
                // No fault of anybody: whoever asks begins the next reader at once.
                eprintln!("kovan: this is another server than before");
                std::process::exit(OTHER_SERVER);
            }
        }
        document.request = Some(request.number);
        // Whole before its first byte, as without `--follow`.
        let mut text = serde_json::to_vec(&document)?;
        text.push(b'\n');
        let mut out = io::stdout().lock();
        out.write_all(&text)?;
        out.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str) -> Vec<Option<(bool, u64)>> {
        let (to, from) = sync_channel(64);
        listen(text.as_bytes(), &to);
        drop(to);
        from.iter()
            .map(|said| said.ok().map(|r| (r.now, r.number)))
            .collect()
    }

    #[test]
    fn a_request_is_a_word_and_a_number_that_grows() {
        assert_eq!(
            heard("wait 1\nnow 2\nwait 10\n"),
            [Some((false, 1)), Some((true, 2)), Some((false, 10))]
        );
        // The first wrong one is the last that is heard.
        for wrong in [
            "now",
            "now ",
            "now 0",
            "now 01",
            "now +3",
            "now 3 ",
            " now 3",
            "now  3",
            "Now 3",
            "later 3",
            "",
            "now 1",
            "now 18446744073709551616",
            "now \u{663}",
            "now 1111111111111111111111111111111111111",
        ] {
            assert_eq!(
                heard(&format!("wait 1\n{wrong}\nnow 5\n")),
                [Some((false, 1)), None],
                "{wrong:?}"
            );
        }
        // What has no end is no line.
        assert_eq!(heard("wait 1\nnow 2"), [Some((false, 1))]);
    }
}
