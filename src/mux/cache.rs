//! Reuse only a classification, never screen text. The worker owns the cache.
use super::{Entry, Mux, ReadStatus};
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
) -> (String, String, ReadStatus) {
    let key = Key {
        socket: mux.socket.clone(),
        session: row.session.into(),
        window: row.window.into(),
        pane: row.id.into(),
        pid: row.pid,
        agent: agent.into(),
    };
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
                })
                .map(|v| v.pair.clone())
        });
        if let Some((state, detail)) = hit {
            return (state, detail, ReadStatus::Ok);
        }
    }
    let Some(screen) = read() else {
        CACHE.with(|cache| cache.borrow_mut().remove(&key));
        // The status carries the failure. The detail is display text only (#65).
        return (
            "unknown".into(),
            "snapshot unavailable".into(),
            ReadStatus::Unavailable,
        );
    };
    let pair = crate::detect::classify(agent, &screen, row.title);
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
                    at: Instant::now(),
                    pair: pair.clone(),
                },
            );
        });
    }
    (pair.0, pair.1, ReadStatus::Ok)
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
        // #65: a failed read, a fresh read and a cache hit each report a typed status.
        e.generation = "3:84:30";
        assert_eq!(
            detect(&mux, &e, "codex", || None).2,
            ReadStatus::Unavailable
        );
        assert_eq!(
            detect(&mux, &e, "codex", || Some(String::new())).2,
            ReadStatus::Ok
        );
        assert_eq!(
            detect(&mux, &e, "codex", || panic!(
                "unchanged output was read again"
            ))
            .2,
            ReadStatus::Ok
        );
    }
}
