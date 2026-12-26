[KOVAN](../README.md) / [Documentation](../README.md#documentation) · [Türkçe](tr/troubleshooting.md)

# Troubleshooting

Find your symptom or the exact error text below. KOVAN prints errors as `kovan: MESSAGE` on stderr and exits with status 1, except `wait`, which uses 124 for a timeout.

Before you change anything in a running session, collect four facts: `kovan --version`, the server (`-L NAME` or `-S SOCKET`), the exact session name and the pane ID. From a second shell:

```sh
kovan -L kovan -t studio list
kovan -L default -t work list
```

- `kovan -L kovan -t studio list`: a managed session named studio
- `kovan -L default -t work list`: a session on your ordinary tmux server

Keep that output private if it contains real project names.

| Area | Jump to |
| --- | --- |
| Focus and typing | [Cannot type](#i-can-see-a-terminal-but-cannot-type) · [Sidebar disappears](#the-sidebar-disappears) · [Text too small](#text-is-too-small) |
| Desk | [Desk does not start](#the-desk-does-not-start) · [Groups file errors](#groups-file-errors) |
| States | [Agent looks idle or unknown](#an-active-agent-looks-idle-or-unknown) |
| Commands | [Sessions and targets](#session-and-target-errors) · [Tasks and lanes](#task-and-lane-errors) · [Wait and inbox](#wait-or-inbox-returned-an-error) |
| Coordination | [Handoff errors](#handoff-errors) · [Interrupted handoff](#interrupted-handoff) · [Flow errors](#flow-errors) · [Machines](#machine-errors) |
| Setup | [Build and install](#build-and-install-problems) · [Browser, SSH, snapshots](#browser-ssh-and-snapshot-problems) |

## I can see a terminal but cannot type

1. **You are in a preview.** The heading says *Preview / read only*. Press **Enter** or **o** to open the pane. A preview ignores ordinary typing on purpose.
2. **The desk is in monitor mode.** Use `kovan desk --interactive` for a personal server. Each `[[machine]]` entry defaults to monitoring. Set `input = true` only for a personal endpoint where you intend to type. Managed endpoints always refuse interactive joins.
3. **The desk rail has focus.** Press **F10** to return to the terminal on the right. **F9** goes back to the rail.
4. **The sidebar has focus.** In the sidebar, **▌** marks the selection and **▸** the active pane. Press **Enter** to focus the selection, or **Tab** to return to the previous pane. **Esc** dismisses search and help.
5. **The pane is in tmux copy mode.** Leave it with your configured binding (by default **q** or **Esc** in copy mode).
6. **The pane is DOWN.** tmux kept the pane, but no process is left to receive input.
7. **It is a demo example.** Examples respond only to **Enter**, **Tab** and **q**. Test typing in an ordinary shell. Never type a diagnostic command into a real agent prompt.

## The sidebar disappears

| Symptom | Cause | Fix |
| --- | --- | --- |
| Home attaches without a rail | You selected a personal `kovan` or `kovan-demo` workspace | Use `kovan -L kovan desk` to monitor |
| A new window has no sidebar | Sidebars belong to one window | Run `kovan open` in that window |
| The sidebar closed after **Esc** | With no search and Needs You off, **Esc** closes the sidebar | Run `kovan open` again, as the closing message says. In a demo, **Tab** in an example reopens it |
| The sidebar is gone and did not come back | It was closed or its pane was killed. KOVAN does not reopen it on its own | Run `kovan open` in that window, or `kovan start NAME` from a regular terminal. A session made by `kovan start` shows **kovan open  Sidebar** in its status bar while the current window has none |

## The desk does not start

| Message or symptom | Cause | Fix |
| --- | --- | --- |
| `Run desk from a regular terminal outside tmux` | `TMUX` is set, or stdin or stdout is not a terminal | Open a new terminal window and run the desk there, not inside tmux and not through a pipe |
| `Widen terminal to 60 columns for desk` | The window is narrower than 60 columns | Enlarge the window or reduce the font size |
| `No live pane. Start a shell first.` | The server has no live pane | Start a session first, for example `kovan start` |
| `Exit copy mode first` | The starting pane is in copy mode | Leave copy mode in that pane, then retry |
| `Pane moved or closed` · `Process exited` | The selected pane changed between listing and opening | Select it again in the rail |
| `tmux list-panes failed; check session, target and socket` | No tmux server is listening on that name | Check `-L` / `-S`. `kovan desk` without them reads the `default` server |
| `A KOVAN desk is already open for this server` | Another desk of yours holds the lock for this tmux server | Use the open desk, or close it with **q** first. One desk per server |
| `Managed desks are read-only. Use the authorized input client.` | `desk --interactive` on a socket managed by `KOVAN_ACTIVITY_FILE` or `lib/kovan/activity.toml` | Use `kovan desk` to watch. Type through the input client that the feed's owner provides |
| `no grant file at PATH; each installation has its own` · `no machine-operator.toml in lib/kovan of this installation` | KOVAN was installed in another folder, and `operator.toml` or `machine-operator.toml` stayed in `lib/kovan` of the older one | Copy the file with `cp -p` to the place that the message names. `kovan snapshot --operator` on that computer prints the whole path |
| The rail opens without a terminal on the right | Normal monitor mode | On a personal server use `desk --interactive` for a live terminal |
| `Missing server identity` · `Missing runtime directory` · `Invalid desk directory` | The desk lock could not be created: no server PID, neither `XDG_RUNTIME_DIR` (absolute) nor `HOME` set, or the lock path is not a directory | Set `XDG_RUNTIME_DIR` or `HOME`, and check `$XDG_RUNTIME_DIR/kovan/` |
| `Waiting for terminal` · `Ambiguous client` · `Unexpected desk layout` | The private desk layout was changed from outside | Close the desk with **q** and start it again |
| `KOVAN desk closed unexpectedly` | The desk's private tmux server exited with an error | Retry. If it repeats, check `make core` and the [binary layout](getting-started.md#build-a-matching-pair) |
| Read: … at the bottom of the rail | The rail could not read the source server | Check that the source server still runs. **r** retries |
| Open: … at the bottom of the rail | The chosen pane moved, closed or entered copy mode | Choose it again, or leave copy mode first |
| `machine desk needs 60 columns` · `start the machine desk outside tmux` | Same as the local desk, for `desk --machines` | As above |

## Groups file errors

| Message | Cause | Fix |
| --- | --- | --- |
| `expected [[group]] entries with name, session and optional windows` | Invalid TOML, a missing `name` or `session`, or an unknown key | Use only `name`, `session` and `windows`. See the [format](desk.md#groups-file) |
| `use a distinct, non-empty name for each group` | Two groups share a name, a name is blank or contains control characters, or `session` is empty | Rename the duplicate and fill in `session` |
| `workspace file is too large` | The file exceeds 256 KiB | Split or shorten it |
| A group is missing from the rail | No pane matched it. Window names must match exactly, and earlier groups take panes first | Check with `kovan home --groups FILE --json` |
| Edits are not shown | The file is read when the desk starts | Close the desk and open it again |

## Text is too small

Use your terminal's own zoom first. In GNOME Terminal: **Ctrl + plus**, **Ctrl + minus**, **Ctrl + 0**. The on-screen **[−] Reset [+]** buttons appear only on a local GNOME Terminal under X11, with `gdbus`, `xprop` and `xdotool` installed and enough width. An inherited SSH connection hides them even on a local display. When they are unavailable, **+**, **-** or **=** in the sidebar or desk rail shows the native shortcuts instead.

## An active agent looks idle or unknown

| Symptom | Cause | Fix |
| --- | --- | --- |
| **SHELL** for a running agent | A wrapper hides the agent's process name | Set `tmux set-option -p @kovan-agent NAME` in the pane, then relaunch |
| **UNKNOWN** | Copy mode, an unreadable screen, or no detection rule matched | Leave copy mode. Reproduce with a small redacted screen: `kovan classify --agent codex < screen.txt` |
| A state that is out of date | A fresh `kovan report` overrides the screen for 30 seconds | Run `kovan report clear` inside that pane |
| `unrecognized agent` from `report` | The name is not one of the known agents | Use the agent's canonical name, such as `claude`, `codex` or `gemini` |
| `expected working, blocked, done or idle` | Invalid report state | Use one of those four, or `clear` |
| `run this command in the relevant tmux pane` | `report` ran outside tmux, or with `-L` / `-S` | Run it inside the pane it describes, without a socket flag |
| `screen exceeds 1 MiB` | `classify` input is too large | Send only the visible screen |
| Codex reads **BLOCKED** although nothing asks | The Codex view is scrolled up (`↓ Back to bottom`, `Earlier messages available`), so the visible prompt may be old (`codex_scrolled`) | Return to the bottom in that pane |
| An idle pane reads **WORKING** | An [activity feed](cli.md#activity-and-the-read-only-desk) reports background jobs for that window (`state_source: background`). The rail shows a JOBS badge | Expected. `pane_state` keeps the terminal reading |
| An idle pane reads **UNKNOWN**, the rail shows `◇` or `?` before the name | The feed is on but has no row for that window (`unmapped_worker`), or is missing, older than 30 s or for another socket (`activity_unavailable`) | Publish a fresh observation for that session and window, or unset `KOVAN_ACTIVITY_FILE` on a personal server |
| `?` after a name, **UNKNOWN** | An idle title without a confirmed empty composer (`idle_title_without_empty_composer`) | Open the pane and look. KOVAN does not treat a title alone as ready |

## Session and target errors

| Message | Cause | Fix |
| --- | --- | --- |
| A new window opens in a folder that has been deleted, or in none | tmux finds the folder of a new pane only while the folder exists in which its **server** was begun. KOVAN begins its own server in `/`. A server that you began yourself, or that an older KOVAN began, can stand in a folder that is gone by now | Type `cd` to go where you want to work. For good, end the sessions of that server when you can, and start again. `kovan launch` finds its folder on every server |
| `target session not found` | No session with that exact name on that server | See the session names with `kovan -L NAME inbox --all --json`, and check the server name |
| `this command does not take -t SESSION` | `-t` used with a command that does not take it, such as `start`, `flow` or `machines` | Remove `-t`. `start` and `remote` take the session name as an argument |
| `missing socket` · `missing target session` | `-L`, `-S` or `-t` without a value | Supply the value. Order is `kovan [-L NAME \| -S SOCKET] [-t SESSION] COMMAND` |
| `expected an absolute local socket path` · `use a socket in your own directory without group or other write access` · `expected a socket owned by this user` | `-S` was relative, sits in a shared or foreign directory, or points to something that is not your socket | Use an absolute socket path in a private directory you own, such as tmux's own `/tmp/tmux-UID/` |
| `choose a 1–48 character session name with letters, digits, - or _` | Invalid session, project or worker name | Use ASCII letters, digits, `-` and `_`, not starting with `-` |
| `already inside tmux; use kovan open in this window` | `kovan start` ran inside tmux | Use `kovan open`, or run `start` from a regular terminal |
| `start requires a terminal; use start --detach for headless use` | `start` ran without a terminal | Add `--detach` in scripts |
| `name already in use by an unmanaged session` | A session with that name exists but was not created by KOVAN | Choose another name, or attach to that session with tmux |
| `server exited unexpectedly`, from `tmux` itself inside a session of KOVAN | The `tmux` on PATH is older than the one that KOVAN brings and cannot talk to its server, for example 3.4 of Ubuntu 24.04. Nothing has ended | Use KOVAN's own: `~/.local/lib/kovan/tmux set-option -p @kovan-name reviewer`. With the Ubuntu package it is `/usr/lib/kovan/tmux` |
| `home requires a terminal; use list for JSON` | Home ran through a pipe | Use `kovan list` or `kovan home --groups FILE --json` in scripts |
| Home shows *Could not read sessions.* | No session was found and at least one server answered with an error other than "no server running" | Check the socket and the tmux core (`make core`). Press **r** to retry |
| Home shows *No local sessions yet.* | No server is running on the scanned sockets | Press **w** for a shell, **d** for the demo or **s** for SSH |
| `Use a regular terminal to attach. You are already inside tmux.` | Opened a pane from Home inside tmux | Run Home from a regular terminal |
| `Pane in copy mode. Exit copy mode in its terminal first.` | The pane chosen in Home is in copy mode | Leave copy mode in that pane |
| `tmux client timed out` | The tmux server did not answer in time: 10 seconds for a person, 3 for a script that reads | The computer is very busy, or the server stands still. Look at its load, then try again |
| `demo is incomplete; press q in a remaining example before reopening` | A previous demo is half closed | Press **q** in the remaining example, then run `kovan demo` again |

## Task and lane errors

| Message | Cause | Fix |
| --- | --- | --- |
| `use a pane ID such as %2` | The pane ID has no `%` or is not numeric | Copy the `id` field from `kovan list` |
| `live pane not found in this session` | The pane is in another session, closed, or a sidebar | Add `-t SESSION`, or list again |
| `choose todo, doing, review, done or auto` | Invalid lane | Use one of those five |

## Wait or inbox returned an error

| Message or exit | Cause | Fix |
| --- | --- | --- |
| Exit 124, `"timed_out": true` | The deadline passed before a requested state matched | Check the state in the JSON. Increase `--timeout-ms` only if the target is still right |
| `choose distinct states from idle, working, blocked, done, down, unknown` | An invalid or repeated state in `--until` | Use only those six states, each once |
| `expected a numeric pane ID such as %2` | Invalid pane ID | Copy it from `kovan list` |
| `wait target is no longer available` | The pane vanished (closed, not retained) | List again. Never retry against a recycled ID |
| `wait target was replaced or moved` · `wait target changed during observation` | The pane ID now points to a different process or window | List again and wait on the new ID |
| `wait requires a non-sidebar target` | The ID is a KOVAN sidebar | Wait on the agent pane instead |
| `choose either -t SESSION or --all` | `inbox` was given both | Use one scope |
| `inbox incomplete; see report for unavailable reads` | One session could not be read. The rows printed are still valid | Check `complete` and `errors` in the JSON before acting |
| `review overdue` on a pending handoff | The request is four hours old or more (`needs_review: true`) | Read it with `kovan history ID`, then accept or cancel it. KOVAN never closes it for you |

A retained dead pane can satisfy `--until down`. Wait observes the current state at each poll and can miss short transitions between polls.

## Handoff errors

| Message | Cause | Fix |
| --- | --- | --- |
| `assign a source task and choose an unassigned destination` | The source has no task title, the title ends in `;`, or the destination already has a task | `kovan task %FROM "TITLE"` first. Clear the destination with `kovan task --clear %TO` only if that is intended |
| `choose distinct panes and a short printable note` | Same pane twice, or a note that is empty, over 1000 characters or contains control characters | Fix the arguments |
| `stage must be discover, build, verify or decide` | Invalid `--stage` | Use one of those four. The default is `build` |
| `destination already has a pending handoff` | An open request already targets that pane | Accept or cancel it first (`kovan inbox` shows it) |
| `expected a live pane in this session outside copy mode` | A pane closed, is in copy mode or is in another session | List again. Use `-t SESSION` from a second shell |
| `handoff not found` | Wrong ID, or `history` filtered by a different session | Run `kovan history` with no `-t` to see all records |
| `handoff is already closed` | The request was accepted, cancelled or restored already | Nothing to do. Read `kovan history ID` |
| `wrong server or session` | `cancel` ran against a different server or session than the record | Run it with the original `-L` and `-t`, or bare `kovan cancel ID` if that server is gone |
| `destination changed or already has a task` | The destination process changed or got a title after the proposal | Read the record, then create a new handoff to the right pane |
| `… Inspect history ID before retrying` · `task write could not be confirmed; inspect the destination` | The title write to tmux failed midway | See [Interrupted handoff](#interrupted-handoff) |
| `history save failed (…); inspect task before retrying` | The journal could not be written | Check disk space and the permissions below |
| `invalid handoff directory` · `invalid handoff record` | The state directory or journal has the wrong type or permissions, or is corrupt | Stop writing. See [Data and journals](architecture.md#data-and-journals) |
| `set HOME or XDG_STATE_HOME` | Neither variable gives an absolute path | Set one of them |

## Interrupted handoff

Read `kovan history ID` first. If the record says *assigning*, look at the bound destination. Retry `kovan accept ID` on the original session only when the destination is empty or already shows the proposed title. A successful acceptance cannot be repeated. A different task on the destination blocks the update. Leave it in place until you resolve the conflict.

If the server disappeared, use bare `kovan cancel ID` to close an obsolete open request. Use `kovan restore ID %7` on a new, unassigned pane to restore a recorded title. The restored record links to the old one. Cancellation never removes an already-written task. History filters by the recorded session name, including after a rename.

For a permissions or malformed JSON error, keep the original journal and stop writing until it can be recovered. The journal is `$XDG_STATE_HOME/kovan/handoffs.json`, or `~/.local/state/kovan/handoffs.json`. The directory must be private (0700) and the file 0600. Do not post the file in a public issue: it contains your notes.

## Flow errors

All [Flow](flow.md) commands print JSON on success. These are the errors you are most likely to see.

| Message | Cause | Fix |
| --- | --- | --- |
| `no live pane` | `enroll` got a pane ID that is not live on that server | Use `-L` / `-S` for the right server and an ID from `kovan list` |
| `worker has an active task` | Re-enrolling a worker that still holds work | Finish, cancel or stop that task first |
| `reserved worker name` · `reserved origin` | `system` is reserved | Pick another name |
| `unknown worker` · `unknown task in project` | Wrong name, ID or project | Check `kovan flow PROJECT status` |
| `wrong attempt` | The attempt number does not match the task | Use the `attempt` field from `show ID` |
| `wrong actor, arguments or task state` | The action is not allowed for that actor in the current state, for example `started` before `accept`, or `verify` by the worker or origin | Read `show ID`. Only the worker records progress, only the origin answers and cancels, only a third name verifies |
| `missing worker start` | A result before `started` | Record `started` first |
| `conflicting result` · `request ID conflict` · `conflicting retry` | A replay with different content under the same ID | Use the original arguments, or a new ID |
| `retry requires the origin and a closed unsuccessful attempt` | `retry` on open or successful work, or by someone else | Retry only after decline, cancellation or a verified failed or partial result |
| `worker changed` · `worker no longer idle or permitted` | The worker's pane changed, or is no longer an empty agent prompt | Check the pane. Re-enroll if it was replaced |
| `worker paused` | The worker was paused | `kovan flow PROJECT resume NAME` |
| `choose 1 to 3600 seconds` · `expected UTC hours 0 to 23` | Invalid `watch` / `serve` duration or `quiet` hours | Fix the number |
| `serve requires an enrolled inventory worker` | `serve` named a worker without skill `inventory` | Enroll a separate pane with skill `inventory` |
| `no such notification` | `read` with a sequence number not addressed to that name | Use a `seq` from `mail NAME` |
| `expected private state directory` · `expected private ledger` | The state directory or `flow-v1.json` is readable by others | Restore 0700 / 0600 permissions |
| `delivery unconfirmed; inspect the same task ID before retrying` | A `--via` request got no matching reply | Run `show ID` through the same coordinator before you retry |
| `this step is recorded already; look with show` · `coordinator refused request: repeated` | You have sent this step before and its reply was lost. It counts once | Read `show ID` and go on from the state it shows |
| `coordinator refused request` · `unknown coordinator` | The remote coordinator rejected the action, or the name is not in the machines file | Run the same action locally on the coordinator to see the error. Check the machine name |
| `focus is local only` | `jump` through `--via` | Run `jump` on the coordinator itself |

## Machine errors

Configuration and recovery for machines are covered in [Machine desk](machines.md#failure-semantics). Common messages:

| Message | Cause | Fix |
| --- | --- | --- |
| `invalid machines TOML` · `configure 1–16 machines` | Malformed file, or zero or more than 16 endpoints | Fix the file |
| `one or more machines unavailable` | At least one endpoint did not answer. The others are still listed | Check `online` per machine in `machines FILE --json` |
| `incompatible endpoint` | The remote KOVAN uses a different protocol version | Install the same version on both ends |
| `use the machine/pin value from machines FILE` · `unexpected target` | `transfer` was given something other than the full first-column target | Copy the target from `kovan machines FILE` |
| `source changed or unavailable` · `target moved, closed or unavailable` | A pane changed after you listed it | List again and use the new targets |
| `expected an absolute SSH config path` | `KOVAN_SSH_CONFIG` is relative | Use an absolute path to a configuration you trust |
| `read-only roster` | You selected a `--mesh` roster row | Roster rows cannot be opened |

## Build and install problems

| Symptom | Cause | Fix |
| --- | --- | --- |
| `Missing TOOL. This preview builds from source.` | The installer did not find a tool it needs. Nothing was installed | [Prepare the computer](install.md#install-from-source), then run the same command again |
| `Rust 1.89 or newer is required. Update the active toolchain and retry.` | The Rust on PATH is older, for example Ubuntu's own | Install Rust with [rustup](https://rustup.rs), or `rustup update` |
| `The downloaded source is not the pinned one. Nothing was installed.` | The download is damaged or not the release that the installer names | Run it again. If it repeats, do not install; [report it](https://github.com/umitkacar/kovan-z/issues) |
| `Keeping the existing installation. Installing alongside it in PATH` | `~/.local/bin/kovan` exists already | Nothing to fix. Use the path that the installer names at its end |
| `TMPDIR path is too long for the isolated tmux socket` (in `doctor --smoke`) | The program is installed, only its check failed: a tmux socket path must be short | `TMPDIR=/tmp "$HOME/.local/bin/kovan" doctor --smoke`, or the path of `Verified installation:`. Do not reinstall |
| `kovan: command not found` after installing | The installer leaves PATH alone | `export PATH="$HOME/.local/bin:$PATH"`, or use the path of the `Verified installation:` line |
| `missing KOVAN tmux core; run make core` | `kovan` cannot find its tmux next to it | Run `make core`, and keep `core/tmux` beside `release/kovan`, or `lib/kovan/tmux` beside `bin/kovan` |
| Cargo fails offline | The dependency cache is empty | Run `cargo fetch --locked` once with network access |
| `make core` stops on a missing `bison`, libevent or ncurses | Missing build packages | Install `bison`, `libevent-dev`, `libncurses-dev` and `pkg-config` |
| `Installation conflict at PATH. Choose a fresh PREFIX.` | A different file already exists at the prefix that you named | Use a new `PREFIX`, for example one per version, or name none: then it goes beside the other one |
| `Expected an unlinked directory at PATH` | A directory of the prefix (`bin`, `lib/kovan`, `share/doc/kovan/VERSION` and their parents) is a symbolic link or a file | Install into a prefix made of real directories |
| `Binary and source versions differ. Rebuild before installing.` | `kovan --version` does not match the version in `Cargo.toml` | Run `make` again, then `make install` |
| `Invalid install source PATH` | A license or notice file of the checkout is missing, unreadable or a link | Restore the file from a clean checkout |
| `this tmux is 3.4. KOVAN shows what runs there, and opens it only on tmux 3.7 or newer …` | That server was started by the tmux of your system. Its agents are listed with their states. An agent is opened from tmux 3.7 on, because an older one does not tell whether a program marks a paste, and a shell from 3.6 on | Start the agent on KOVAN's own server: `kovan start` |
| `tmux COMMAND failed; check session, target and socket (tmux: …)` | The server, session or pane does not exist, or a system tmux with another protocol owns that socket. COMMAND is the tmux command that failed; the parenthesis, when present, is the first line of tmux's own message | Check the socket and session. Leave active sessions intact |
| No sessions visible | Wrong server name, or a custom `TMUX_TMPDIR` was used at launch | Pass the same `-L`, `-S` or `TMUX_TMPDIR` |

## Browser, SSH and snapshot problems

| Message or symptom | Cause | Fix |
| --- | --- | --- |
| `the web companion needs Python 3, GTK 3 and WebKit2GTK 4.1 on a graphical desktop` | `kovan browse` dependencies are missing | Install them, or open the URL in your usual browser |
| `expected a configured SSH host alias or user@hostname` | Invalid host for `remote` | Use an alias from your SSH configuration |
| `remote session failed; check the host alias and remote KOVAN installation` | SSH failed, or `kovan` is not on the remote non-interactive PATH | Inspect `kovan remote --print HOST`, then test that SSH command by hand |
| `GitHub review failed; check gh, repository, access and PR number` | `kovan review --pr` / `--prs` could not use the GitHub CLI | Check `gh auth status` and `--repo OWNER/REPO` |
| `review exceeds 120,000 lines` · `review exceeds 4 MiB; use git or gh directly` | The diff is too large for the viewer | Use `git diff` or `gh pr diff` |
| `cannot read inbox for HOST (…)` | A `fleet` snapshot file is missing or unreadable | Check the path after `HOST=` |
| `invalid inbox snapshot` · `duplicate host label` | Not an inbox JSON file, or a label used twice | Re-export with `kovan inbox --all --json`. Use distinct labels |
| `one or more snapshots were incomplete` | A source inbox was exported with errors | Re-export that host and check its exit status |

[Report a reproducible issue](https://github.com/umitkacar/kovan-z/issues) with a disposable example, or follow the [private reporting instructions](../SECURITY.md).
