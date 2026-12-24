//! An optional local activity feed can veto idle, never grant readiness.
use super::super::{journal::printable, valid_id, Entry as PaneEntry, ReadStatus};
use serde::Serialize;
use std::{env, fs, io::Read, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    socket: String,
    file: String,
}

/// Additional display evidence. Never turns a busy pane into an idle one.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(in crate::mux) enum WorkMode {
    Background,
    Waiting,
}

pub(in crate::mux) fn label(state: &str, mode: Option<WorkMode>) -> &str {
    match (state, mode) {
        ("working", Some(WorkMode::Background)) => "background",
        ("working", Some(WorkMode::Waiting)) => "waiting",
        _ => state,
    }
}

#[derive(Clone, Default, Serialize, Debug)]
pub(in crate::mux) struct Reading {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::mux) work_mode: Option<WorkMode>,
    pub(in crate::mux) pane_state: String,
    #[serde(serialize_with = "crate::mux::display_opt")]
    codename: Option<String>,
    pub(in crate::mux) job_count: Option<usize>,
    pub(in crate::mux) activity_status: &'static str,
    pub(in crate::mux) activity_observed_at: Option<u64>,
    pub(in crate::mux) state_source: &'static str,
    #[serde(serialize_with = "crate::mux::display")]
    pub(in crate::mux) state_reason: String,
    #[serde(skip)]
    effective: String,
}
impl Reading {
    pub(in crate::mux) fn effective(&self) -> &str {
        &self.effective
    }
    pub(in crate::mux) fn permits_idle(&self) -> bool {
        self.pane_state == "idle"
            && self.effective == "idle"
            && (self.activity_status == "disabled"
                || (self.activity_status == "fresh" && self.job_count == Some(0)))
    }
}
#[derive(Default)]
pub(in crate::mux) struct Feed {
    enabled: bool,
    socket: Option<String>,
    activity: Option<Activity>,
}
impl Feed {
    pub(in crate::mux) fn managed(&self, socket: &str) -> bool {
        self.enabled && self.socket.as_deref().is_none_or(|s| s == socket)
    }
    pub(in crate::mux) fn load() -> Self {
        if let Some(path) = env::var_os("KOVAN_ACTIVITY_FILE") {
            return Self {
                enabled: true,
                socket: None,
                activity: Activity::load(Path::new(&path)),
            };
        }
        let Some(config) = env::current_exe().ok().and_then(|p| {
            p.parent()?
                .parent()
                .map(|dir| dir.join("lib/kovan/activity.toml"))
        }) else {
            return Self::default();
        };
        match fs::symlink_metadata(&config) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Ok(meta) if meta.is_file() && meta.len() <= 8192 => {
                let Some(c) = fs::read_to_string(config)
                    .ok()
                    .and_then(|raw| toml::from_str::<Config>(&raw).ok())
                else {
                    return Self {
                        enabled: true,
                        ..Default::default()
                    };
                };
                Self {
                    enabled: true,
                    socket: Some(c.socket),
                    activity: Activity::load(Path::new(&c.file)),
                }
            }
            _ => Self {
                enabled: true,
                ..Default::default()
            },
        }
    }

    /// Counts from before this server started belong to another life of its windows.
    pub(in crate::mux) fn drop_before(&mut self, started: u64) {
        self.activity = self.activity.take().filter(|a| a.observed_at > started);
    }

    /// A reading for a screen that was read. A failed read goes through `reading_for`.
    #[cfg(test)]
    pub(in crate::mux) fn reading(
        &self,
        socket: &str,
        session: &str,
        window: &str,
        state: &str,
        detail: &str,
    ) -> Reading {
        self.read(socket, window, state, detail, ReadStatus::Ok, |a| {
            a.count(session, window)
        })
    }

    pub(in crate::mux) fn reading_for(
        &self,
        pane: &PaneEntry<'_>,
        state: &str,
        detail: &str,
        read_status: ReadStatus,
    ) -> Reading {
        self.read(
            pane.socket_path,
            pane.window_name,
            state,
            detail,
            read_status,
            |a| a.count_for(pane),
        )
    }

    fn read(
        &self,
        socket: &str,
        window: &str,
        state: &str,
        detail: &str,
        read_status: ReadStatus,
        count: impl FnOnce(&Activity) -> Option<usize>,
    ) -> Reading {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let enabled = self.enabled && self.socket.as_deref().is_none_or(|s| s == socket);
        let feed = self
            .activity
            .as_ref()
            .filter(|a| enabled && a.valid(socket, now));
        let count = feed.and_then(count);
        let status = if !enabled {
            "disabled"
        } else if count.is_some() {
            "fresh"
        } else if feed.is_some() {
            "unmapped"
        } else {
            "unavailable"
        };
        // A failed capture stays visible: active jobs must not turn it into "working" (#25).
        // The typed status marks the failed read. `detail` is display text only (#65).
        let preserve_pane_state = matches!(state, "blocked" | "down")
            || detail == "pane_report_waiting"
            || read_status == ReadStatus::Unavailable;
        let (effective, source, reason) = if count.is_some_and(|n| n > 0) && !preserve_pane_state {
            ("working", "background", "active_background_jobs")
        } else if enabled && count.is_none() && state == "idle" {
            (
                "unknown",
                "activity",
                if feed.is_some() {
                    "unmapped_worker"
                } else {
                    "activity_unavailable"
                },
            )
        } else if state == "unknown" && detail == "osc_title_idle" {
            (state, "pane", "idle_title_without_empty_composer")
        } else {
            (
                state,
                if matches!(
                    detail,
                    "pane_report" | "pane_report_waiting" | "pane_report_paused"
                ) {
                    "report"
                } else {
                    "pane"
                },
                detail,
            )
        };
        let work_mode = match (effective, detail) {
            (
                "working",
                "background_agents_working"
                | "background_agents_footer_working"
                | "pane_report_waiting",
            ) => Some(WorkMode::Waiting),
            ("working", "background_footer_working" | "background_mcp_task_working") => {
                Some(WorkMode::Background)
            }
            ("working", _) if source == "background" && state != "working" => {
                Some(WorkMode::Background)
            }
            _ => None,
        };
        Reading {
            work_mode,
            pane_state: state.into(),
            codename: window
                .split_once('-')
                .filter(|(prefix, name)| {
                    prefix
                        .strip_prefix('T')
                        .is_some_and(|n| n.parse::<u32>().is_ok())
                        && super::super::session_name(name).is_ok()
                })
                .map(|(_, name)| name.to_owned()),
            job_count: count,
            activity_status: status,
            activity_observed_at: feed.map(|a| a.observed_at),
            state_source: source,
            state_reason: reason.into(),
            effective: effective.into(),
        }
    }
}

use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    session: Option<String>,
    window: Option<String>,
    session_id: Option<String>,
    window_id: Option<String>,
    pane_id: Option<String>,
    jobs: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Activity {
    observed_at: u64,
    socket: String,
    seats: Vec<Entry>,
}

impl Activity {
    fn load(path: &Path) -> Option<Self> {
        if !path.is_absolute() || !fs::symlink_metadata(path).ok()?.is_file() {
            return None;
        }
        let mut data = vec![];
        fs::File::open(path)
            .ok()?
            .take(65537)
            .read_to_end(&mut data)
            .ok()?;
        if data.len() > 65536 {
            return None;
        }
        serde_json::from_slice(&data).ok()
    }

    fn valid(&self, socket: &str, now: u64) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        self.socket == socket
            && now
                .checked_sub(self.observed_at)
                .is_some_and(|age| age <= 30)
            && self.seats.iter().all(|e| {
                let window = e.window_id.as_deref();
                let pane = e.pane_id.as_deref();
                e.jobs <= 40
                    && e.session.as_ref().is_none_or(|s| printable(s, 256))
                    && e.window.as_ref().is_none_or(|w| printable(w, 256))
                    && match e.session_id.as_deref() {
                        Some(s) => {
                            valid_id(s, '$')
                                && window.is_none_or(|w| valid_id(w, '@'))
                                && pane.is_none_or(|p| valid_id(p, '%'))
                                && pane.or(window).is_some_and(|id| ids.insert((s, id)))
                        }
                        None => {
                            window.is_none()
                                && pane.is_none()
                                && e.session.is_some()
                                && e.window.is_some()
                                && seen.insert((&e.session, &e.window))
                        }
                    }
            })
    }

    pub(super) fn count(&self, session: &str, window: &str) -> Option<usize> {
        self.seats
            .iter()
            .find(|e| {
                e.session_id.is_none()
                    && e.session.as_deref() == Some(session)
                    && e.window.as_deref() == Some(window)
            })
            .map(|e| e.jobs)
    }

    fn count_for(&self, pane: &PaneEntry<'_>) -> Option<usize> {
        self.seats
            .iter()
            .filter(|e| {
                e.session_id.as_deref() == Some(pane.session)
                    && e.window_id.as_deref().is_none_or(|w| w == pane.window)
                    && e.pane_id.as_deref().is_none_or(|p| p == pane.id)
            })
            .max_by_key(|e| e.pane_id.is_some())
            .map(|e| e.jobs)
            .or_else(|| {
                if pane.unique_window_name {
                    self.count(pane.session_name, pane.window_name)
                } else {
                    None
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(jobs: usize) -> Feed {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        Feed {
            enabled: true,
            socket: None,
            activity: Some(Activity {
                observed_at: at,
                socket: "s".into(),
                seats: vec![Entry {
                    session: Some("alpha".into()),
                    window: Some("T1-agent".into()),
                    jobs,
                    ..Default::default()
                }],
            }),
        }
    }
    #[test]
    fn positive_jobs_veto_idle_and_preserve_attention() {
        let data = sample(2);
        for state in ["idle", "unknown", "done", "working", "blocked", "down"] {
            let read = data.reading("s", "alpha", "T1-agent", state, "test");
            assert_eq!(read.pane_state, state);
            assert_eq!(read.job_count, Some(2));
            assert_eq!(
                read.effective(),
                if matches!(state, "blocked" | "down") {
                    state
                } else {
                    "working"
                }
            );
            assert!(!read.permits_idle());
        }
        assert!(sample(0)
            .reading("s", "alpha", "T1-agent", "idle", "test")
            .permits_idle());
    }
    #[test]
    fn active_jobs_do_not_mask_snapshot_failure() {
        // #65: the typed status marks the failed read. The detail is not the literal.
        let read = sample(2).read(
            "s",
            "T1-agent",
            "unknown",
            "hidden-detail",
            ReadStatus::Unavailable,
            |a| a.count("alpha", "T1-agent"),
        );
        assert_eq!(read.job_count, Some(2));
        assert_eq!(read.effective(), "unknown");
        assert_eq!(read.state_source, "pane");
        assert_eq!(read.state_reason, "hidden-detail");
    }
    #[test]
    fn detail_text_alone_does_not_mark_a_read_as_failed() {
        // #65: before the fix this display text alone kept active jobs from showing as working.
        // `reading` keeps its signature, so this test compiles and fails on the PR head.
        let read = sample(2).reading("s", "alpha", "T1-agent", "unknown", "snapshot unavailable");
        assert_eq!(read.job_count, Some(2));
        assert_eq!(read.effective(), "working");
        assert_eq!(read.state_source, "background");
        assert_eq!(read.state_reason, "active_background_jobs");
    }
    #[test]
    fn missing_old_or_ambiguous_evidence_cannot_grant_capacity() {
        let mut data = sample(0);
        for (socket, session, window) in [
            ("other", "alpha", "T1-agent"),
            ("s", "alpha", "T2-agent"),
            ("s", "beta", "T1-agent"),
        ] {
            assert!(!data
                .reading(socket, session, window, "idle", "test")
                .permits_idle());
        }
        let entry = data.activity.as_mut().unwrap();
        let tick = entry.observed_at;
        assert!(entry.valid("s", tick + 30));
        assert!(!entry.valid("s", tick + 31));
        assert!(!entry.valid("s", tick - 1));
        entry.seats.push(Entry {
            session: Some("alpha".into()),
            window: Some("T1-agent".into()),
            jobs: 0,
            ..Default::default()
        });
        assert!(!data
            .reading("s", "alpha", "T1-agent", "idle", "test")
            .permits_idle());
    }

    #[test]
    fn a_working_terminal_keeps_its_kind() {
        // #69: `kind` does not depend on `state`. Background jobs make a tool pane working, not an agent.
        use crate::mux::{parse_inventory, Mux};

        let raw = [
            "$1", "@1", "%1", "1", "0:80:24", "0", "0", "0", "0", "0", "0", "T1-agent", "htop", "",
            "0", "0", "", "", "", "", "", "alpha", "s",
        ]
        .join("\t");
        let mux = Mux {
            socket: vec![],
            anchor: None,
        };
        let list = |feed: &Feed| {
            let entry = parse_inventory(&raw).unwrap().remove(0);
            let pane = mux.classify_entry(&entry, 0, std::time::Duration::ZERO, feed);
            serde_json::to_value(&pane).unwrap()
        };
        let busy = list(&sample(2));
        assert_eq!(busy["agent"], serde_json::Value::Null);
        assert_eq!(busy["kind"], "terminal", "{busy}");
        assert_eq!(busy["state"], "working", "{busy}");
        assert_eq!(busy["pane_state"], "unknown");
        assert_eq!(busy["state_reason"], "active_background_jobs");
        // Without jobs the same pane is a terminal that reads unknown.
        let quiet = list(&sample(0));
        assert_eq!(quiet["kind"], "terminal", "{quiet}");
        assert_eq!(quiet["state"], "unknown", "{quiet}");
    }

    #[test]
    fn background_is_not_a_live_turn_or_proof_of_availability() {
        let feed = sample(2);
        for (state, reason, expected) in [
            ("idle", "live_prompt_box", "background"),
            ("working", "live_turn_working", "working"),
            ("working", "background_agents_working", "waiting"),
            ("blocked", "permission", "blocked"),
            ("down", "pane process exited", "down"),
        ] {
            let reading = feed.reading("s", "alpha", "T1-agent", state, reason);
            assert_eq!(label(reading.effective(), reading.work_mode), expected);
            assert!(!reading.permits_idle());
        }
        // #65: a failed screen read is a typed status, not the detail text.
        let failed = feed.read(
            "s",
            "T1-agent",
            "unknown",
            "snapshot unavailable",
            ReadStatus::Unavailable,
            |a| a.count("alpha", "T1-agent"),
        );
        assert_eq!(label(failed.effective(), failed.work_mode), "unknown");
        assert!(!failed.permits_idle());
        let screen = "──────\n❯\n──────\n  ⏵⏵ accept edits on · 2 background tasks · ↓ to view";
        let (state, reason) = crate::detect::classify("claude", screen, "✳ waiting");
        let r = Feed::default().reading("s", "alpha", "T1-agent", &state, &reason);
        assert_eq!(r.effective(), "working");
        assert_eq!(label(r.effective(), r.work_mode), "background");
        assert!(!r.permits_idle());
        // Helpers of its own work for it, and that is not a server that runs on.
        for (footer, expected) in [
            ("2 background agents · ↓ to view", "waiting"),
            ("1 background agent (22m)", "waiting"),
            ("1 background task · ↓ to view", "background"),
        ] {
            let screen = format!("──────\n❯\n──────\n  ⏵⏵ accept edits on · {footer}");
            let (state, reason) = crate::detect::classify("claude", &screen, "✳ waiting");
            let r = Feed::default().reading("s", "alpha", "T1-agent", &state, &reason);
            assert_eq!(label(r.effective(), r.work_mode), expected, "{footer}");
        }
    }

    #[test]
    fn same_named_windows_do_not_share_activity() {
        use crate::mux::{parse_inventory, Mux};

        let row = |window: &str, pane: &str| {
            [
                "$1", window, pane, "1", "0:80:24", "0", "0", "0", "0", "1", "0", "T1-agent",
                "claude", "", "0", "0", "", "", "", "", "", "alpha", "s",
            ]
            .join("\t")
        };
        let mux = Mux {
            socket: vec![],
            anchor: None,
        };
        let read = |raw: &str, feed: &Feed| {
            parse_inventory(raw)
                .unwrap()
                .iter()
                .map(|e| {
                    mux.classify_entry(e, 0, std::time::Duration::ZERO, feed)
                        .activity
                })
                .collect::<Vec<_>>()
        };
        let split = [row("@1", "%1"), row("@1", "%2")].join("\n");
        let raw = format!("{split}\n{}", row("@2", "%3"));
        let mut feed = sample(2);
        let remote = raw
            .lines()
            .map(|s| format!("1 2 80 24 on alpha\t{s}"))
            .collect::<Vec<_>>()
            .join("\n");
        let remote = format!(
            "{remote}\n1 2 80 24 on beta\t{}",
            row("@3", "%4").replacen("$1", "$2", 1)
        );
        let entries = crate::mux::parse_rows(&remote, true).unwrap();
        assert_eq!(entries.len(), 4);
        for (_, entry) in &entries[..3] {
            assert_eq!(
                feed.reading_for(entry, "idle", "live_prompt_box", crate::mux::ReadStatus::Ok)
                    .job_count,
                None
            );
        }
        assert!(entries[3].1.unique_window_name);
        for r in read(&raw, &feed) {
            assert_eq!(r.job_count, None);
            assert_eq!(r.activity_status, "unmapped");
            assert_eq!(r.effective(), "unknown");
        }
        for pane in parse_inventory(&raw).unwrap() {
            let idle = sample(0).reading_for(&pane, "idle", "test", crate::mux::ReadStatus::Ok);
            assert_eq!(idle.effective(), "unknown");
            assert!(!idle.permits_idle());
        }
        assert_eq!(read(&split, &feed)[0].job_count, Some(2));

        feed.activity.as_mut().unwrap().seats = serde_json::from_str(
            r#"[
                {"session_id":"$1","window_id":"@1","jobs":2},
                {"session_id":"$1","window_id":"@1","pane_id":"%2","jobs":1},
                {"session_id":"$1","window_id":"@2","jobs":0}
            ]"#,
        )
        .unwrap();
        let rows = read(&raw, &feed);
        assert_eq!(rows[0].job_count, Some(2));
        assert_eq!(rows[1].job_count, Some(1));
        assert_eq!(rows[2].job_count, Some(0));
        assert_eq!(rows[0].effective(), "working");
        assert_eq!(rows[2].effective(), "unknown");
    }

    #[test]
    fn a_failed_capture_reaches_the_pane_as_a_typed_status() {
        // #65: the status goes capture -> cache::detect -> classify_entry -> Pane and reading.
        // A zero budget fails the capture before a tmux client starts. pane_pid 0 keeps the
        // classification cache out of the test.
        use crate::mux::{parse_inventory, Mux};

        let mux = Mux {
            socket: vec![],
            anchor: None,
        };
        let feed = sample(2);
        let pane = |command: &str, dead: &str, mode: &str| {
            let raw = [
                "$1", "@1", "%1", "0", "1:80:24", "0", "0", dead, "0", mode, "0", "T1-agent",
                command, "", "0", "0", "", "", "", "", "", "alpha", "s",
            ]
            .join("\t");
            let entry = parse_inventory(&raw).unwrap().remove(0);
            mux.classify_entry(&entry, 0, std::time::Duration::ZERO, &feed)
        };
        let failed = pane("claude", "0", "0");
        assert_eq!(failed.read_status, ReadStatus::Unavailable);
        assert_eq!(failed.state, "unknown");
        assert_eq!(failed.activity.job_count, Some(2));
        assert_eq!(failed.activity.state_source, "pane");
        // Control: the same pane and jobs with no failed read show as working.
        let in_mode = pane("claude", "0", "1");
        assert_eq!(in_mode.read_status, ReadStatus::Ok);
        assert_eq!(in_mode.state, "working");
        // No other arm reads a screen, so none reports a failed read.
        for (command, dead) in [("claude", "1"), ("htop", "0"), ("node", "0")] {
            assert_eq!(
                pane(command, dead, "0").read_status,
                ReadStatus::Ok,
                "{command}"
            );
        }
    }
}
