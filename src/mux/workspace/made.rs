//! On which computer a layout was kept, and in which of its runs. One home folder can serve two computers. The number of a
//! process says nothing about the other one, and a server that runs there is not gone because nobody has its number here.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

/// Two hashes, never the numbers of the system themselves.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct Made {
    computer: String,
    boot: String,
}

/// Why a kept layout is not offered.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Why {
    /// The number of its server is in use: it lives, or somebody else has the number now.
    Running,
    /// Kept on another computer that has the same home folder.
    Elsewhere,
    /// An older KOVAN kept it, or this system does not say which computer it is.
    Unknown,
    /// It cannot be read, or a recovery would refuse it.
    Unreadable,
}

/// None where the system does not say it. Nothing is proven then.
pub(super) fn here() -> Option<Made> {
    static HERE: OnceLock<Option<Made>> = OnceLock::new();
    HERE.get_or_init(|| {
        let id = computer().filter(|id| !id.is_empty())?;
        Some(Made {
            computer: format!("{:x}", Sha256::digest([b"kovan ".as_slice(), &id].concat())),
            boot: crate::mux::snapshot::views::boot().ok()?,
        })
    })
    .clone()
}

impl Made {
    /// Whether a server that was alive when this was written has ended. `running` is asked about its number, and only where
    /// that number means something: on the same computer, in the same run.
    pub(super) fn ended(&self, here: &Self, running: impl FnOnce() -> bool) -> Result<(), Why> {
        if self.computer != here.computer {
            Err(Why::Elsewhere)
        } else if self.boot == here.boot && running() {
            Err(Why::Running)
        } else {
            Ok(())
        }
    }
}

/// The number of the installation, and the room for process numbers: a container has its own.
#[cfg(not(target_os = "macos"))]
fn computer() -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let id = std::fs::read("/etc/machine-id").ok()?;
    let id = id.trim_ascii();
    let room = std::fs::read_link("/proc/self/ns/pid").ok()?;
    (!id.is_empty()).then(|| [id, b" ", room.as_os_str().as_bytes()].concat())
}

#[cfg(target_os = "macos")]
fn computer() -> Option<Vec<u8>> {
    let mut id = [0u8; 16];
    let wait = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    // SAFETY: the buffer has the 16 bytes that the call writes, and both live through it.
    let answer = unsafe { libc::gethostuuid(id.as_mut_ptr(), &raw const wait) };
    (answer == 0 && id != [0; 16]).then(|| id.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(computer: &str, boot: &str) -> Made {
        Made {
            computer: computer.into(),
            boot: boot.into(),
        }
    }

    #[test]
    fn this_computer_says_the_same_twice_and_no_number_of_the_system() {
        let first = here().unwrap();
        assert_eq!(Some(&first), here().as_ref());
        assert_eq!((first.computer.len(), first.boot.len()), (64, 64));
        #[cfg(target_os = "linux")]
        {
            let id = std::fs::read_to_string("/etc/machine-id").unwrap();
            assert!(!serde_json::to_string(&first).unwrap().contains(id.trim()));
        }
    }

    #[test]
    fn a_server_has_ended_only_where_it_can_be_known() {
        let here = made("a", "2");
        assert_eq!(made("a", "2").ended(&here, || false), Ok(()));
        assert_eq!(made("a", "2").ended(&here, || true), Err(Why::Running));
        // The computer has started again. Its small numbers are in use by others soon.
        assert_eq!(made("a", "1").ended(&here, || true), Ok(()));
        // The other computer of the same home: its numbers mean nothing here.
        for boot in ["2", "1"] {
            assert_eq!(made("b", boot).ended(&here, || false), Err(Why::Elsewhere));
        }
    }
}
