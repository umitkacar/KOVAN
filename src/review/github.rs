//! What GitHub is asked, through the gh of this computer. gh keeps the token: it is in no argument, no answer and no
//! message of ours. What goes out travels on standard input, so no title and no text stands in the list of processes.
use super::output;
use serde_json::Value;
use std::{io, process::Command};

pub(super) const JSON: &str = "application/vnd.github+json";
pub(super) const DIFF: &str = "application/vnd.github.diff";

/// One repository. Nothing in the surroundings names another one: GH_REPO and GH_HOST do not count here.
pub(super) struct Repo {
    host: Option<String>,
    /// `OWNER/REPO`, or gh's own word for the repository of this folder.
    name: String,
}

pub(super) struct Answer {
    pub code: u16,
    pub body: Vec<u8>,
}

impl Answer {
    pub(super) fn json(&self) -> io::Result<Value> {
        serde_json::from_slice(&self.body)
            .map_err(|_| io::Error::other("unexpected answer of GitHub"))
    }

    /// What was asked for, or one sentence. GitHub's own reason stands in its answer; it is cleaned and short.
    pub(super) fn good(self, what: &str) -> io::Result<Self> {
        if (200..300).contains(&self.code) {
            return Ok(self);
        }
        let said = self.json().unwrap_or_default();
        let reasons = [&said["errors"][0]["message"], &said["message"]];
        let reason = reasons.iter().find_map(|r| r.as_str()).unwrap_or_default();
        let reason: String = super::clean(reason).chars().take(200).collect();
        Err(io::Error::other(format!(
            "{what}: GitHub says {} {reason}",
            self.code
        )))
    }
}

fn gh() -> io::Result<Command> {
    let mut cmd = crate::tools::command("gh")?;
    cmd.env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_PAGER", "cat")
        .env_remove("GH_REPO")
        .env_remove("GH_HOST");
    Ok(cmd)
}

/// What `gh repo view` says about a repository: of this folder when none is named.
pub(super) fn describe(name: Option<&str>) -> io::Result<Value> {
    let failure = "no repository on GitHub found here; check gh, or name it with --repo OWNER/REPO";
    let mut cmd = gh()?;
    cmd.args(["repo", "view"]).args(name).args([
        "--json",
        "nameWithOwner,url,visibility,isFork,defaultBranchRef",
    ]);
    match output(&mut cmd, None, failure)? {
        (true, bytes) => serde_json::from_slice(&bytes).map_err(|_| io::Error::other(failure)),
        _ => Err(io::Error::other(failure)),
    }
}

impl Repo {
    /// The one that a person has named, or that of this folder.
    pub(super) fn named(name: Option<&str>) -> Self {
        Self {
            host: None,
            name: name.unwrap_or("{owner}/{repo}").to_owned(),
        }
    }

    pub(super) fn at(host: &str, name: &str) -> Self {
        Self {
            host: Some(host.to_owned()),
            name: name.to_owned(),
        }
    }

    pub(super) fn get(&self, rest: &str, accept: &str) -> io::Result<Answer> {
        self.ask(rest, accept, None)
    }

    pub(super) fn send(&self, rest: &str, body: &Value) -> io::Result<Answer> {
        self.ask(rest, JSON, Some(serde_json::to_vec(body)?))
    }

    fn ask(&self, rest: &str, accept: &str, body: Option<Vec<u8>>) -> io::Result<Answer> {
        let mut cmd = gh()?;
        cmd.args(["api", "--include", "-H", &format!("Accept: {accept}")]);
        if let Some(host) = &self.host {
            cmd.args(["--hostname", host]);
        }
        if body.is_some() {
            cmd.args(["--method", "POST", "--input", "-"]);
        }
        cmd.arg(format!("repos/{}/{rest}", self.name));
        // gh fails for each answer that is no success, and prints it all the same.
        let (_, bytes) = output(&mut cmd, body, NOTHING)?;
        answer(bytes).ok_or_else(|| io::Error::other(NOTHING))
    }
}

pub(super) const NOTHING: &str = "no answer from GitHub; check gh and the network";

/// `HTTP/2.0 200 OK`, the headers, an empty line, and the body.
fn answer(bytes: Vec<u8>) -> Option<Answer> {
    let first = bytes.split(|b| *b == b'\n').next()?;
    let first = std::str::from_utf8(first).ok()?;
    let code = first
        .strip_prefix("HTTP/")?
        .split_ascii_whitespace()
        .nth(1)?;
    let ends = |mark: &[u8]| {
        bytes
            .windows(mark.len())
            .position(|w| w == mark)
            .map(|at| at + mark.len())
    };
    let body = match (ends(b"\r\n\r\n"), ends(b"\n\n")) {
        (Some(a), Some(b)) => a.min(b),
        (a, b) => a.or(b)?,
    };
    Some(Answer {
        code: code.parse().ok()?,
        body: bytes[body..].to_vec(),
    })
}

/// A name as part of an address. A slash stays: branches have them.
pub(super) fn encoded(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_has_a_number_and_a_body() {
        let one = answer(
            b"HTTP/2.0 404 Not Found\r\nA: b\r\n\r\n{\"message\":\"no \\u001b[2J\"}".to_vec(),
        )
        .unwrap();
        assert_eq!((one.code, one.body.len()), (404, 26));
        let said = one.good("the branch").map(|_| ()).unwrap_err().to_string();
        assert_eq!(said, "the branch: GitHub says 404 no \u{fffd}[2J");
        let diff = answer(b"HTTP/1.1 200 OK\nA: b\n\ndiff\r\n\r\nmore".to_vec()).unwrap();
        assert_eq!((diff.code, &diff.body[..]), (200, &b"diff\r\n\r\nmore"[..]));
        for bad in [
            "",
            "gh: no network",
            "HTTP/2.0 200 OK\r\n",
            "HTTP/2.0 x\r\n\r\n",
        ] {
            assert!(answer(bad.into()).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_name_cannot_leave_its_place_in_an_address() {
        assert_eq!(encoded("feature/x-1.2_y"), "feature/x-1.2_y");
        assert_eq!(encoded("a?b#c%d&e f/ü"), "a%3Fb%23c%25d%26e%20f/%C3%BC");
    }
}
