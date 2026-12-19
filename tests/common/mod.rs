//! Shared test-root teardown for the integration tests (#78).
#![allow(dead_code)] // each test crate uses only part of this module

use std::path::{Path, PathBuf};
use std::{fs, io, thread, time::Duration};

/// Remove a root the test itself created. Retried briefly, because pane processes that got SIGHUP may still be writing
/// under it. If the root is still there and the test is not already failing, this panics, so a teardown that stops
/// working fails the suite instead of leaving folders behind unnoticed.
pub fn remove_root(root: &Path) {
    let mut last = None;
    for _ in 0..5 {
        match fs::remove_dir_all(root) {
            Ok(()) => return,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) => last = Some(e),
        }
        thread::sleep(Duration::from_millis(50));
    }
    if !thread::panicking() {
        panic!("test root {} was not removed: {last:?}", root.display());
    }
}

/// A root removed (and checked) when dropped.
pub struct Root(pub PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        remove_root(&self.0);
    }
}
