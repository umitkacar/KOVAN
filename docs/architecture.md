[KOVAN](../README.md) / [Documentation](../README.md#documentation)

# Architecture

KOVAN is one Rust executable plus a bundled tmux build (the *core*). tmux owns every PTY, process, session and client. KOVAN reads tmux state, classifies what it sees, keeps a small amount of metadata, and changes only focus, layout and its own `@kovan-*` pane options. It never sends keystrokes to a pane. The module header says it directly: "Keep tmux in charge of sessions and panes. Never send input to a target." <!-- src/mux.rs:1 -->

There is no daemon. Every KOVAN process belongs to a visible pane or a foreground command and ends with it.

## Processes

KOVAN always runs the core next to its own executable and never a `tmux` found on `PATH`. A distribution tmux may speak a different protocol. <!-- src/main.rs:19-38 --> A question to a named server goes over its socket without a program: KOVAN speaks the few words of tmux's own client, is attached to nothing, and reads the answer within 3 seconds. Only commands that ask go this way, and the requests that KOVAN writes itself: a look, keys, a size. What goes wrong before the question has gone out is left to a client; after that there is no second try, so a key cannot go out twice. The server gets no file and no input of the person. <!-- src/mux/wire.rs --> Everything else, and every question with `KOVAN_ASK_BY_PROGRAM`, is a short-lived core client started with an argument vector and `-u` (UTF-8 output whatever the locale), with stdin closed and a 3-second deadline. Its stderr is read to tell "no server running" apart from a real failure. A client that overruns is killed and reaped. <!-- src/mux.rs -->

| Process | Started by | Lives in | Role |
| --- | --- | --- | --- |
| Sidebar `kovan sidebar $S:@W` | `kovan` / `open` / `start` | A pane split on the left of your window (`split-window -bfhd`), marked `@kovan-sidebar=1`, `remain-on-exit off` | Lists the session's panes, focuses on Enter. Refuses to run unless its PID is the pane's PID. <!-- src/mux.rs:269-310, 931-983 --> |
| Title watcher thread | Sidebar | Inside the sidebar process | Runs `tmux wait-for -E -F FILTER pane-title-changed` on the current server and wakes the sidebar on a title change in the session's windows. <!-- src/watch.rs:124-173 --> |
| Monitor | `kovan desk` | Calling terminal | Lists the source without attaching a client. |
| Desk (outer server) | `kovan desk --interactive` | A private tmux server `-L kovan-desk-PID-NANOS`, started with `-f /dev/null`, `exit-unattached on`, `status off`, no prefix key | Holds two panes. The source server receives no options. <!-- src/mux/home/desk.rs:87-242 --> |
| Desk terminal | `desk --interactive` | Right pane | A source client uses `attach-session -E -f ignore-size` with a pinned target. A managed socket refuses this mode. |
| `kovan internal-rail SOURCE FILE` | Desk | Left pane of the desk | Lists panes of the source server and moves the inner client with `switch-client -c TTY`. It first checks that the right pane, its TTY and PID, and exactly one matching source client are unchanged. <!-- src/mux/home/desk.rs:244-444 --> |
| `kovan internal-program ssh` | iTerm2 front end | Local child | Prints the path of the ssh that KOVAN takes and the PATH that goes with it, each with a zero byte behind it. Starts nothing. <!-- src/tools.rs --> |
| Desk lock | `kovan desk` | `$XDG_RUNTIME_DIR/kovan/desk-PID` (else `$HOME/.cache/kovan/desk-PID`), PID = source server | A directory locked with `flock` while the desk runs, so one desk per user and server. <!-- src/mux/home/desk.rs:41-61 --> |
| Machine desk with an input-enabled host | `kovan desk --machines FILE` | A private server `-L kovan-machines-PID-MS` | Left: `kovan internal-machines FILE local\|mesh`. Right: `kovan machine-welcome`, replaced on each selection by `respawn-pane -k` with a `machine-join` command. <!-- src/mux/machines/desk.rs:14-113, 183-309 --> |
| `kovan machine-join PIN --interactive` | Machine desk | Right pane | The route must allow input. The endpoint rechecks the pin, refuses managed sockets and uses `attach-session -E -f ignore-size`. |
| Endpoint helpers `machine-inventory`, `machine-receive`, `machine-flow` | `machines`, `transfer`, `flow --via`, machine desk | Local child or `ssh -T` | Exchange bounded JSON: at most 4 MiB back, a 7-second deadline, the request on stdin. <!-- src/mux/machines.rs:585-630 --> |
| Demo examples `kovan sample N` | `demo` | Panes of the `kovan-demo` server | Offline examples that publish pane reports. |
| `flow watch` / `flow serve` | You | Foreground terminal | One-per-second scheduling loop, for 1–3600 s. <!-- src/mux/machines/flow.rs:696-728 --> |

Servers: `start` uses `-L kovan` and `demo` uses `-L kovan-demo`, both started with an empty configuration. `home` scans `-L default` and `-L kovan`. `desk` without `-L`/`-S` uses `-L default`. <!-- src/mux.rs:852-869, src/mux/home.rs:63-70, src/mux/home/desk.rs:172-179 -->

```mermaid
flowchart LR
  subgraph T["Your terminal (outside tmux)"]
    K["kovan desk"]
  end
  subgraph O["Private desk server: -L kovan-desk-PID-NANOS"]
    RAIL["left pane<br/>kovan internal-rail SOURCE FILE"]
    INNER["right pane<br/>interactive client · attach-session -E -f ignore-size"]
  end
  subgraph S["Source tmux server (default, kovan or -L / -S)"]
    AG["agent and shell panes"]
    SB["sidebar pane<br/>kovan sidebar $S:@W"]
  end
  subgraph M["Private machine desk: -L kovan-machines-PID-MS"]
    MR["left pane<br/>kovan internal-machines FILE local|mesh"]
    MJ["right pane<br/>machine-join PIN --interactive (local or ssh -tt)"]
  end
  E["configured endpoints<br/>kovan -L SERVER machine-inventory"]

  K -->|"desk --interactive"| O
  K -->|"desk · monitor only"| S
  INNER ==>|"attached client, own PTY"| S
  RAIL -->|"list-panes / capture-pane, 3 s deadline"| S
  RAIL -->|"switch-client -c TTY"| INNER
  SB -->|"list-panes / capture-pane"| AG
  SB -.->|"wait-for pane-title-changed"| S
  MR -->|"every 2 s, 7 s deadline"| E
  MR -->|"respawn-pane -k"| MJ
  MJ ==>|"attach-session -E"| AG
```

## How a state is detected

Each scan runs one `list-panes -s` with a fixed format. Every free-text field (window name, command, title, labels, task, report) passes through tmux's `s/[\x01-\x1f\x7f]/ /` substitution, and fields are separated by `\x1f`. Session, window and pane IDs must be strictly numeric (`$N`, `@N`, `%N`) or the whole scan is rejected. <!-- src/mux.rs:84-86, 313-396 -->

The agent of a pane is taken from, in order:

1. a fresh pane report (`kovan report`),
2. the `@kovan-agent` pane option, otherwise the pane's current command, normalized to a canonical agent name (22 agents, with aliases such as `claude-code` or `codex-x86_64-unknown-linux-gnu`), <!-- src/detect/mod.rs:9-45 -->
3. on Linux, a bounded foreground process check for Claude and Codex. It accepts up to four parent-to-child steps through `timeout`, Bash, sh, dash, zsh and a final Node launcher. Up to three intermediate shells can connect the pane to its foreground job. The detector reads process names, executable paths, start times, child IDs and terminal metadata from procfs. It never inspects arguments, environment variables, file descriptors or terminal contents to determine identity.

Every step below the job leader must have exactly one candidate in the same foreground group on the same terminal. The detector rechecks the path before reporting a match. Ambiguous, stopped and background jobs stay unclassified. In a noninteractive shell script, GNU `timeout` can create a different process group. To keep an interactive agent on the foreground terminal, use `timeout --foreground 30m codex`. In this mode the timeout applies to the immediate command and may leave child processes running. The launcher only supplies an identity hint. A silent, redirected command needs explicit activity evidence to show progress.

The state then follows the first rule that applies: <!-- src/mux.rs:434-504 -->

| Condition | `state` | `detail` |
| --- | --- | --- |
| Pane process exited (retained dead pane) | `down` | `pane process exited` |
| A pane report younger than 30 s | the reported state | `pane_report` (`local_demo` in the demo) |
| Pane in copy mode or another mode | `unknown` | `pane in mode` |
| Recognized agent | from the screen rules | a rule ID, `snapshot unavailable` if the capture failed |
| A known shell, terminal tool or dashboard (`kind` `terminal`) | `unknown` | `terminal process` |
| Anything else | `unknown` | `unrecognized process` |

That result is the pane reading (`pane_state`). An optional activity feed is then applied on top of it, and can only veto idleness or add activity, never establish readiness: background jobs above 0 make any state except `blocked` and `down` `working`, and with the feed on, an `idle` pane without a fresh count reads `unknown`. Every reader (list, sidebar, board, Home, desk rail, inbox, wait, machines, Flow) uses this combined state. The feed format is in [cli.md](cli.md#activity-and-the-read-only-desk). <!-- src/mux.rs:434-504, src/mux/home/activity.rs:86-156 -->

Screen rules come from 22 TOML manifests compiled into the binary (`src/detect/manifests/`), adapted from Herdr v0.9.5. Each manifest has prioritized rules with `contains`, `regex` and `line_regex` matchers, `all`/`any`/`not` gates, and a screen region (whole screen, OSC title, bottom or top N lines, around the prompt marker, inside or above the prompt box). Rules are sorted by priority and the first match wins. Manifests load lazily, with limits on rules (128), gate depth (8), gates (512) and matchers (1024 total, 512 characters each). <!-- src/detect/manifest.rs:1-4, 112-232 -->

KOVAN's changes to the Herdr engine:

- Only bundled manifests are read. Nothing is loaded from disk or the network, and results contain a rule ID, never screen text. <!-- src/detect/manifest.rs:1-4, src/detect/mod.rs:110-111 -->
- Progress bar: the scan also reads tmux's OSC 9;4 state (`pane_pb_state`, `pane_pb_progress`) and gives it to the manifest's `osc_progress` rules as `4;3` (indeterminate), `4;1;N` (normal), `4;2;N` (error) or `4;4;N` (paused). It competes at each rule's own priority, like the title, and is part of the reading cache. A hidden bar is passed as no evidence, because tmux reports `hidden` for a cleared bar and for a pane that never set one. So progress can add `working` or `blocked` (Kiro, Qwen, Letta) and can never establish `idle`: the Claude and Grok idle-progress rules stay unreachable, and so does Grok's `4;1;-1`, which tmux does not store. A bar left behind by a program that stopped without clearing it keeps the pane `working` until tmux or a later OSC 9;4 sequence clears it; the bar never makes a pane `idle`, so the failure mode is a false `working`, accepted for 0.9 (merge decision 2026-12-19). <!-- src/detect/mod.rs:165-200, src/mux/cache.rs:46 -->
- No implicit idle: Codex's catch-all title rule and Cline's default working rule return `unknown`. Rules marked `skip_state_update` (transcript viewers) return `unknown`. <!-- src/detect/manifest.rs:214-225 -->
- A busy progress bar does not hide a dialog: for any agent, when a reading is `working` only because of the bar, the blocking dialog or transcript viewer read without the bar stands. Like the title rule below, this is checked after the manifest, so it holds whatever priority a manifest gives its progress rule. <!-- src/detect/mod.rs:245-265 -->
- A busy title does not hide a dialog: for Claude, Codex, Qwen, Hermes and Amp, a screen showing a blocking dialog or transcript viewer overrides a "working" title. <!-- src/detect/mod.rs:150-254 -->
- Codex is `idle` only for an untouched composer with a recognized footer, and `done` only for its "Goal achieved" footer. A scroll marker (`↓ Back to bottom`, `Earlier messages available`) in the last 12 lines makes it `blocked` (`codex_scrolled`), because the visible composer may be old. An `esc to interrupt` hint or a `• Working (… esc to interrupt)` timer next to the prompt, or `Pursuing goal (…)` in the live footer, makes it `working` (`codex_active_footer`, `codex_pursuing_goal`). A line that only ends in a duration, such as `passed (12s)`, is not activity: unless its final timer carries the `to interrupt` hint it reads `unknown` (`ambiguous_elapsed_summary`). An untouched composer with a recognized footer below it refines that to `idle` or `done` only when the duration line is not in the status row (the first line above the composer that is not a `↳` queued message or a separator rule), or when its label ends in a completion word (`finished`, `completed`, `succeeded`, `failed`, `passed`). Any other timer line in the status row, such as `• Running tests (12s)`, may be a live status whose hint is hidden or did not fit and stays `unknown`. The hint counts only inside a timer that ends the line (blanks and a ` · …` status suffix may follow), not earlier on the line. Every line of the block the timer rule matched is read, so a finished summary above a live status does not hide it: one live timer makes the screen `working`. A matched block in which no line parses as a timer line reads `unknown` (`codex_unparsed_timer`) and, like the next case, is never refined to `idle`. Codex's own `• Working (12s)` status without the hint is never `idle`: it reads `unknown` (`codex_hintless_working_timer`) even above an untouched composer, and `working` only while the title shows Codex's spinner (`osc_title_working`) or a `↳` queued message sits between it and the composer (`codex_active_footer`). A `↳` queued message directly above the composer is never `idle`: it reads `working` (`codex_active_footer`) under a timer with the interrupt hint or under `Working (12s)`, and otherwise `unknown` (`codex_queued_input`), including under a bare duration such as `• Ran cargo test (12s)`. <!-- src/detect/manifest.rs:181-251, 266-291 --> <!-- src/detect/mod.rs:240-431 -->
- Setup requires input. An anchored Codex sign-in selector or a Claude theme chooser with its navigation footer produces `blocked`, even if a busy marker is present. A mention of login or a theme in ordinary output is insufficient.
- One Gemini selector is tightened so ordinary words in a draft cannot read as an approval prompt. <!-- src/detect/manifest.rs:155-168 -->

Apart from Codex's "Goal achieved", `done` only comes from a pane report.

A per-process cache keeps the classification, never the screen, keyed by server, session, window, pane, pane PID and agent. An entry is reused for up to 800 ms while tmux's pane output generation and the pane title are unchanged. The cache holds at most 512 entries and is cleared when full. <!-- src/mux/cache.rs:1-243 -->

## Data and journals

Two locations hold files. Nothing else is written outside tmux.

| Path | Contents |
| --- | --- |
| `$XDG_STATE_HOME/kovan/` if that variable is an absolute path, else `$HOME/.local/state/kovan/` | `handoffs.json` (handoff journal), `flow-v1.json` (Flow ledger) and `workspace-v1-*.json` with `workspace-v1-*.agents` ([layout checkpoints](workspace-recovery.md)) <!-- src/mux/journal.rs:65-77, src/mux/machines/flow.rs:276-311 --> |
| `$XDG_RUNTIME_DIR/kovan/` if absolute, else `$HOME/.cache/kovan/` | An empty directory used as a launch lock for sidebars and sessions (4-second wait), and one `desk-PID` lock directory per tmux server with an open desk <!-- src/mux.rs:395-419 --> |

KOVAN only reads the optional activity feed (`KOVAN_ACTIVITY_FILE`, or `lib/kovan/activity.toml` under the installation prefix and the JSON file it names). It never writes either.

KOVAN writes private state through synced temporary files and atomic replacement. Writers wait up to one second for the shared directory lock. Flow and handoff operations release it before terminal queries and validate the saved snapshot again before committing. Flow retries a conflicting mutation up to three times. Accept and restore persist intent first and hold a separate claim for that handoff during the tmux write. A competing operation on the same record fails immediately. After a crash, inspect history and retry the same acceptance if necessary.

Records are never deleted. `history` shows every record, including after the tmux server has exited.

### Handoff journal format

`handoffs.json` is one JSON array of records plus a trailing newline. Fields are listed in [json-api.md](json-api.md#handoff-record). Every record is validated on read: pane IDs numeric, ID `h` followed by digits, task ≤ 120 and note ≤ 1000 printable characters, session ≤ 256, stage from the four known values, and any `transfer` part re-validated. One invalid record makes the whole journal unreadable instead of silently skipping it. <!-- src/mux/journal.rs:95-111 -->

A record binds its destination to `target`: the server's `PID:START_TIME`, the session ID, the window ID and the pane's process ID. A record ID is `h` + Unix milliseconds + a 6-digit sequence number.

### Handoff states

<!-- src/mux/journal.rs:30-50, 366-532 -->

```mermaid
stateDiagram-v2
  [*] --> pending: handoff, or machine-receive (transfer)
  pending --> assigning: accept (intent saved first)
  assigning --> accepted: title written and read back
  assigning --> assigning: write failed or interrupted, run accept again
  pending --> cancelled: cancel
  assigning --> cancelled: cancel
  accepted --> [*]
  cancelled --> [*]

  state "restore ID %TO" as R
  [*] --> R: copy of an accepted or restored record, parent = ID
  R --> restored: pending, assigning, then title written in the same command
  restored --> [*]
```

- **pending**: stored. The destination pane must stay the same server, session, window and process, and stay without a task.
- **assigning**: the intent was saved before tmux was touched. tmux and a file cannot share a transaction, so a crash at this point is repaired by running `accept` again. If the pane already shows exactly the recorded title, the record is closed without a second write. <!-- src/mux/journal.rs:495-525 -->
- **accepted** / **restored**: the title was written with `set-option -po` (tmux's no-overwrite flag, which also guards concurrent accepts) and read back. A restored record has a `parent`.
- **cancelled**: closed without touching a pane. Allowed from `pending` and `assigning`.

`inbox` shows `pending` and `assigning` records as `pending` items.

### Flow ledger

`flow-v1.json` holds `{workers, jobs, quiet}` for all projects of the user. A job's `events` array is its thread. `read` keeps a per-recipient cursor, and `mail` returns events addressed to a name above its cursor. <!-- src/mux/machines/flow.rs:49-108, 377-392 -->

Job states and who may move them (`origin` = submitter, `worker` = assigned worker, `reviewer` = anyone else except `system`): <!-- src/mux/machines/flow.rs:142-273 -->

| From | Action (actor) | To | Event kind |
| --- | --- | --- | --- |
| — | `submit` (origin) | `waiting` | `submitted` |
| `waiting` | dispatch during `submit`, `retry`, `tick` (system) | `recorded` | `recorded` |
| `recorded` | `seen` (worker) | `seen` | `seen` |
| `seen` | `accept` (worker) | `accepted` | `accepted` |
| `recorded`, `seen` | `decline` (worker) | `declined` | `decline` |
| `accepted` | `started` (worker) | `running` | `started` |
| `running` | `heartbeat` (worker) | `running` | none (lease renewed) |
| `running` | `ask` (worker) | `needs_input` | `question` |
| `needs_input` | `answer` (origin) | `running` | `answer` |
| `accepted`, `running` | 300 s without heartbeat, at the next action or `tick` | `uncertain` | `stalled` |
| `waiting`, `recorded`, `seen`, `accepted`, or `uncertain` never started | `cancel` (origin) | `cancelled` | `cancel` |
| `running`, `needs_input`, `uncertain` | `cancel` (origin) | `cancelling` | `cancel` |
| `cancelling` | `stopped` (worker) | `cancelled` | `stopped` |
| `running`, `needs_input`, `uncertain` | `result` (worker) | `result` | `result`, then `subject` with `--subject` |
| `cancelling`, `cancelled` | `result` (worker) | `cancelled` | `late_result`, then `subject` with `--subject` |
| `result` | `verify` (reviewer) | `verified` | `verified` |

A worker slot is held in `recorded`, `seen`, `accepted`, `running`, `needs_input`, `uncertain` and `cancelling`. Dispatch picks, in submission order, an enabled worker of the same project and skill that is not the origin and holds no slot. Its pane must have been observed within the last 5 seconds, be idle, have no task title, and show a recognized empty Codex or Claude composer. The pane is checked a second time right before assignment. <!-- src/mux/machines/flow.rs:321-375, 430-465 -->

## Refresh model and latency

Snapshots are the source of truth. Wake-ups only shorten the wait for the next snapshot.

| Surface | Refresh | Worst-case delay of a change |
| --- | --- | --- |
| Sidebar | A scan every 300 ms when quiet. A title change wakes a scan right away (bursts coalesced over 18 ms). At most 20 scans per second (50 ms floor). The watcher refreshes its window filter every 3 s. <!-- src/sidebar.rs:697-719, src/watch.rs:13-14, 124-159 --> | about 300 ms plus scan time for output-only changes, under 100 ms for title changes |
| Desk rail | Every 2 s, plus right after a selection. <!-- src/rail.rs:580-598 --> | 2 s |
| Machine desk | One thread per endpoint, every 2 s after the previous reply. The roster every 5 s. <!-- src/mux/machines/desk.rs:121-136, src/mux/machines/roster.rs:122-137 --> | 2 s plus the round trip, up to 7 s |
| Board | 1 s after the previous scan finished. <!-- src/board.rs:423-457 --> | 1 s plus scan time |
| Home | Every 3 s. <!-- src/mux/home.rs:587-598 --> | 3 s |
| Flow desk | Every 2 s, or **r**. | 2 s |
| `flow watch` / `serve` | Once per second. | 1 s |
| `wait` | Every 100 ms. | 100 ms. Shorter states can be missed |

Fixed time limits: tmux query 3 s; endpoint exchange 7 s (SSH `ConnectTimeout=4`, `ServerAliveInterval=5`, `ServerAliveCountMax=2`); pane report validity 30 s; activity observation age 30 s; classification cache 800 ms; Flow observation age 5 s; Flow lease 300 s; launch lock 4 s.

## Security model

KOVAN treats window names, pane titles, commands, labels, task titles, notes, screen text and remote replies as hostile input.

- **No shell.** Every external program (core, `ssh`, `gh`, `git`, `python3`, `mesh-list`) is started with `std::process::Command` and an argument vector. Commands that tmux starts in a pane are passed as several argv elements, which tmux runs directly without a shell. <!-- src/mux.rs:107-109, 283-301 -->
- **Option values cannot become flags.** User text goes to tmux after `--` (`set-option -p -t TARGET -- KEY VALUE`). <!-- src/mux/tasks.rs:251-253, src/mux/journal.rs:239-240 -->
- **Targets are numeric.** Every pane, window and session target KOVAN builds comes from IDs checked with `valid_id` (`%`, `@`, `$` followed by digits only). A machine pin must re-encode to exactly the input. Names are never used as targets, except `=NAME:` after the name passed the session-name rule. <!-- src/mux.rs:84-86, src/mux/machines.rs:110-128 -->
- **Text is cleaned for the terminal.** tmux replaces C0 controls in every free-text field before it reaches KOVAN. Every terminal renderer drops control characters and bidirectional overrides and isolates. Inbox, fleet, machines and flow output replace control, line separator and bidirectional characters with U+FFFD. <!-- src/mux.rs:315-322, src/sidebar.rs:88-110, src/rail.rs:47-70, src/mux/inbox.rs:12-24 -->
- **Stored text is validated.** Handoff notes, task titles, Flow text and stages must be printable, within length limits, and free of control and bidirectional-override characters. A handoff title may not end in `;` (tmux's command separator). <!-- src/mux/journal.rs:133-142, 413, src/mux/machines.rs:528-546, src/mux/machines/flow.rs:43-48 -->
- **HTML is escaped.** `fleet --html` escapes `&`, `<`, `>`, uses only validated host labels and fixed state names as markup, and declares `Content-Security-Policy: default-src 'none'` (inline styles only) in a meta tag. <!-- src/mux/fleet.rs:54-70, 111-131 -->
- **SSH carries no operator text on its command line.** Only fixed verbs, validated server names and numeric pins appear after `--` and the host. Notes, titles and Flow arguments travel as JSON on stdin. Host and `program` values are restricted to safe characters, and SSH runs in batch mode. <!-- src/mux/machines.rs:253-295, src/extras.rs:4-17 -->
- **Bounded input.** stdin screens ≤ 1 MiB, proposals ≤ 32 KiB, Flow requests < 16 KiB, endpoint replies and snapshots ≤ 4 MiB, machines file < 64 KiB, groups file ≤ 256 KiB. The machines file, transfer proposals, receipts and pane pins reject unknown fields.
- **Identity before action.** `wait`, `accept`, `transfer`, `machine-join` and Flow assignments recheck server PID and start time, session, window, pane and pane PID right before acting, and stop on any difference. <!-- src/mux/wait.rs:79-238, src/mux/machines.rs:235-247 -->
- **Private, link-free storage.** See [Data and journals](#data-and-journals).
- **Own sockets only.** `-S` takes an absolute path whose directory belongs to the caller with no group or other write access. An existing path must be a socket owned by the caller. <!-- src/mux.rs:748-771 -->
- **Activity can only veto.** The feed can mark a pane busy or undecided, never ready. It must match the exact socket, be at most 30 seconds old and list each session and window once. A managed socket is opened read-only by the desk, Home and the machine desk. <!-- src/mux/home/activity.rs:1, 196-208 -->
- **No authentication between labels.** Worker, origin, reviewer and machine names are routing labels inside one OS account. They do not prove separate identities. <!-- src/mux/machines/flow.rs:1-2 -->

## Failure and recovery

| Failure | Behaviour |
| --- | --- |
| Shared or detached source server | The default desk reads pane metadata without attaching, preserving window geometry and input routing. |
| Activity feed missing, stale or for another socket | Idle panes read `unknown` (`activity_unavailable`). Flow assigns nothing to them. Panes in other states keep their reading. |
| Nobody attached to the source server | `kovan desk` shows the rail only and attaches nothing, so detached windows keep their size. |
| Pane screen cannot be captured | `unknown` with `snapshot unavailable`. `inbox` counts it as an error, so the result is never reported as complete. |
| Title watcher fails or the server lacks the feature | The watcher stops. The 300 ms polling continues. |
| Crash during `accept` | The record stays `assigning`. Run `accept` again: it writes the title, or closes the record if the title is already there. |
| Journal save fails after the pane changed | Error `history save failed (...); inspect task before retrying`. Inspect the pane and `history` first. |
| Destination changed, pane closed, task present or another open handoff | `accept`, `restore` and `transfer` are refused. The record is unchanged. |
| Lost transfer receipt | Repeat with the same `--id`. Identical content returns the stored receipt. |
| Lost `flow --via` reply | `delivery unconfirmed`. `show ID` on the same coordinator, then replay the identical command, also when it shows nothing: a request can still arrive after the look. Submissions and results are idempotent; a second `started` is refused, then look again. |
| Worker goes silent | After 300 s without a heartbeat, the next `tick` (or action) moves the job to `uncertain`, posts one `stalled` event to the origin and keeps the slot. There is no automatic retry. |
| Endpoint unavailable | `machines` prints `online: false`, exits 1. The machine desk shows "Connecting…" until the first probe returns, then "No connection" if it failed, and keeps polling. It never routes a selection to another host. |
| Desk layout altered | The rail stops with `Unexpected desk layout` or `view changed` instead of switching the wrong client. |
| `start` on a name taken by a foreign session | Refused. A managed session whose panes all exited gets a new shell. A demo is repaired. |
