//! Optional integrations. No host discovery and no automatic connections.
use std::io;

pub(crate) fn host_name(host: &str) -> bool {
    if host.len() > 254 {
        return false;
    }
    let mut parts = host.split('@');
    let (Some(first), second, None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    [Some(first), second].into_iter().flatten().all(|s| {
        s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    })
}

pub fn remote(host: &str, name: &str, preview: bool) -> io::Result<()> {
    if !host_name(host) {
        return Err(io::Error::other(
            "expected a configured SSH host alias or user@hostname",
        ));
    }
    super::mux::session_name(name)?;
    let args = ["-t", "--", host, "kovan", "start", name];
    if preview {
        println!("ssh {}", args.join(" "));
        return Ok(());
    }
    let status = crate::tools::command("ssh")?.args(args).status()?;
    if !status.success() {
        return Err(io::Error::other(
            "remote session failed; check the host alias and remote KOVAN installation",
        ));
    }
    Ok(())
}

pub fn browse(url: Option<&str>) -> io::Result<()> {
    if !cfg!(target_os = "linux") {
        return Err(io::Error::other(
            "the optional WebKit companion is available on Linux",
        ));
    }
    let status = crate::tools::command("python3")?
        .args(["-I", "-B", "-c", include_str!("browser.py")])
        .args(url)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(
            "the web companion needs Python 3, GTK 3 and WebKit2GTK 4.1 on a graphical desktop",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_an_explicit_destination() {
        for ok in ["test-host", "user@build.one", "dev_box", "127.0.0.1"] {
            assert!(host_name(ok));
        }
        for bad in ["", "@host", "-config", "name@", "a@b@c", "a b", "x/y", "ü"] {
            assert!(!host_name(bad));
        }
    }
}
