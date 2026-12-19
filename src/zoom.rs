//! Native, per-window font size actions. Never send keys to the shell or alter a profile.
use std::{
    env, io,
    path::Path,
    process::{Command, Stdio},
    sync::OnceLock,
    time::Duration,
};
use wait_timeout::ChildExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Smaller,
    Reset,
    Larger,
}
// ASCII only: each glyph must be one cell wide on every terminal (issue #146).
pub const BUTTONS: &str = " [-] Reset  [+] ";
pub const WIDTH: usize = 16;
pub const HINT: &str = " Zoom Ctrl+ Ctrl- Ctrl+0";

fn local_service() -> Option<String> {
    let id = env::var("GNOME_TERMINAL_SERVICE").ok()?;
    if !cfg!(target_os = "linux")
        || env::var_os("SSH_CONNECTION").is_some()
        || !env::var("DISPLAY").is_ok_and(|v| v.starts_with(':'))
        || env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || !id.starts_with(':')
        || id.len() < 3
        || !id[1..].bytes().all(|c| c.is_ascii_digit() || c == b'.')
        || !["/usr/bin/gdbus", "/usr/bin/xdotool", "/usr/bin/xprop"]
            .iter()
            .all(|s| Path::new(s).is_file())
    {
        return None;
    }
    Some(id)
}
fn service() -> Option<&'static str> {
    static ID: OnceLock<Option<String>> = OnceLock::new();
    ID.get_or_init(local_service).as_deref()
}
pub fn available() -> bool {
    service().is_some()
}

pub fn button(x: usize) -> Option<Change> {
    match x {
        1..=3 => Some(Change::Smaller),
        5..=9 => Some(Change::Reset),
        12..=14 => Some(Change::Larger),
        _ => None,
    }
}
pub fn shortcut(c: char) -> Option<Change> {
    match c {
        '+' => Some(Change::Larger),
        '-' => Some(Change::Smaller),
        '=' => Some(Change::Reset),
        _ => None,
    }
}
fn query(tool: &str, args: &[&str]) -> io::Result<String> {
    let mut client = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    if client.wait_timeout(Duration::from_millis(1500))?.is_none() {
        let _ = client.kill();
        let _ = client.wait();
        return Err(io::Error::other(HINT));
    }
    let out = client.wait_with_output()?;
    if !out.status.success() {
        return Err(io::Error::other(HINT));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}
fn window_path<'a>(props: &'a str, expected: &str) -> Option<&'a str> {
    let property = |key: &str| {
        props.lines().find_map(|line| {
            let (name, val) = line.split_once(" = ")?;
            (name.split('(').next()? == key).then(|| val.trim_matches('"'))
        })
    };
    if property("_GTK_APPLICATION_ID")? != "org.gnome.Terminal"
        || property("_GTK_UNIQUE_BUS_NAME")? != expected
    {
        return None;
    }
    let path = property("_GTK_WINDOW_OBJECT_PATH")?;
    path.strip_prefix("/org/gnome/Terminal/window/")?
        .parse::<u32>()
        .ok()?;
    Some(path)
}
fn focus() -> io::Result<String> {
    let win = query("/usr/bin/xdotool", &["getwindowfocus"])?;
    if !win.parse::<u64>().is_ok_and(|n| n > 0) {
        return Err(io::Error::other(HINT));
    }
    Ok(win)
}
pub fn apply(change: Change) -> io::Result<()> {
    apply_to(change, &focus()?)
}

// Only after a user clicks Fit. Stay in the original local window. Each
// native zoom step must produce a larger grid before another is attempted.
pub fn fit(
    width: u16,
    height: u16,
    dimensions: impl Fn() -> io::Result<(u16, u16)>,
) -> io::Result<u16> {
    let window = focus()?;
    let mut size = dimensions()?;
    for _ in 0..4 {
        if size.0 >= width && size.1 >= height {
            return Ok(size.0);
        }
        apply_to(Change::Smaller, &window)?;
        let before = size;
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(40));
            size = dimensions()?;
            if size.0 > before.0 || size.1 > before.1 {
                break;
            }
        }
        if size == before {
            break;
        }
    }
    if size.0 >= width && size.1 >= height {
        Ok(size.0)
    } else {
        Err(io::Error::other("Widen window or zoom out"))
    }
}

fn apply_to(change: Change, win: &str) -> io::Result<()> {
    let dest = service().ok_or_else(|| io::Error::other(HINT))?;
    let props = query(
        "/usr/bin/xprop",
        &[
            "-id",
            win,
            "_GTK_APPLICATION_ID",
            "_GTK_UNIQUE_BUS_NAME",
            "_GTK_WINDOW_OBJECT_PATH",
        ],
    )?;
    let path = window_path(&props, dest).ok_or_else(|| io::Error::other(HINT))?;
    let action = match change {
        Change::Smaller => "zoom-out",
        Change::Reset => "zoom-normal",
        Change::Larger => "zoom-in",
    };
    if focus()? != win {
        return Err(io::Error::other(HINT));
    }
    query(
        "/usr/bin/gdbus",
        &[
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            dest,
            "--object-path",
            path,
            "--method",
            "org.gtk.Actions.Activate",
            action,
            "[]",
            "{}",
        ],
    )?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_hit_regions() {
        assert_eq!(BUTTONS.chars().count(), WIDTH);
        for (idx, c) in BUTTONS.chars().enumerate() {
            assert_eq!(button(idx).is_some(), c != ' ')
        }
        assert_eq!(button(2), Some(Change::Smaller));
        assert_eq!(button(9), Some(Change::Reset));
        assert_eq!(button(13), Some(Change::Larger));
        assert_eq!(button(16), None);
    }
    #[test]
    fn buttons_are_ascii_so_every_terminal_draws_sixteen_cells() {
        // Issue #146: U+2212 has ambiguous width. A terminal that draws it two
        // cells wide pushes the end of the controls past the rail edge.
        assert!(BUTTONS.is_ascii());
        assert_eq!(BUTTONS.len(), WIDTH);
    }
    #[test]
    fn gnome_window_must_belong_to_the_same_service() {
        let props="_GTK_APPLICATION_ID(UTF8_STRING) = \"org.gnome.Terminal\"\n_GTK_UNIQUE_BUS_NAME(UTF8_STRING) = \":1.99\"\n_GTK_WINDOW_OBJECT_PATH(UTF8_STRING) = \"/org/gnome/Terminal/window/42\"";
        assert_eq!(
            window_path(props, ":1.99"),
            Some("/org/gnome/Terminal/window/42")
        );
        assert!(window_path(props, ":1.12").is_none());
        assert!(window_path(
            &props.replace("Terminal/window", "Terminal/screen"),
            ":1.99"
        )
        .is_none());
        assert!(window_path(&props.replace("org.gnome.Terminal", "other"), ":1.99").is_none());
    }
}
