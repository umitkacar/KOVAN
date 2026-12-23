# KOVAN changelog

## 0.9.0-alpha.5 · desktop candidate (unreleased)

- **A clearer view of each agent.** Claude background shell counts can remain visible through goal, recap, feedback and clear-hint rows. Codex summaries and queued input have separate checks. A question that needs an answer keeps its waiting signal when a permission event follows.
- **Opt-in provider events.** `kovan hook` records bounded facts from Claude Code and Codex. `kovan snapshot` combines them with the screen and returns their sources and times. No hooks are enabled by installation. See [live events](docs/live-events.md).
- **Terminal identity.** [Snapshots](docs/json-api.md#snapshot) report pane and process lifetimes, synchronization and evidence age. Display labels, client bindings, launch correlations and operator scope are explicit options. Linux can provide an application-specific host hint. None of these observations authorizes input.
- **Independent keyboard view.** `machine-join --own-window` follows one foreground job on a supported single-pane target. Read [the constraints](docs/cli.md#independent-keyboard-view) before using this plain text view.
- **Task tracking and display.** The Turkish interface distinguishes an idle agent from one waiting for helpers. [Flow](docs/flow.md) alerts the origin once per overdue offer on a scheduler tick. Pane reports distinguish waiting and paused, and waits preserve their deadline across temporary read timeouts.
- **Recovery.** Disable automatic saves with `KOVAN_CHECKPOINTS=off`. Preview old layouts with `kovan checkpoints --clean`. Check [the recovery limits](docs/workspace-recovery.md) before removing any files.
- **Signed releases, prepared.** The owner can sign the list of files of a release. An installer made with the public key refuses a missing or wrong signature before it installs anything. No key is chosen yet, and an installer made without one says that the release is not signed. [Check a download](docs/install.md#check-the-signature)
- **Installation.** Build this candidate from the checkout with `bash Install.command`. The network bootstrap verifies the [pinned source archive](https://github.com/umitkacar/KOVAN/commit/e73db0376fa89fc4089895a620d22a4c17eaa651) before building. [Installation and removal](docs/install.md) cover both the workspace and demo servers.

## 0.9.0-alpha.4 · distribution candidate

- Preview [Agent State v2](docs/agent-state-v2.md) with `kovan observe`. Inspect
  Claude Code and Codex observations as JSON, list supported states with
  `--catalog`, or replay up to 256 events for one attempt with `--replay`.
  These checks work offline. The default JSON output remains v1.
- The Debian package file is now `kovan_0.9.0-alpha.4-1_amd64.deb`. The package version inside stays `0.9.0~alpha.4-1`. GitHub release assets cannot carry a `~`, so the checksum file now names the file that is actually downloaded.

## 0.9.0-alpha.3 · distribution candidate

- Check the bundled runtime and optional tools with `kovan doctor` or `kovan check-up`. Add `--smoke` for an isolated terminal check or `--json` for a path-free report.
- The sidebar selection returns to the active pane when focus goes back from the sidebar to the pane it left (#45).
- Build an Apple Silicon DMG, a Debian package, native archives and a two-platform npm package. Generate a Homebrew formula and pinned bootstrap script. [Availability and release checks](docs/distribution.md).
- Name `kovan open` after a sidebar goes away: a status bar hint in sessions made by `kovan start` and a message when the sidebar is closed. Nothing reopens on its own (#41).
- Link libevent into the private tmux core and include its license. The Mac runtime uses system libraries.
- The interactive desk's window title follows the pane on the right after a stable `KOVAN • Desk` prefix (`KOVAN_DESK_TITLE` overrides it) and is restored on close (#32).
- **Deployment note.** `desk --interactive` and `desk --operator` now replace the window title set by a launcher. A launcher that finds its desk window by title must start the desk with `KOVAN_DESK_TITLE` set to the text it matches, for example `KOVAN_DESK_TITLE='KOVAN • Teams'`. Otherwise it no longer recognises the open desk (#32).

- Install from source or a native archive with `Install.command`. Build Linux and macOS archives with `make package` and an Ubuntu package with `make deb`.
## 0.9.0-alpha.2 · desktop candidate

- Open a single-server desk read-only by default. Keep detached servers detached, check explicit socket ownership and leave interactive access opt-in.
- Combine terminal state and background activity in one observation, with separate evidence for each. Veto idle dispatch on stale evidence.
- Recognize nested foreground wrappers, scrolled views, running goals and separated Codex progress lines. Add explicit unknown waits and handoff age.
- Include license files on user installation, force UTF-8 output for tmux queries and improve first-use guidance. See [CLI details](docs/cli.md#activity-and-the-read-only-desk).

## 0.9.0-alpha.1 · desktop candidate

- Add a [task desk](docs/flow.md) with scoped enrollment, delivery receipts, explicit starts, questions, reminders, result review and linked retries.
- Add a bounded, opt-in inventory worker, UTC quiet hours and a read-only live task view.
- Make search open in one Enter. Tab returns to the previous pane. Clarify zoom reset, focus and keyboard help.
- Support explicit remote executable paths. Exercise a two-computer network scenario and 100 duplicate-delivery races.
- Publish [desktop coverage](docs/competition.md) alongside the historical comparison.

## 0.8.0-alpha.1

- Add a multi-server desk, SSH endpoint commands, an optional read-only roster and operator-approved task transfers.
- Recognize foreground Bash → Node → Codex on Linux and handle the compact Codex composer while preserving explicit completion.
- Add a user-prefix installer and test exact targeting when another client changes the source window.
- Document the product decisions, rollout sequence and open coordination work.

## 0.7.0-alpha.1

- Inspect blocked, exited and finished panes together with pending handoffs in a read-only inbox.
- Wait for named pane states with a bounded timeout and machine-readable results.
- Hand off tasks with a note and stage, accept or cancel explicitly, and restore titles after a server restart.
- Combine saved inboxes into a local text or standalone HTML overview.

## 0.6.0-alpha.1

- A persistent pane switcher keeps a real client on the right. It groups panes and lets you filter them by group, label or state while keeping the selected pane in view.
- The tmux event watcher now honors cancellation when its renewal timer expires at the same moment. Closing the watcher stops it from starting another wait.

- Build tmux 3.8a from the offline source snapshot and use that binary for all KOVAN operations.
- Bind the sidebar to its original session and window, including when the window is linked.
- Read repository-wide diffs, make whitespace visible and expand detector regression coverage.
- Cache unchanged pane classifications and keep input responsive while scanning.

## 0.5.0-alpha.1

- Click a pane in Home or press Enter to attach and type in its terminal. Press `p` for a read-only preview. From the preview, **Open terminal** attaches and Esc returns to the list.
- Home and the sidebar gained text-size controls for compatible GNOME Terminal sessions on X11, including a button to reset the font size.
- Home can group panes by session and window using a local TOML file. Use `home --groups teams.toml --json` to inspect the grouped inventory without attaching or changing the tmux layout.
