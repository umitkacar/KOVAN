# KOVAN changelog

## Unreleased

- Sign releases with a key of their own. The installer of a release refuses a missing or wrong signature before it installs anything. [Check a download](docs/install.md#check-the-signature)
- The one-command source installer now builds 0.9.0-alpha.4. [Remove KOVAN](docs/install.md#remove-kovan) lists every file of an installation and the records it leaves.
- Let the hooks of Claude Code and Codex record what their agent does with `kovan hook`. It keeps numbers and fixed words on the pane, prints nothing and never stops the agent. [Events](docs/live-events.md)
- Join that record with the screen in `kovan snapshot`: a turn, an open question and background work show where the screen alone does not know. Each fact is listed with its witness in `signals`. Without hooks nothing changes. [Rules](docs/live-events.md#screen-and-hook-together)
- Read identity, state, reason and capture time of every pane in one versioned call with `kovan snapshot`. A pane that changes during the read is left out instead of getting the state of another process. [Fields](docs/json-api.md#snapshot)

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
