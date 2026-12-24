//! Which agent sat in which pane, in a small file beside a layout checkpoint, and the offer to get it back after a recovery.
//! Two words can come out of the file, `claude` and `codex`. No session number, no command line and no text of a conversation
//! goes in. The file names the bytes of the layout that it belongs to. When it is missing, unreadable or of another save, a
//! recovery is what it is without it: a comfort never costs a layout.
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
}

#[derive(Serialize, Deserialize)]
struct Sheet {
    layout: String,
    agents: Vec<Seat>,
}

/// Where a recovered pane is now, and the folder that it had when it was saved.
pub(super) struct Place {
    pub id: String,
    pub window: String,
    pub folder: String,
    pub gone: bool,
}

/// The agent of a pane, found as `kovan list` finds it, when an offer can be made for it.
pub(super) fn kind(tag: &str, command: &str, pid: &str) -> Option<&'static str> {
    detect::canonical_agent(tag)
        .or_else(|| detect::canonical_agent(command))
        .or_else(|| detect::launcher::identify(pid.parse().unwrap_or(0), command))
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

/// Keep the file beside `checkpoint` equal to `seats`. Without an agent there is no file.
pub(super) fn write(checkpoint: &Path, layout: &[u8], seats: Vec<Seat>) -> io::Result<()> {
    let place = beside(checkpoint);
    if seats.is_empty() {
        return match fs::remove_file(&place) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let data = serde_json::to_vec(&Sheet {
        layout: mark(layout),
        agents: seats,
    })?;
    if fs::symlink_metadata(&place).is_ok_and(|meta| meta.is_file())
        && fs::read(&place).is_ok_and(|bytes| bytes == data)
    {
        return Ok(());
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
    let place = beside(checkpoint);
    let private = fs::symlink_metadata(&place).is_ok_and(|meta| {
        meta.is_file() && meta.len() <= LIMIT && meta.permissions().mode() & 0o077 == 0
    });
    if !private {
        return vec![];
    }
    fs::read(&place)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Sheet>(&bytes).ok())
        .filter(|sheet| sheet.layout == mark(layout))
        .map_or(vec![], |sheet| sheet.agents)
}

/// One entry for each agent: where it sat, and the fixed line that gets a conversation back in that pane. The line never holds
/// a folder or a name: it is typed in a pane that is in the folder already.
pub(super) fn offers(seats: &[Seat], place: impl Fn(u32, usize) -> Option<Place>) -> Vec<String> {
    let mut seen = HashSet::new();
    let here: Vec<_> = seats
        .iter()
        .filter(|seat| seen.insert((seat.window, seat.pane)))
        .filter_map(|seat| Some((known(&seat.agent)?, place(seat.window, seat.pane)?)))
        .collect();
    here.iter()
        .map(|(agent, at)| {
            let same = |other: &&(&str, Place)| other.0 == *agent && other.1.folder == at.folder;
            let (line, why) = if at.gone {
                (
                    "",
                    "sat here. Its folder is gone, and its conversations belong to that folder",
                )
            } else {
                match (*agent, here.iter().filter(same).count()) {
                    ("claude", 1) => ("claude --continue", "the last conversation in this folder"),
                    ("claude", _) => (
                        "claude --resume",
                        "more than one sat in this folder, choose from its list",
                    ),
                    (_, 1) => (
                        "codex resume --last",
                        "the last conversation in this folder",
                    ),
                    _ => (
                        "codex resume",
                        "more than one sat in this folder, choose from its list",
                    ),
                }
            };
            let head = format!("{}  {}  {}", at.id, at.window, at.folder);
            let head = crate::mux::clean(&head);
            if line.is_empty() {
                format!("  {head}\n      {agent} {why}")
            } else {
                format!("  {head}\n      {line:<20} {why}")
            }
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
        let folders = ["/api", "/api", "/infra", "/gone/x", "/infra"];
        let seats = [
            seat(0, 0, "claude"),
            seat(0, 1, "claude"),
            seat(0, 2, "codex"),
            seat(0, 3, "claude"),
            seat(0, 4, "claude"),
        ];
        let rows = offers(&seats, |_, pane| at(folders[pane]));
        let line = |n: usize| rows[n].lines().nth(1).unwrap().trim().to_owned();
        assert!(line(0).starts_with("claude --resume ") && line(1) == line(0));
        assert!(line(2).starts_with("codex resume --last "));
        assert!(line(3).starts_with("claude sat here. Its folder is gone"));
        // Another kind in the same folder is no twin.
        assert!(line(4).starts_with("claude --continue "));
        let two = offers(&[seat(1, 0, "codex"), seat(2, 0, "codex")], |_, _| at("/a"));
        assert!(
            two.iter().all(|row| row.contains("\n      codex resume  ")),
            "{two:?}"
        );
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
        assert_eq!(row.lines().count(), 2, "{row:?}");
        assert!(!row.contains(['\u{1b}', '\u{202e}']), "{row:?}");
        assert!(!row.lines().nth(1).unwrap().contains("touch"), "{row:?}");
    }

    #[test]
    fn a_file_of_another_save_or_with_open_rights_is_no_file() {
        let dir = std::env::temp_dir().join(format!("kovan-agents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let checkpoint = dir.join("workspace-v1-a.json");
        fs::write(&checkpoint, b"one").unwrap();
        write(&checkpoint, b"one", vec![seat(2, 1, "codex")]).unwrap();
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
        write(&checkpoint, b"one", vec![]).unwrap();
        write(&checkpoint, b"one", vec![]).unwrap();
        assert!(!place.exists());
        write(&checkpoint, b"one", vec![seat(0, 0, "claude")]).unwrap();
        forget(&checkpoint).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
