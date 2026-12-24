//! A question to a tmux server without a program for it.
//!
//! tmux's own client says who it is, sends the words of the command and writes down what comes back. The same is done here over
//! the socket, in the words of tmux-protocol.h, so the server sees what it sees of `tmux -N`: a client that is attached to
//! nothing. Most of the time of a question goes into starting that program, some 2 ms where the answer takes a few tenths, and a
//! key asks four times.
//!
//! What is not as expected before the question has gone out is left to the program: it has the better words for what is wrong.
//! After that there is no second way. A question can be a key, and a key must not go out twice.
use rustix::net::{sockopt, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    os::unix::{fs::MetadataExt, net::UnixStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// `PROTOCOL_VERSION` of tmux-protocol.h, since tmux 1.8. A server with another one answers with its own and does nothing else.
const VERSION: u32 = 8;
const MSG_VERSION: u32 = 12;
const IDENTIFY_TERM: u32 = 101;
const IDENTIFY_TTYNAME: u32 = 102;
const IDENTIFY_DONE: u32 = 106;
const IDENTIFY_CLIENTPID: u32 = 107;
const IDENTIFY_CWD: u32 = 108;
const IDENTIFY_FEATURES: u32 = 109;
const IDENTIFY_LONGFLAGS: u32 = 111;
const COMMAND: u32 = 200;
const EXIT: u32 = 203;
const EXITING: u32 = 205;
const READ_OPEN: u32 = 300;
const READ: u32 = 301;
const READ_DONE: u32 = 302;
const WRITE_OPEN: u32 = 303;
const WRITE: u32 = 304;
const WRITE_READY: u32 = 305;

/// What `tmux -u -N` says of itself: it takes UTF-8, and it starts no server.
const FLAGS: u64 = 0x10000 | 0x1000;
/// The head of a message: its kind, its length with the head, the version and the process of whoever writes.
const HEAD: usize = 16;
/// `MAX_IMSGSIZE`: no message is longer, also not one of the server.
const LONGEST: usize = 16384;
/// Marks a length of which a descriptor comes along. None is taken here: what is sent with a message is left in the socket.
const WITH_FD: u32 = 0x8000_0000;
const LIMIT: usize = 4 << 20;

/// Commands that only ask. One that starts something takes the folder and the surroundings of its client along, and ours tells
/// neither. `source-file -` is for the requests that KOVAN writes itself: a look, keys, a size.
const ASKS: [&str; 9] = [
    "capture-pane",
    "display-message",
    "has-session",
    "list-clients",
    "list-panes",
    "list-sessions",
    "list-windows",
    "show-options",
    "show-window-options",
];

/// What the program would have printed and how it would have ended.
pub(super) struct Reply {
    pub(super) code: i32,
    pub(super) out: Vec<u8>,
    pub(super) err: Vec<u8>,
}

/// Asks the server of `socket`, which is written as for the program. None: ask the program; nothing has gone out then.
/// `input` is what the program would read from its standard input.
pub(super) fn ask(
    socket: &[String],
    words: &[&str],
    input: Option<&[u8]>,
    timeout: Duration,
) -> io::Result<Option<Reply>> {
    let end = Instant::now() + timeout;
    // For whoever wants the old way, and for the tests that put something between KOVAN and its core.
    if env::var_os("KOVAN_ASK_BY_PROGRAM").is_some() {
        return Ok(None);
    }
    // `-N` is for the program: here a server that is not there is never started.
    let words = words.strip_prefix(&["-N"]).unwrap_or(words);
    let asks = |one: &[&str]| {
        // tmux ends a command at a word that ends with ';', too. No question of ours has one.
        one.first().is_some_and(|word| ASKS.contains(word))
            && one.iter().all(|word| !word.ends_with(';'))
    };
    let ours = match input {
        Some(_) => words == ["source-file", "-"],
        None => words.split(|word| *word == ";").all(asks),
    };
    let (true, Some(path)) = (ours, path(socket)) else {
        return Ok(None);
    };
    let Some(hello) = hello(words) else {
        return Ok(None);
    };
    let stream = match connect(&path, timeout) {
        Ok(stream) => stream,
        // A server that stands still, with a full queue. The program would wait for it once more.
        Err(why) if why.kind() == io::ErrorKind::WouldBlock => return Err(late(why)),
        Err(_) => return Ok(None),
    };
    Line { stream, end }.run(&hello, input)
}

/// The first words, and the command itself. None: it does not fit into a message.
fn hello(words: &[&str]) -> Option<Vec<u8>> {
    let mut command = i32::try_from(words.len()).ok()?.to_ne_bytes().to_vec();
    for word in words {
        if word.contains('\0') {
            return None;
        }
        command.extend(word.as_bytes());
        command.push(0);
    }
    if words.is_empty() || command.len() > LONGEST - HEAD {
        return None;
    }
    let mut hello = vec![];
    message(&mut hello, IDENTIFY_LONGFLAGS, &FLAGS.to_ne_bytes());
    message(&mut hello, IDENTIFY_TERM, b"dumb\0");
    message(&mut hello, IDENTIFY_FEATURES, &0i32.to_ne_bytes());
    message(&mut hello, IDENTIFY_TTYNAME, b"\0");
    message(&mut hello, IDENTIFY_CWD, b"/\0");
    let own = i32::try_from(std::process::id()).ok()?;
    message(&mut hello, IDENTIFY_CLIENTPID, &own.to_ne_bytes());
    message(&mut hello, IDENTIFY_DONE, &[]);
    message(&mut hello, COMMAND, &command);
    Some(hello)
}

fn message(out: &mut Vec<u8>, kind: u32, data: &[u8]) {
    let length = u32::try_from(HEAD + data.len()).expect("a short message");
    for part in [kind, length, VERSION, std::process::id()] {
        out.extend(part.to_ne_bytes());
    }
    out.extend(data);
}

/// Where the program would look for the server. Only for one that is named: without a name it is the server around this process, and
/// the program tells it by more than its path.
fn path(socket: &[String]) -> Option<PathBuf> {
    match socket {
        [flag, path] if flag == "-S" => Some(path.into()),
        [flag, name] if flag == "-L" => named(name, env::var_os("TMUX_TMPDIR")),
        _ => None,
    }
}

/// `make_label` of tmux.c. A folder that is not as tmux wants it is a matter for the program.
fn named(name: &str, folder: Option<OsString>) -> Option<PathBuf> {
    let root = folder
        .filter(|folder| !folder.is_empty())
        .and_then(|folder| fs::canonicalize(folder).ok())
        .or_else(|| fs::canonicalize("/tmp").ok())?;
    let uid = rustix::process::getuid().as_raw();
    let base = root.join(format!("tmux-{uid}"));
    let state = fs::symlink_metadata(&base).ok()?;
    (state.is_dir() && state.uid() == uid && state.mode() & 0o007 == 0).then(|| base.join(name))
}

fn connect(path: &Path, timeout: Duration) -> io::Result<UnixStream> {
    let address = SocketAddrUnix::new(path)?;
    // No program that another thread starts in this moment gets it. macOS can say so only afterwards.
    #[cfg(target_os = "linux")]
    let flags = SocketFlags::CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    let flags = SocketFlags::empty();
    let socket = rustix::net::socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC)?;
    // Also for the connection itself: a server that stands still lets it wait as soon as its queue is full.
    sockopt::set_socket_timeout(&socket, sockopt::Timeout::Send, Some(timeout))?;
    rustix::net::connect(&socket, &address)?;
    Ok(socket.into())
}

struct Line {
    stream: UnixStream,
    end: Instant,
}

impl Line {
    fn run(mut self, hello: &[u8], input: Option<&[u8]>) -> io::Result<Option<Reply>> {
        self.send(hello)?;
        let mut input = input;
        let mut reply = Reply {
            code: 0,
            out: vec![],
            err: vec![],
        };
        // The stream of the server that is meant for the standard output, and the one for the errors.
        let (mut out, mut err) = (None, None);
        let mut first = true;
        loop {
            let (kind, version, data) = self.next()?;
            if version != VERSION || kind == MSG_VERSION {
                // Said in the place of the first answer: the server has read our version and nothing behind it.
                return if first { Ok(None) } else { Err(unexpected()) };
            }
            first = false;
            match kind {
                WRITE_OPEN => {
                    let (stream, fd) = (number(&data, 0)?, number(&data, 4)?);
                    // A server can ask its client to write a file of the person. Ours asks for the two outputs of the program.
                    let known = match (fd, data.get(12..)) {
                        (1, Some([] | [0])) => out.replace(stream).is_none(),
                        (2, Some([] | [0])) => err.replace(stream).is_none(),
                        _ => false,
                    };
                    if !known {
                        return Err(unexpected());
                    }
                    self.tell(WRITE_READY, &[stream, 0], &[])?;
                }
                WRITE => {
                    let stream = Some(number(&data, 0)?);
                    let place = if stream == out {
                        &mut reply.out
                    } else if stream == err {
                        &mut reply.err
                    } else {
                        return Err(unexpected());
                    };
                    place.extend(&data[4..]);
                    if place.len() > LIMIT {
                        return Err(io::Error::other("oversized answer from tmux"));
                    }
                }
                READ_OPEN => {
                    // The same for reading: what is handed over is the input of this question, once, and no file.
                    let stream = number(&data, 0)?;
                    let (0, Some([] | [0] | b"-\0"), Some(bytes)) =
                        (number(&data, 4)?, data.get(8..), input.take())
                    else {
                        return Err(unexpected());
                    };
                    for part in bytes.chunks(LONGEST - HEAD - 4) {
                        self.tell(READ, &[stream], part)?;
                    }
                    self.tell(READ_DONE, &[stream, 0], &[])?;
                }
                EXIT => {
                    if data.len() >= 4 {
                        reply.code = number(&data, 0)?;
                    }
                    // The program says good-bye, too. That nobody hears it any more is no fault of the answer.
                    let _ = self.tell(EXITING, &[], &[]);
                    return Ok(Some(reply));
                }
                _ => return Err(unexpected()),
            }
        }
    }

    fn tell(&mut self, kind: u32, numbers: &[i32], data: &[u8]) -> io::Result<()> {
        let mut body: Vec<u8> = numbers.iter().flat_map(|n| n.to_ne_bytes()).collect();
        body.extend(data);
        let mut out = vec![];
        message(&mut out, kind, &body);
        self.send(&out)
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.set_write_timeout(Some(self.left()?))?;
        self.stream.write_all(bytes).map_err(late)
    }

    /// Kind, version and content of the next message.
    fn next(&mut self) -> io::Result<(u32, u32, Vec<u8>)> {
        let mut head = [0; HEAD];
        self.fill(&mut head)?;
        let word = |at: usize| u32::from_ne_bytes(head[at..at + 4].try_into().unwrap());
        let length = (word(4) & !WITH_FD) as usize;
        if !(HEAD..=LONGEST).contains(&length) {
            return Err(unexpected());
        }
        let mut data = vec![0; length - HEAD];
        self.fill(&mut data)?;
        Ok((word(0), word(8) & 0xff, data))
    }

    fn fill(&mut self, mut place: &mut [u8]) -> io::Result<()> {
        while !place.is_empty() {
            self.stream.set_read_timeout(Some(self.left()?))?;
            match self.stream.read(place) {
                Ok(0) => return Err(io::Error::other("the tmux server has ended")),
                Ok(n) => place = &mut place[n..],
                Err(why) if why.kind() == io::ErrorKind::Interrupted => {}
                Err(why) => return Err(late(why)),
            }
        }
        Ok(())
    }

    fn left(&self) -> io::Result<Duration> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(late(io::ErrorKind::TimedOut.into()));
        }
        Ok(left)
    }
}

fn number(data: &[u8], at: usize) -> io::Result<i32> {
    data.get(at..at + 4)
        .map(|part| i32::from_ne_bytes(part.try_into().unwrap()))
        .ok_or_else(unexpected)
}

fn unexpected() -> io::Error {
    io::Error::other("unexpected answer from tmux")
}

/// The time-out of a socket is called "would block" by the system.
fn late(why: io::Error) -> io::Error {
    match why.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            io::Error::new(io::ErrorKind::TimedOut, "tmux client timed out")
        }
        _ => why,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_written_as_tmux_reads_it() {
        let mut out = vec![];
        message(&mut out, COMMAND, b"ab");
        let word = |at: usize| u32::from_ne_bytes(out[at..at + 4].try_into().unwrap());
        assert_eq!((word(0), word(4), word(8)), (200, 18, 8));
        assert_eq!((word(12), &out[16..]), (std::process::id(), &b"ab"[..]));
    }

    #[test]
    fn what_does_not_fit_is_left_to_the_program() {
        assert!(hello(&["display-message", "-p", "x"]).is_some());
        let long = "x".repeat(LONGEST);
        assert!(hello(&["display-message", &long]).is_none());
        assert!(hello(&["display-message", "a\0b"]).is_none());
        assert!(hello(&[]).is_none());
    }

    #[test]
    fn only_what_asks_goes_to_a_server_that_is_named() {
        let root = env::temp_dir().join(format!("kovan-asks-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let place = root.join("s");
        let server = std::os::unix::net::UnixListener::bind(&place).unwrap();
        server.set_nonblocking(true).unwrap();
        let named = ["-S".to_owned(), place.to_str().unwrap().to_owned()];
        // Nobody answers there, so what is asked fails. Whether somebody came is what counts.
        let heard = |socket: &[String], words: &[&str], input: Option<&[u8]>| {
            let answer = ask(socket, words, input, Duration::from_millis(40));
            let came = server.accept().is_ok();
            assert_eq!(came, answer.is_err(), "{words:?}");
            came
        };
        assert!(heard(&named, &["-N", "list-sessions"], None));
        assert!(heard(
            &named,
            &["show-options", "-g", ";", "list-panes"],
            None
        ));
        assert!(heard(&named, &["-N", "source-file", "-"], Some(b"x")));
        assert!(!heard(&[], &["-N", "list-sessions"], None));
        for words in [
            &["-N", "new-window", "-d"][..],
            &["new-session", "-d"],
            &["list-panes", ";", "split-window"],
            // For tmux a command ends at a word that ends like this, too.
            &["display-message", "-p", "x;", "new-window"],
            &["list-panes;", "new-window"],
            &["send-keys", "x"],
            &["-N", "source-file", "-"],
            &["-N"],
            &[],
        ] {
            assert!(!heard(&named, words, None), "{words:?}");
        }
        assert!(!heard(&named, &["-N", "source-file", "/a"], Some(b"x")));
        assert!(!heard(&named, &["load-buffer", "-"], Some(b"x")));
        // Where no server is, the program says so.
        fs::remove_dir_all(&root).unwrap();
        assert!(!heard(&named, &["-N", "list-sessions"], None));
    }

    /// Its queue is full and nobody takes anything out of it. macOS refuses such a connection at once.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_server_that_lets_nobody_in_is_waited_for_once() {
        let root = env::temp_dir().join(format!("kovan-full-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let place = root.join("s");
        let kind = (AddressFamily::UNIX, SocketType::STREAM);
        let server = rustix::net::socket(kind.0, kind.1, None).unwrap();
        rustix::net::bind(&server, &SocketAddrUnix::new(&place).unwrap()).unwrap();
        rustix::net::listen(&server, 0).unwrap();
        let _first = UnixStream::connect(&place).unwrap();
        let named = ["-S".to_owned(), place.to_str().unwrap().to_owned()];
        let begun = Instant::now();
        let answer = ask(
            &named,
            &["-N", "list-sessions"],
            None,
            Duration::from_millis(80),
        );
        // An error, and not the word to ask the program, which would wait once more.
        assert!(answer.is_err_and(|why| why.kind() == io::ErrorKind::TimedOut));
        assert!(begun.elapsed() < Duration::from_secs(1));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_input_is_handed_over_once() {
        let (ours, mut server) = UnixStream::pair().unwrap();
        let asked = std::thread::spawn(move || {
            let line = Line {
                stream: ours,
                end: Instant::now() + Duration::from_secs(5),
            };
            line.run(b"hello", Some(b"the input")).err()
        });
        let mut open = vec![];
        message(
            &mut open,
            READ_OPEN,
            &[3i32.to_ne_bytes(), 0i32.to_ne_bytes()].concat(),
        );
        server.write_all(&open).unwrap();
        server.write_all(&open).unwrap();
        assert!(asked.join().unwrap().is_some());
        let mut heard = vec![];
        server.read_to_end(&mut heard).unwrap();
        let times = heard.windows(9).filter(|part| part == b"the input").count();
        assert_eq!(times, 1);
    }

    #[test]
    fn a_name_is_looked_for_where_tmux_has_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = env::temp_dir().join(format!("kovan-wire-{}", std::process::id()));
        let own = root.join(format!("tmux-{}", rustix::process::getuid().as_raw()));
        fs::create_dir_all(&own).unwrap();
        let mode = |mode| fs::set_permissions(&own, fs::Permissions::from_mode(mode)).unwrap();
        let place = || named("a", Some(root.clone().into()));
        mode(0o700);
        let real = fs::canonicalize(&own).unwrap();
        assert_eq!(place(), Some(real.join("a")));
        // Somebody else could have put a server there.
        mode(0o701);
        assert_eq!(place(), None);
        fs::remove_dir_all(&root).unwrap();
        // tmux passes over a folder that has gone and takes the usual one.
        assert_eq!(place(), named("a", None));
    }
}
