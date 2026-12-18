#![cfg(unix)]

use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command};

#[test]
fn rejects_non_utf8_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_kovan"))
        .arg("--version")
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        output.stderr.as_slice(),
        b"kovan: arguments must be UTF-8\n"
    );
}
