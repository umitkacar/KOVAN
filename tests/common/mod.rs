//! Shared test-root teardown for the integration tests (#78).
#![allow(dead_code)] // each test crate uses only part of this module

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs, io, thread, time::Duration};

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

/// libtest hides the output of a passing test, so a skipped run and a real
/// pass look the same in a log. Set `KOVAN_TEST_STRICT=1` where the result is
/// used as evidence: a missing prerequisite then fails the test (#139 D2, #140 defect 5).
pub const STRICT: &str = "KOVAN_TEST_STRICT";

pub fn strict(flag: Option<std::ffi::OsString>) -> bool {
    flag.is_some_and(|value| !value.is_empty() && value != "0")
}

/// Say why a test did not run; under `KOVAN_TEST_STRICT` refuse instead.
pub fn skip(why: &str) {
    assert!(
        !strict(env::var_os(STRICT)),
        "{STRICT} is set and this test cannot run: {why}"
    );
    eprintln!("SKIP {why}");
}

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

/// A number no other call in this test process returns. Parallel tests can read the same clock value (macOS gives
/// microseconds), so a temp-dir name built from the pid and the clock alone can collide; append this to it.
pub fn next_id() -> u64 {
    NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
}
