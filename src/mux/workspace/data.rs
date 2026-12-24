//! The kept layouts of the last server as data, for a program that asks a person: a window, for example. `kovan start` asks for the
//! one session that somebody types. Here nobody has typed a name, so all of them are named, also those that are not offered.
use super::{agents, last, made::Why, require, Instance, Mux};
use serde::Serialize;
use std::{collections::HashMap, env, io, os::unix::ffi::OsStrExt, path::Path};

#[derive(Serialize)]
struct Listed {
    format: u8,
    socket: String,
    /// Whether a server answers at this socket now. It has the names of its own sessions.
    running: bool,
    sessions: Vec<Session>,
}

#[derive(Serialize)]
struct Session {
    checkpoint: String,
    /// What it was called. None when only the name of the file is left of it.
    name: Option<String>,
    windows: usize,
    panes: usize,
    age_s: u64,
    /// The last server had it. False: one before that, and nobody has brought it back since.
    last: bool,
    agents: Vec<Sat>,
    /// None: its server is proven to have ended, and it can be brought back.
    why: Option<Why>,
}

#[derive(Serialize)]
struct Sat {
    window: String,
    folder: String,
    agent: &'static str,
}

#[derive(Serialize)]
struct Recovered {
    format: u8,
    /// False: somebody has begun a session of this name. It is theirs, and nothing was built.
    done: bool,
    session: String,
    /// Each pane stands in its own folder, and an automatic checkpoint was retired.
    whole: bool,
    panes: Vec<Pane>,
}

#[derive(Serialize)]
struct Pane {
    /// As in `snapshot --json`: the server, its start, the session, the window, the pane and its process.
    pin: String,
    /// The index of the window in the layout, and the place of the pane in it. Sidebars do not count.
    window: u32,
    place: usize,
    folder_gone: bool,
    agent: Option<&'static str>,
    /// What gets the agent back when a person types it in this pane. KOVAN types it for nobody.
    line: Option<&'static str>,
    why: Option<&'static str>,
}

/// Where the socket of `-L NAME` lies, as tmux has it.
fn socket(mux: &Mux) -> io::Result<String> {
    let [flag, name] = &mux.socket[..] else {
        return Err(io::Error::other("specify -L SERVER or -S SOCKET"));
    };
    if flag == "-S" {
        return Ok(name.clone());
    }
    let root = env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .and_then(|dir| Path::new(&dir).canonicalize().ok())
        .map_or_else(|| Path::new("/tmp").canonicalize(), Ok)?;
    let folder = root.join(format!("tmux-{}", rustix::process::getuid().as_raw()));
    let path = folder.join(name);
    String::from_utf8(path.as_os_str().as_bytes().to_vec()).map_err(io::Error::other)
}

/// The ways in which a server can have called this socket: as it is given, and with its folder resolved. On a Mac /tmp is a link, and
/// tmux says where it leads. The socket itself has gone with its server.
fn places(socket: &str) -> Vec<String> {
    let path = Path::new(socket);
    let real = path.parent().and_then(|dir| dir.canonicalize().ok());
    let real = real.zip(path.file_name()).map(|(dir, name)| dir.join(name));
    let mut places = vec![socket.to_owned()];
    places.extend(real.and_then(|path| Some(path.to_str()?.to_owned())));
    places.dedup();
    places
}

pub(in crate::mux) fn kept(mux: &Mux) -> io::Result<()> {
    let socket = socket(mux)?;
    let server = Mux {
        socket: vec!["-S".into(), socket.clone()],
        anchor: None,
    };
    let now = server.query(&["-N", "list-sessions", "-F", "#{start_time}-#{pid}"]);
    // Everything that earlier servers have left, the newest server first. What the one of now keeps is no question.
    let mut found = vec![];
    for place in places(&socket) {
        let prefix = Instance::prefix(&place);
        let own = now.as_ref().ok().and_then(|rows| rows.lines().next());
        let instance = Instance {
            server: server.clone(),
            own: format!("{prefix}{}-", own.unwrap_or_default()),
            prefix,
        };
        if super::journal::directory()?.is_dir() {
            let (names, _) = instance.earlier()?;
            for (checkpoint, age) in names {
                let by = instance.server_of(&checkpoint);
                let start = by.and_then(|(start, _)| start.parse::<u64>().ok());
                found.push((start, instance.clone(), checkpoint, age.as_secs()));
            }
        }
    }
    found.sort_by_key(|(start, ..)| std::cmp::Reverse(*start));
    let last = found.first().map(|(start, ..)| *start);
    let mut sessions: Vec<Session> = vec![];
    for (start, instance, checkpoint, age_s) in &found {
        let one = session(instance, checkpoint, *age_s, Some(*start) == last)?;
        // A session that a later server had, too, is the later one, unless that one cannot come back.
        let again =
            |other: &Session| one.name.is_some() && other.name == one.name && other.why.is_none();
        if !sessions.iter().any(again) {
            sessions.push(one);
        }
    }
    let listed = Listed {
        format: 1,
        running: now.is_ok(),
        socket,
        sessions,
    };
    println!("{}", serde_json::to_string(&listed)?);
    Ok(())
}

/// The name as it stands in the name of the file, unless it was cut there and has a number behind it.
fn plain_name(instance: &Instance, checkpoint: &str) -> Option<String> {
    let (start, pid) = instance.server_of(checkpoint)?;
    let name = checkpoint.get(instance.prefix.len() + start.len() + pid.len() + 2..)?;
    let cut = name.rsplit_once('_').is_some_and(|(_, tag)| {
        tag.len() == 8 && tag.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    });
    (!cut && instance.name_fits(checkpoint, name)).then(|| name.to_owned())
}

fn session(instance: &Instance, checkpoint: &str, age_s: u64, last: bool) -> io::Result<Session> {
    let (windows, data, why) = instance.layout(checkpoint);
    let file = super::path(&instance.server, checkpoint)?;
    let seats = agents::read(&file, &data);
    let agents = agents::known_seats(&seats)
        .filter_map(|(seat, agent)| {
            let window = windows.iter().find(|w| w.index == seat.window)?;
            Some(Sat {
                window: crate::mux::clean(&format!("{}:{}", window.index, window.name)),
                folder: crate::mux::clean(&window.panes.get(seat.pane)?.dir),
                agent,
            })
        })
        .collect();
    Ok(Session {
        name: agents::session(&file, &data)
            .filter(|name| instance.name_fits(checkpoint, name))
            .or_else(|| plain_name(instance, checkpoint)),
        windows: windows.len(),
        panes: windows.iter().map(|w| w.panes.len()).sum(),
        checkpoint: checkpoint.to_owned(),
        age_s,
        last,
        agents,
        why,
    })
}

/// `recover-workspace NAME SESSION --json`: as the Enter of `kovan start`, under a name of its own until it stands.
pub(in crate::mux) fn recover(mux: &Mux, name: &str, session: &str) -> io::Result<()> {
    let _lock = Mux::launch_lock()?;
    // KOVAN's own server reads no settings of the person, and any other one does.
    let own = Path::new(&socket(mux)?).file_name() == Some("kovan".as_ref());
    let mut said = Recovered {
        format: 1,
        done: false,
        session: session.to_owned(),
        whole: false,
        panes: vec![],
    };
    if let Some(back) = last::in_place(mux, name, session, own, false)? {
        said.done = true;
        said.whole = back.whole;
        said.panes = panes(mux, &back)?;
        if back.whole && back.kept && name.starts_with("auto-") {
            let _ = agents::forget(&back.file);
        }
    }
    println!("{}", serde_json::to_string(&said)?);
    Ok(())
}

fn panes(mux: &Mux, back: &super::Back) -> io::Result<Vec<Pane>> {
    let format =
        "#{pane_id} #{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}";
    let rows = mux.query(&["-N", "list-panes", "-s", "-t", &back.sid, "-F", format])?;
    let pins: HashMap<&str, String> = rows
        .lines()
        .filter_map(|row| row.split_once(' '))
        .map(|(id, pin)| (id, pin.replace(['$', '@', '%'], "")))
        .collect();
    let mut panes = vec![];
    for (window, place, id, folder_gone) in &back.panes {
        let pin = pins.get(id.as_str()).cloned();
        require(pin.is_some(), "a recovered pane has gone")?;
        let offer = back.offers.iter().find(|offer| offer.at.id == *id);
        panes.push(Pane {
            pin: pin.unwrap_or_default(),
            window: *window,
            place: *place,
            folder_gone: *folder_gone,
            agent: offer.map(|offer| offer.agent),
            line: offer
                .map(|offer| offer.line)
                .filter(|line| !line.is_empty()),
            why: offer.map(|offer| offer.why),
        });
    }
    Ok(panes)
}
