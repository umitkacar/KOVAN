//! Best-effort refresh hints for a sidebar running inside tmux 3.8a.
//! Snapshots remain authoritative. Polling covers rearm gaps, pane moves,
//! unsupported servers and output-only changes without watching every write.
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

const CANCEL_CHECK: Duration = Duration::from_millis(75);
const COALESCE: Duration = Duration::from_millis(18);
const MAX_WINDOW_BYTES: usize = 96 * 1024;
const INITIAL_BACKOFF: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(3);
const READER_GRACE: Duration = Duration::from_millis(500);
// Readers of one listener still blocked on a pipe another process holds open; a new read waits for them.
type LiveReaders = std::sync::Arc<std::sync::atomic::AtomicUsize>;

pub struct Watch {
    cancel: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// Only ever owns a command-line client started by this worker.
struct Client(Child);

#[derive(Debug, PartialEq, Eq)]
enum Wait {
    Completed,
    TimedOut,
    Cancelled,
    Failed,
}

impl Drop for Client {
    fn drop(&mut self) {
        // std::process remembers reaped children and never kills a reused PID.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Client {
    fn wait(&mut self, stop: &Receiver<()>, deadline: Option<Instant>) -> Wait {
        // Cancellation wins even if the renewal deadline just elapsed.
        // Once try_recv consumes it, the caller must never retry this wait.
        while matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return Wait::TimedOut;
            }
            match self.0.wait_timeout(CANCEL_CHECK) {
                Ok(Some(status)) if status.success() => return Wait::Completed,
                Ok(None) => continue,
                Ok(Some(_)) | Err(_) => return Wait::Failed,
            }
        }
        Wait::Cancelled
    }
}

fn tmux() -> Command {
    let mut cmd = Command::new(crate::core_path());
    cmd.arg("-N")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn numeric_id(id: &str, prefix: char) -> bool {
    id.strip_prefix(prefix).is_some_and(|n| {
        !n.is_empty()
            && (n == "0" || !n.starts_with('0'))
            && n.bytes().all(|b| b.is_ascii_digit())
            && n.parse::<u32>().is_ok()
    })
}

fn title_filter(anchor: &str, windows: &str) -> Option<String> {
    if !numeric_id(anchor, '%') {
        return None;
    }
    let ids: std::collections::BTreeSet<_> = windows.lines().collect();
    if ids.is_empty() || ids.iter().any(|w| !numeric_id(w, '@')) {
        return None;
    }
    let match_window = if ids.len() == 1 {
        format!("#{{==:#{{window}},{}}}", ids.first()?)
    } else {
        let group = ids.into_iter().collect::<Vec<_>>().join("|");
        format!("#{{m/r:^({group})$,#{{window}}}}")
    };
    Some(format!("#{{&&:{match_window},#{{!=:#{{pane}},{anchor}}}}}"))
}

fn resolve_filter(anchor: &str, stop: &Receiver<()>, live: &LiveReaders) -> Result<String, Wait> {
    let query = Client(
        tmux()
            .args(["list-panes", "-s", "-t", anchor, "-F", "#{window_id}"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| Wait::Failed)?,
    );
    let windows = read_bounded(query, stop, Instant::now() + Duration::from_secs(2), live)?;
    // Not trimmed: an empty row at the end is a window that tmux had no time for, and the filter would leave it out.
    title_filter(anchor, &windows).ok_or(Wait::Failed)
}

// Read the client's stdout while it runs (#36): waiting first deadlocks once the output fills the
// pipe, and the watcher then stopped for good. Output over the bound is refused, never truncated.
fn read_bounded(
    mut query: Client,
    stop: &Receiver<()>,
    deadline: Instant,
    live: &LiveReaders,
) -> Result<String, Wait> {
    use std::sync::atomic::Ordering;
    let stdout = query.0.stdout.take().ok_or(Wait::Failed)?;
    if live.load(Ordering::SeqCst) > 0 {
        return Err(Wait::Failed); // an earlier reader is still blocked; retry after the backoff
    }
    let (done, read) = mpsc::channel();
    live.fetch_add(1, Ordering::SeqCst);
    let mine = std::sync::Arc::clone(live);
    thread::Builder::new()
        .spawn(move || {
            let mut windows = String::new();
            let ok = stdout
                .take(MAX_WINDOW_BYTES as u64 + 1)
                .read_to_string(&mut windows)
                .is_ok();
            let _ = done.send((ok && windows.len() <= MAX_WINDOW_BYTES).then_some(windows));
            mine.fetch_sub(1, Ordering::SeqCst);
        })
        .map_err(|_| {
            live.fetch_sub(1, Ordering::SeqCst);
            Wait::Failed
        })?;
    let status = query.wait(stop, Some(deadline));
    drop(query); // Kill and reap; the reader then sees EOF unless another process holds the pipe.
    if status == Wait::Cancelled {
        return Err(status);
    }
    // Never wait for the reader without a bound: a pipe held open elsewhere must not stop the listener.
    let windows = read.recv_timeout(READER_GRACE);
    if status != Wait::Completed {
        return Err(status);
    }
    windows.ok().flatten().ok_or(Wait::Failed)
}

fn listen(anchor: &str, wake: SyncSender<()>, stop: Receiver<()>) {
    let live = LiveReaders::default();
    let mut filter = String::new();
    let mut renew = Instant::now();
    let mut backoff = INITIAL_BACKOFF;
    // A transient failure waits (interruptibly) and retries; only cancellation ends the listener (#36).
    let pause = |backoff: &mut Duration| {
        let go_on = stop.recv_timeout(*backoff) == Err(mpsc::RecvTimeoutError::Timeout);
        *backoff = (*backoff * 2).min(MAX_BACKOFF);
        go_on
    };
    loop {
        // Resolve a new set of window IDs periodically, including after a join or move.
        if Instant::now() >= renew {
            filter = match resolve_filter(anchor, &stop, &live) {
                Ok(updated) => updated,
                Err(Wait::Cancelled) => return,
                Err(_) => {
                    if !pause(&mut backoff) {
                        return;
                    }
                    continue;
                }
            };
            renew = Instant::now() + Duration::from_secs(3);
        }
        let Ok(child) = tmux()
            .args(["wait-for", "-E", "-F", &filter, "pane-title-changed"])
            .spawn()
        else {
            if !pause(&mut backoff) {
                return;
            }
            renew = Instant::now();
            continue;
        };
        match Client(child).wait(&stop, Some(renew)) {
            Wait::TimedOut => continue,
            Wait::Cancelled => return,
            Wait::Failed => {
                if !pause(&mut backoff) {
                    return;
                }
                renew = Instant::now();
                continue;
            }
            Wait::Completed => backoff = INITIAL_BACKOFF,
        }
        if let Err(TrySendError::Disconnected(_)) = wake.try_send(()) {
            return;
        }
        // Animations can update the title every frame. A full wake channel
        // already has a refresh queued, and a burst needs only one hint.
        if !matches!(
            stop.recv_timeout(COALESCE),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            return;
        }
    }
}

pub fn start(anchor: &str, wake: SyncSender<()>) -> Watch {
    let (cancel, stop) = mpsc::channel();
    let worker = if numeric_id(anchor, '%') && std::env::var_os("TMUX").is_some() {
        let anchor = anchor.to_owned();
        thread::Builder::new()
            .name("kovan-titles".into())
            .spawn(move || listen(&anchor, wake, stop))
            .ok()
    } else {
        None
    };
    Watch { cancel, worker }
}

#[cfg(test)]
mod tests {
    fn writer(bytes: usize) -> super::Client {
        // A real child process writing more than a pipe holds (64 KiB on Linux), as tmux does for a large session.
        super::Client(
            std::process::Command::new("sh")
                .args(["-c", &format!("head -c {bytes} /dev/zero | tr '\\0' x")])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }

    #[test]
    fn output_larger_than_a_pipe_is_read_while_the_client_runs() {
        let (_tx, stop) = std::sync::mpsc::channel();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let read =
            super::read_bounded(writer(80 * 1024), &stop, deadline, &Default::default()).unwrap();
        assert_eq!(read.len(), 80 * 1024);
    }

    #[test]
    fn output_over_the_bound_is_refused_not_truncated() {
        let (_tx, stop) = std::sync::mpsc::channel();
        let deadline = || std::time::Instant::now() + std::time::Duration::from_secs(5);
        let max = super::MAX_WINDOW_BYTES;
        let read =
            super::read_bounded(writer(max), &stop, deadline(), &Default::default()).unwrap();
        assert_eq!(read.len(), max);
        for over in [max + 1, max + 4096] {
            let read = super::read_bounded(writer(over), &stop, deadline(), &Default::default());
            assert_eq!(
                read,
                Err(super::Wait::Failed),
                "{over} bytes must be refused, not truncated"
            );
        }
    }

    use super::*;

    #[test]
    fn filter_is_local_and_excludes_the_sidebar() {
        assert_eq!(
            title_filter("%0", "@42").as_deref(),
            Some("#{&&:#{==:#{window},@42},#{!=:#{pane},%0}}")
        );
        for (pane, window) in [
            ("%0", "@"),
            ("%01", "@1"),
            ("@1", "%0"),
            ("%1}", "@1"),
            ("%1", "@4,#{pane}"),
            ("%1\n%2", "@1"),
        ] {
            assert!(title_filter(pane, window).is_none());
        }
    }

    #[test]
    fn matches_only_the_session_windows() {
        assert_eq!(
            title_filter("%3", "@0\n@2\n@2\n").unwrap(),
            "#{&&:#{m/r:^(@0|@2)$,#{window}},#{!=:#{pane},%3}}"
        );
        // Rows that were cut, in the middle and at the end.
        for cut in ["@0\n\n@2\n", "@0\n\n", "@0\n@2\n\n\n", "\n"] {
            assert!(title_filter("%3", cut).is_none(), "{cut:?}");
        }
    }

    #[test]
    fn invalid_anchor_disables_listener() {
        let (wake, _) = mpsc::sync_channel(1);
        assert!(start("bad", wake).worker.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_at_the_renewal_boundary_is_terminal() {
        let (cancel, stop) = mpsc::channel();
        let mut client = Client(Command::new("/bin/sleep").arg("5").spawn().unwrap());
        let expired = Some(Instant::now());
        assert_eq!(client.wait(&stop, expired), Wait::TimedOut);

        // Match Watch::drop: one cancellation is queued and the sender stays
        // connected while the worker makes its decision about renewal.
        cancel.send(()).unwrap();
        assert_eq!(client.wait(&stop, expired), Wait::Cancelled);
        assert_eq!(stop.try_recv(), Err(TryRecvError::Empty));
        drop(cancel);
        assert_eq!(client.wait(&stop, expired), Wait::Cancelled);
    }

    #[cfg(unix)]
    #[test]
    fn dropping_watch_interrupts_and_reaps_an_idle_client() {
        let (cancel, stop) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let (finish, result) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut client = Client(Command::new("/bin/sleep").arg("5").spawn().unwrap());
            ready.send(client.0.id()).unwrap();
            finish.send(client.wait(&stop, None)).unwrap();
        });
        let watch = Watch {
            cancel,
            worker: Some(worker),
        };
        let pid = started.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(pid, 0);
        let before = Instant::now();
        drop(watch);
        assert!(before.elapsed() < Duration::from_secs(2));
        assert_eq!(result.try_recv().unwrap(), Wait::Cancelled);
        #[cfg(target_os = "linux")]
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    }
}
