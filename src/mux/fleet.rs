//! Combine explicit, user-exported snapshots. Never connect to a host.
//! Deserialize an allowlist so private notes cannot migrate into the digest.
use super::{inbox::clean, lifecycle, session_name};
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
};

#[derive(Deserialize)]
struct Snapshot {
    scope: Option<String>,
    captured_ms: u64,
    complete: bool,
    #[serde(default, rename = "filter", deserialize_with = "reject_filter")]
    _filter: (),
    working: usize,
    idle: usize,
    unknown: usize,
    items: Vec<Attention>,
}

fn reject_filter<'de, D: serde::Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(serde::de::Error::custom(
        "fleet cannot use a filtered inbox snapshot; export without --stale",
    ))
}

#[derive(Deserialize)]
struct Attention {
    session: String,
    id: String,
    state: String,
    task: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    stage: String,
    age_ms: Option<u64>,
    needs_review: Option<bool>,
    reason: Option<String>,
}

impl Attention {
    fn is_handoff(&self) -> bool {
        matches!(
            self.state.as_str(),
            "pending" | "assigning" | "expired" | "orphaned"
        )
    }
}
fn snapshot(file: &str) -> io::Result<Snapshot> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let meta = fs::symlink_metadata(file)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(io::Error::other(
            "expected a regular inbox file up to 4 MiB",
        ));
    }
    let data: Snapshot = serde_json::from_reader(fs::File::open(file)?.take(LIMIT))?;
    if data.captured_ms == 0
        || data.items.iter().any(|i| {
            !i.is_handoff()
                && !matches!(
                    i.state.as_str(),
                    "blocked" | "down" | "done" | "unsent input" | "turn failed"
                )
        })
    {
        return Err(io::Error::other("invalid inbox snapshot"));
    }
    Ok(data)
}
fn escape(value: &str) -> String {
    clean(value)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
const HEADER: &str = r#"<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>KOVAN · Inbox snapshots</title><style>
*{box-sizing:border-box}body{background:#0e1218;color:#f6f7fc;max-width:940px;margin:auto;padding:5vw 4vw;font:16px/1.5 system-ui;overflow-wrap:anywhere}
small,b{color:#ffcb6b}small{font:700 14px monospace;letter-spacing:.14em}h1,h2{letter-spacing:-.03em;line-height:1.2;margin:.4em 0}
section{border:1px solid #333f4f;border-radius:16px;padding:1.1em;margin:1.5em 0;background:#151c25}
p{color:#bcc9dc;margin:.3em 0}article{border-top:1px solid #354050;padding:.85em 0;margin-top:.8em}
b{font:700 14px monospace;text-transform:uppercase;margin-right:1em}strong{display:block;margin-top:.35em}
.blocked,.down{color:#ff9289}.done{color:#84e7b5}</style>
<body><small>KOVAN / OFFLINE</small><h1>Inbox snapshots</h1>"#;
pub(super) fn run(args: &[&str]) -> io::Result<()> {
    let html = args.last() == Some(&"--html");
    let files = args.strip_suffix(&["--html"]).unwrap_or(args);
    if !(1..=64).contains(&files.len()) {
        return Err(io::Error::other("fleet HOST=FILE... [--html]"));
    }
    let mut seen = HashSet::new();
    let mut out = io::stdout().lock();
    let now = lifecycle::now();
    let mut complete = true;
    if html {
        writeln!(
            out,
            "{HEADER}<p>Read-only · age at export · generated at {now} Unix ms</p>"
        )?;
    }
    for arg in files {
        let (host, path) = arg
            .split_once('=')
            .ok_or_else(|| io::Error::other("expected HOST=FILE"))?;
        session_name(host)?;
        if !seen.insert(host) {
            return Err(io::Error::other("duplicate host label"));
        }
        let s = snapshot(path)
            .map_err(|e| io::Error::other(format!("cannot read inbox for {host} ({e})")))?;
        complete &= s.complete;
        let age = match now.checked_sub(s.captured_ms) {
            Some(ms) => format!("{}s old at export", ms / 1000),
            None => "check clock".to_owned(),
        };
        let scope = match s.scope.as_deref() {
            Some("all") => "all",
            Some("session") => "session",
            _ => "unknown",
        };
        let summary = format!(
            "{}{} item{} · {} working · {} idle · {} unknown · {age} · scope={scope}",
            if s.complete { "" } else { "INCOMPLETE · " },
            s.items.len(),
            if s.items.len() == 1 { "" } else { "s" },
            s.working,
            s.idle,
            s.unknown
        );
        if html {
            writeln!(out, "<section><h2>{host}</h2><p>{summary}</p>")?;
        } else {
            writeln!(out, "{host} · {summary}")?;
        }
        for i in s.items {
            let label = if i.is_handoff() {
                let age_ms = i
                    .age_ms
                    .map_or_else(|| "unknown".to_owned(), |ms| ms.to_string());
                let needs_review = match i.needs_review {
                    Some(true) => "true",
                    Some(false) => "false",
                    None => "unknown",
                };
                let reason = match (i.state.as_str(), i.reason.as_deref()) {
                    ("orphaned", Some("session gone")) => " · session gone",
                    ("orphaned", Some("server gone")) => " · server gone",
                    _ => "",
                };
                format!(
                    "{} → {} · {} · age_ms={age_ms} · needs_review={needs_review}{reason}",
                    i.from, i.to, i.stage
                )
            } else {
                i.name
            };
            let address = clean(&format!("{}  {}  {label}", i.session, i.id));
            if html {
                writeln!(
                    out,
                    "<article><b class=\"{}\">{}</b>{}<strong>{}</strong></article>",
                    i.state,
                    i.state,
                    escape(&address),
                    escape(&i.task)
                )?;
            } else {
                writeln!(out, "  {:<8} {address}  {}", i.state, clean(&i.task))?;
            }
        }
        if html {
            writeln!(out, "</section>")?;
        }
    }
    if html {
        writeln!(out, "</body></html>")?;
    }
    if !complete {
        return Err(io::Error::other("one or more snapshots were incomplete"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn rejects_filtered_snapshots_even_when_complete() {
        let mut data = serde_json::json!({
            "captured_ms": 1, "complete": true, "items": [],
            "working": 0, "idle": 0, "unknown": 0
        });
        assert!(serde_json::from_value::<super::Snapshot>(data.clone()).is_ok());
        for filter in ["stale", "other"] {
            data["filter"] = filter.into();
            assert!(serde_json::from_value::<super::Snapshot>(data.clone())
                .is_err_and(|e| e.to_string().contains("filtered inbox")));
        }
    }

    #[test]
    fn headings_and_titles_are_plain_text() {
        assert_eq!(super::escape("one & <two>\x1b"), "one &amp; &lt;two&gt;�");
    }
}
