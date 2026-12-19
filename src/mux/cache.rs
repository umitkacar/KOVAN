//! Reuse only a classification, never screen text. The worker owns the cache.
use super::{Entry, Mux};
use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};

type ResultPair = (String, String);
#[derive(Eq, PartialEq, Hash)]
struct Key {
    socket: Vec<String>,
    session: String,
    window: String,
    pane: String,
    pid: u32,
    agent: String,
}
struct Value {
    token: String,
    title: String,
    progress: String,
    at: Instant,
    pair: ResultPair,
}
thread_local! {
    static CACHE:RefCell<HashMap<Key,Value>>=RefCell::new(HashMap::new());
}

pub(super) fn detect(
    mux: &Mux,
    row: &Entry<'_>,
    agent: &str,
    read: impl FnOnce() -> Option<String>,
) -> ResultPair {
    let key = Key {
        socket: mux.socket.clone(),
        session: row.session.into(),
        window: row.window.into(),
        pane: row.id.into(),
        pid: row.pid,
        agent: agent.into(),
    };
    // Compare what the classifier is given, not tmux's raw text: the percent of an
    // indeterminate bar, or of a hidden one, changes nothing in the reading.
    let progress = crate::detect::osc_progress(row.progress);
    let valid = row.pid != 0
        && row
            .generation
            .split_once(':')
            .is_some_and(|(n, _)| n.parse::<u64>().is_ok());
    if valid {
        let hit = CACHE.with(|cache| {
            let cache = cache.borrow();
            cache
                .get(&key)
                .filter(|v| {
                    v.at.elapsed() < Duration::from_millis(800)
                        && v.token == row.generation
                        && v.title == row.title
                        && v.progress == progress
                })
                .map(|v| v.pair.clone())
        });
        if let Some(pair) = hit {
            return pair;
        }
    }
    let Some(screen) = read() else {
        CACHE.with(|cache| cache.borrow_mut().remove(&key));
        return ("unknown".into(), "snapshot unavailable".into());
    };
    let pair = crate::detect::classify_with_progress(agent, &screen, row.title, &progress);
    if valid {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.len() >= 512 {
                cache.clear();
            }
            cache.insert(
                key,
                Value {
                    token: row.generation.into(),
                    title: row.title.into(),
                    progress,
                    at: Instant::now(),
                    pair: pair.clone(),
                },
            );
        });
    }
    pair
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_output_hits_cache_and_title_output_and_pid_invalidate() {
        let mux = Mux {
            socket: vec![],
            anchor: None,
        };
        let mut e = Entry {
            session_name: "test",
            socket_path: "test",
            session: "$1",
            window: "@1",
            id: "%1",
            pid: 3,
            active: true,
            dead: false,
            in_mode: false,
            index: "1",
            window_name: "work",
            unique_window_name: true,
            command: "codex",
            label: "",
            title: "Action Required",
            report: "",
            sample: false,
            task: "",
            lane: "",
            progress: "hidden:0",
            generation: "1:84:30",
        };
        assert_eq!(
            detect(&mux, &e, "codex", || Some(String::new())).0,
            "blocked"
        );
        assert_eq!(
            detect(&mux, &e, "codex", || panic!(
                "unchanged output was read again"
            ))
            .0,
            "blocked"
        );
        e.title = "⠋ working";
        assert_eq!(
            detect(&mux, &e, "codex", || Some(String::new())).0,
            "working"
        );
        e.generation = "2:84:30";
        assert_eq!(detect(&mux, &e, "codex", || None).0, "unknown");
        let _ = detect(&mux, &e, "codex", || Some(String::new()));
        e.pid = 4;
        assert_eq!(detect(&mux, &e, "codex", || None).0, "unknown");
        e.generation = ":84:30";
        let _ = detect(&mux, &e, "codex", || Some(String::new()));
        assert_eq!(detect(&mux, &e, "codex", || None).0, "unknown");
    }

    #[test]
    fn a_changed_progress_bar_invalidates_the_cached_reading() {
        let mux = Mux {
            socket: vec![],
            anchor: None,
        };
        let raw = |bar: &str| {
            format!("$1 @1 %7 9 1:84:30 1 1 0 0 0 1 work kiro - 0 0 - - - - host test test {bar}")
                .split(' ')
                .map(|field| if field == "-" { "" } else { field })
                .collect::<Vec<_>>()
                .join("\x1f")
        };
        let read = |bar: &str, screen: Option<&str>| {
            let raw = raw(bar);
            let entry = crate::mux::parse_inventory(&raw).unwrap().remove(0);
            detect(&mux, &entry, "kiro", || screen.map(str::to_owned))
        };
        assert_eq!(read("hidden:0", Some("")).0, "unknown");
        // Same output generation and title: only the bar changed.
        assert_eq!(
            read("indeterminate:0", Some("")),
            ("working".into(), "osc_progress_working".into())
        );
        assert_eq!(read("indeterminate:0", None).0, "working");
        // The cache holds the normalized payload. A raw value that maps to the same
        // payload is not a change: no recapture, and a failed capture cannot be reached.
        assert_eq!(
            read("indeterminate:40", None),
            ("working".into(), "osc_progress_working".into())
        );
        let quiet = read("hidden:0", Some(""));
        assert_eq!(quiet, ("unknown".into(), "no_match".into()));
        // Each of these maps to the empty payload: a cache hit returns the stored
        // reading. A miss would report the failed capture as "snapshot unavailable".
        for bar in ["hidden:40", "normal:101", ":"] {
            assert_eq!(read(bar, None), quiet, "{bar}");
            assert_ne!(read(bar, None).1, "snapshot unavailable", "{bar}");
        }
        // A different payload is a change and needs a fresh capture.
        assert_eq!(read("indeterminate:0", None).1, "snapshot unavailable");
    }
}
