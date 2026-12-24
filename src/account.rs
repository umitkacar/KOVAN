//! The home that the computer names for this account. A project can set HOME for whoever works in it.
use std::{
    ffi::{CStr, OsStr},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

pub(crate) fn home() -> Option<PathBuf> {
    // Only a debug build knows a word for the tests.
    if cfg!(debug_assertions) {
        if let Some(home) = std::env::var_os(concat!("KOVAN_TEST", "_HOME")) {
            return Some(home.into());
        }
    }
    home_of(rustix::process::geteuid().as_raw())
}

fn home_of(uid: u32) -> Option<PathBuf> {
    let mut buffer = vec![0u8; 1024];
    loop {
        // SAFETY: the record holds only numbers and pointers; all zeros is a value of it.
        let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
        let mut found = std::ptr::null_mut();
        // SAFETY: every pointer is valid for the call, and the length is that of the buffer.
        let code = unsafe {
            libc::getpwuid_r(
                uid,
                &raw mut entry,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &raw mut found,
            )
        };
        if code == libc::ERANGE && buffer.len() < 1 << 20 {
            buffer = vec![0u8; buffer.len() * 4];
            continue;
        }
        if code != 0 || found.is_null() || entry.pw_dir.is_null() {
            return None;
        }
        // SAFETY: the call has succeeded, so pw_dir is a string with an end inside the buffer, which still lives.
        let bytes = unsafe { CStr::from_ptr(entry.pw_dir) }.to_bytes();
        let home = PathBuf::from(OsStr::from_bytes(bytes));
        return (home.is_absolute() && home != Path::new("/")).then_some(home);
    }
}
