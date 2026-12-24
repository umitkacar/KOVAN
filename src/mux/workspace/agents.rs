//! Which agent sat in which pane, in a small file beside a layout checkpoint, and the offer to get it back after a recovery.
//! Two words can come out of the file, `claude` and `codex`. No session number, no command line and no text of a conversation
//! goes in. The file names the bytes of the layout that it belongs to. When it is missing, unreadable or of another save, a
//! recovery is what it is without it: a comfort never costs a layout.
use super::made::Made;
use crate::detect;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

const LIMIT: u64 = 256 * 1024;

/// An agent in the pane at `pane` of the window with this index. Sidebars do not count.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(super) struct Seat {
    pub window: u32,
    pub pane: usize,
    pub agent: String,
    /// No other pane of the whole server had an agent of this kind in this folder.
    pub alone: bool,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Sheet {
    layout: String,
    agents: Vec<Seat>,
    /// Where an automatic save was made. A KOVAN of before does not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    made: Option<Made>,
    /// The session as it is called. The name of the file holds a long one only cut, with a number behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    /// What was said of the layout that stands there while a new one is written. An automatic save writes this file first: a
    /// server that ends between the two leaves the old layout with its own words, and never one that nobody can place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<Box<Sheet>>,
}

/// Where a recovered pane is now, and the folder that it had when it was saved.
pub(super) struct Place {
    pub id: String,
    pub window: String,
    pub folder: String,
    pub gone: bool,
}

/// The agent of a pane, found as `kovan list` finds it, when an offer can be made for it. A label stays on the pane when its
/// agent has ended: where a shell or a pager stands now and no agent is found behind it, nobody sits.
pub(super) fn kind(tag: &str, command: &str, pid: &str) -> Option<&'static str> {
    let found = detect::canonical_agent(command)
        .or_else(|| detect::launcher::identify(pid.parse().unwrap_or(0), command));
    detect::canonical_agent(tag)
        .filter(|_| found.is_some() || !detect::terminal_command(command))
        .or(found)
        .and_then(known)
}

fn known(agent: &str) -> Option<&'static str> {
    ["claude", "codex"].into_iter().find(|name| *name == agent)
}

pub(super) fn beside(checkpoint: &Path) -> PathBuf {
    checkpoint.with_extension("agents")
}

/// Remove a checkpoint together with the file beside it.
pub(super) fn forget(checkpoint: &Path) -> io::Result<()> {
    let _ = fs::remove_file(beside(checkpoint));
    fs::remove_file(checkpoint)
}

fn mark(layout: &[u8]) -> String {
    format!("{:x}", Sha256::digest(layout))
}

/// Keep the file beside `checkpoint` equal to `seats` and `made`. With neither of them there is no file. `layout` stands at
/// `checkpoint` already, or comes next.
pub(super) fn write(
    checkpoint: &Path,
    layout: &[u8],
    seats: Vec<Seat>,
    made: Option<Made>,
    session: Option<&str>,
) -> io::Result<()> {
    let place = beside(checkpoint);
    if seats.is_empty() && made.is_none() {
        return match fs::remove_file(&place) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let mut sheet = Sheet {
        layout: mark(layout),
        agents: seats,
        made,
        session: session.map(str::to_owned),
        before: None,
    };
    if let Some(mut now) = open(&place) {
        let before = now.before.take();
        if now == sheet {
            return Ok(());
        }
        let there = fs::read(checkpoint).map(|bytes| mark(&bytes)).ok();
        sheet.before = [Some(Box::new(now)), before]
            .into_iter()
            .flatten()
            .find(|old| Some(&old.layout) == there.as_ref() && old.layout != sheet.layout);
    }
    let mut data = serde_json::to_vec(&sheet)?;
    if data.len() as u64 > LIMIT {
        sheet.before = None;
        data = serde_json::to_vec(&sheet)?;
    }
    let tmp = checkpoint.with_extension(format!("agents.{}.tmp", std::process::id()));
    let written = (|| {
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        output.write_all(&data)?;
        output.sync_all()?;
        fs::rename(&tmp, &place)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// The agents that belong to exactly this layout, or none.
pub(super) fn read(checkpoint: &Path, layout: &[u8]) -> Vec<Seat> {
    sheet(checkpoint, layout).map_or(vec![], |sheet| sheet.agents)
}

/// Where exactly this layout was kept, when it says so.
pub(super) fn made(checkpoint: &Path, layout: &[u8]) -> Option<Made> {
    sheet(checkpoint, layout)?.made
}

/// What the session of exactly this layout is called, when the file says so.
pub(super) fn session(checkpoint: &Path, layout: &[u8]) -> Option<String> {
    sheet(checkpoint, layout)?.session
}

fn sheet(checkpoint: &Path, layout: &[u8]) -> Option<Sheet> {
    let mut sheet = open(&beside(checkpoint))?;
    let before = sheet.before.take().map(|before| *before);
    let mark = mark(layout);
    [Some(sheet), before]
        .into_iter()
        .flatten()
        .find(|sheet| sheet.layout == mark)
}

fn open(place: &Path) -> Option<Sheet> {
    let private = fs::symlink_metadata(place).is_ok_and(|meta| {
        meta.is_file() && meta.len() <= LIMIT && meta.permissions().mode() & 0o077 == 0
    });
    if !private {
        return None;
    }
    serde_json::from_slice(&fs::read(place).ok()?).ok()
}

const LAST: &str = "the last conversation in this folder";
const MANY: &str = "more than one sat in this folder, choose from its list";

/// Where an agent sat, and the fixed line that gets a conversation back in that pane. The line never holds a folder or a name:
/// it is typed in a pane that is in the folder already. It is empty where there is none.
pub(super) struct Offer {
    pub at: Place,
    pub agent: &'static str,
    pub line: &'static str,
    pub why: &'static str,
}

impl std::fmt::Display for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self {
            at,
            agent,
            line,
            why,
        } = self;
        let head = format!("{}  {}  {}", at.id, at.window, at.folder);
        let head = crate::mux::clean(&head);
        if line.is_empty() {
            write!(f, "  {head}\n      {agent} {why}")
        } else {
            write!(f, "  {head}\n      {line:<20} {why}")
        }
    }
}

/// The seats that count: one for each pane, and only the agents that KOVAN knows.
pub(super) fn known_seats(seats: &[Seat]) -> impl Iterator<Item = (&Seat, &'static str)> {
    let mut seen = HashSet::new();
    seats
        .iter()
        .filter(move |seat| seen.insert((seat.window, seat.pane)))
        .filter_map(|seat| Some((seat, known(&seat.agent)?)))
}

/// One entry for each agent that has a place.
pub(super) fn offers(seats: &[Seat], place: impl Fn(u32, usize) -> Option<Place>) -> Vec<Offer> {
    known_seats(seats)
        .filter_map(|(seat, agent)| {
            let at = place(seat.window, seat.pane)?;
            let (line, why) = if at.gone {
                (
                    "",
                    "sat here. This pane is not in its folder, and its conversations belong to that folder",
                )
            } else {
                match (agent, seat.alone) {
                    ("claude", true) => ("claude --continue", LAST),
                    ("claude", false) => ("claude --resume", MANY),
                    (_, true) => ("codex resume --last", LAST),
                    (_, false) => ("codex resume", MANY),
                }
            };
            Some(Offer {
                at,
                agent,
                line,
                why,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(window: u32, pane: usize, agent: &str) -> Seat {
        Seat {
            window,
            pane,
            agent: agent.into(),
            alone: true,
        }
    }
    fn one_of_many(agent: &str) -> Seat {
        Seat {
            alone: false,
            ..seat(0, 0, agent)
        }
    }
    fn at(folder: &str) -> Option<Place> {
        Some(Place {
            id: "%1".into(),
            window: "0:work".into(),
            folder: folder.into(),
            gone: folder.starts_with("/gone"),
        })
    }

    #[test]
    fn each_agent_gets_its_own_fixed_line() {
        for (seat, folder, line) in [
            (seat(0, 0, "claude"), "/a", "claude --continue    the last "),
            (
                one_of_many("claude"),
                "/a",
                "claude --resume      more than one ",
            ),
            (seat(0, 0, "codex"), "/a", "codex resume --last  the last "),
            (
                one_of_many("codex"),
                "/a",
                "codex resume         more than one ",
            ),
            (
                seat(0, 0, "claude"),
                "/gone/x",
                "claude sat here. This pane is not in its folder",
            ),
            (
                one_of_many("codex"),
                "/gone/x",
                "codex sat here. This pane is not in its folder",
            ),
        ] {
            let rows = offers(&[seat], |_, _| at(folder));
            let row = rows[0].to_string();
            let row = row.lines().nth(1).unwrap().trim();
            assert!(row.starts_with(line), "{row:?}");
        }
    }

    #[test]
    fn a_label_alone_is_no_agent_when_a_shell_stands_there() {
        for (tag, command, agent) in [
            ("claude", "node", Some("claude")),
            ("claude", "claude", Some("claude")),
            ("", "codex", Some("codex")),
            ("claude", "bash", None),
            ("codex", "-zsh", None),
            ("claude", "less", None),
            ("pi", "node", None),
            ("", "node", None),
        ] {
            assert_eq!(kind(tag, command, ""), agent, "{tag:?} {command:?}");
        }
    }

    #[test]
    fn only_two_words_come_out_and_every_text_is_cleaned() {
        for odd in [
            "",
            "Claude",
            "claude ",
            "claude; touch x",
            "pi",
            "codex\u{1b}[2J",
        ] {
            assert!(
                offers(&[seat(0, 0, odd)], |_, _| at("/a")).is_empty(),
                "{odd:?}"
            );
        }
        // A pane that is not there, and one that is named twice.
        assert!(offers(&[seat(9, 9, "claude")], |_, _| None).is_empty());
        let twice = offers(&[seat(0, 0, "claude"), seat(0, 0, "codex")], |_, _| {
            at("/a")
        });
        assert_eq!(twice.len(), 1);
        let folder = "/a $(touch x)\u{1b}[2J\u{202e}\n;rm";
        let [row] = &offers(&[seat(0, 0, "claude")], |_, _| at(folder))[..] else {
            panic!()
        };
        let row = row.to_string();
        assert_eq!(row.lines().count(), 2, "{row:?}");
        assert!(!row.contains(['\u{1b}', '\u{202e}']), "{row:?}");
        assert!(!row.lines().nth(1).unwrap().contains("touch"), "{row:?}");
    }

    #[test]
    fn a_server_that_ends_between_the_two_files_leaves_a_layout_with_its_own_words() {
        let dir = std::env::temp_dir().join(format!("kovan-between-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let checkpoint = dir.join("workspace-v1-a.json");
        let here = super::super::made::here;
        let keep = |layout: &[u8], agent: &str| {
            let seats = vec![seat(0, 0, agent)];
            write(&checkpoint, layout, seats, here(), Some("a")).unwrap();
        };
        let says = |layout: &[u8], agent: &str| {
            assert_eq!(read(&checkpoint, layout), [seat(0, 0, agent)]);
            assert_eq!(made(&checkpoint, layout), here());
            assert_eq!(session(&checkpoint, layout).as_deref(), Some("a"));
        };
        keep(b"one", "claude");
        fs::write(&checkpoint, b"one").unwrap();
        // The second save has begun. Its layout is not there yet, and after that it is.
        keep(b"two", "codex");
        says(b"one", "claude");
        says(b"two", "codex");
        // That one never came. The next save is of a third layout, and what stands there still keeps its words.
        keep(b"three", "codex");
        says(b"one", "claude");
        says(b"three", "codex");
        assert!(read(&checkpoint, b"two").is_empty());
        // It stands. Another agent in the same layout needs no word about an older one.
        fs::write(&checkpoint, b"three").unwrap();
        keep(b"three", "claude");
        says(b"three", "claude");
        assert!(read(&checkpoint, b"one").is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_of_another_save_or_with_open_rights_is_no_file() {
        let dir = std::env::temp_dir().join(format!("kovan-agents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let checkpoint = dir.join("workspace-v1-a.json");
        fs::write(&checkpoint, b"one").unwrap();
        write(&checkpoint, b"one", vec![seat(2, 1, "codex")], None, None).unwrap();
        let place = beside(&checkpoint);
        assert_eq!(
            fs::metadata(&place).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(read(&checkpoint, b"one"), [seat(2, 1, "codex")]);
        assert!(read(&checkpoint, b"two").is_empty());
        fs::set_permissions(&place, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read(&checkpoint, b"one").is_empty());
        fs::set_permissions(&place, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&place, b"{\"layout\":").unwrap();
        assert!(read(&checkpoint, b"one").is_empty());
        // The last agent has left: no file, and that is no error the second time either.
        write(&checkpoint, b"one", vec![], None, None).unwrap();
        write(&checkpoint, b"one", vec![], None, None).unwrap();
        assert!(!place.exists());
        // An automatic save says where it was made, also without an agent. One of an older KOVAN does not.
        write(
            &checkpoint,
            b"one",
            vec![],
            super::super::made::here(),
            Some("one"),
        )
        .unwrap();
        assert_eq!(made(&checkpoint, b"one"), super::super::made::here());
        assert!(made(&checkpoint, b"two").is_none() && read(&checkpoint, b"one").is_empty());
        let old = format!("{{\"layout\":\"{}\",\"agents\":[]}}", mark(b"one"));
        fs::write(&place, old).unwrap();
        assert!(made(&checkpoint, b"one").is_none());
        write(&checkpoint, b"one", vec![seat(0, 0, "claude")], None, None).unwrap();
        forget(&checkpoint).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
