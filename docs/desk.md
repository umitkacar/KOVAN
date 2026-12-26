[KOVAN](../README.md) / [Documentation](../README.md#documentation) / [Getting started](getting-started.md)

# The desk

> [!IMPORTANT]
> **Shared tmux server?** Use `kovan desk` to monitor without attaching a client. Older builds affected by [#17](https://github.com/umitkacar/kovan-z/issues/17) need `kovan -S /absolute/socket desk --groups teams.toml --monitor` with your own paths.

`kovan desk` lists agent states across a tmux server. Search with **/**, navigate with the arrow keys and press **q** to exit. The monitor never attaches a client, changes focus or forwards input.

**Interactive layout.** On a personal server, `kovan desk --interactive` adds a live terminal to the right of the list. Select a pane to switch the terminal without moving the rail.

```text
┌─────────────────────────────┬────────────────────────────────────────┐
│ ⬢ KOVAN   4 panes           │                                        │
│▍ Frontend                 2 │                                        │
│▌▶ design       ●   BLOCKED  │  the selected pane, live               │
│   docs         ●      DONE  │  (interactive mode only)               │
│▍ Backend                  2 │                                        │
│   api-tests 1 JOB ● WORKING │                                        │
│   shell 4      ●     SHELL  │                                        │
│ Enter Open F9/F10 ? Keys    │                                        │
└─────────────────────────────┴────────────────────────────────────────┘
```

**▌** marks the rail selection. **▶** marks the pane shown on the right. A group heading shows its pane count. A **JOB** badge counts background jobs reported by an [activity feed](cli.md#activity-and-the-read-only-desk).

## Which desk do I want?

| You want | Command | Notes |
| --- | --- | --- |
| One rail across the sessions of one tmux server, read-only | `kovan desk` | Uses the `default` tmux server unless you pass `-L` or `-S` |
| The same, and type on the right | `kovan desk --interactive` | Only on a personal server. Refused on a socket managed by an activity feed |
| The same, for a named server | `kovan -L kovan desk` | `kovan` is the server used by `kovan start` |
| Start on a particular session | `kovan -L kovan -t studio desk` | The rail still lists every session on that server |
| The rail ordered and labelled by team | `kovan desk --groups teams.toml` | See [Groups file](#groups-file) |
| One rail across several machines | `kovan desk --machines machines.toml` | See [Machine desk](#machine-desk) |
| Watch without a terminal on the right | `kovan -S SOCKET desk --groups FILE --monitor` | See [Read-only monitor](#read-only-monitor) |

Home opens a monitor for shared servers at any width. The `kovan` and `kovan-demo` servers open directly for typing unless an activity feed manages their socket.

## Start a desk

Requirements:

- A regular terminal, **outside tmux**. Desk refuses to nest inside another tmux client.
- For the interactive layout, allow at least **60 columns**. The rail takes a third of the width, between 21 and 38 columns.
- At least one live pane on the server. The desk opens on the active pane, or the first live pane.
- No other desk of yours on the same tmux server. A second one fails with `A KOVAN desk is already open for this server`.

```sh
kovan desk
kovan -L kovan desk --groups teams.toml
kovan -S /path/to/socket desk
kovan -L kovan desk --interactive --groups teams.toml
```

Keep the options in this order.

The interactive desk starts a temporary tmux server. Its source client requests `ignore-size`. A first or last client can still affect the window size. Closing the desk leaves the source session running.

The terminal's window title names the pane on the right, for example `KOVAN • Desk — studio / api-tests`, and changes when you switch. The part before the dash stays the same: `KOVAN • Desk`, or the value of the environment variable `KOVAN_DESK_TITLE`. This applies to `--interactive` and `--operator`.

The desk replaces a title set by its launcher. If your launcher looks for an open desk by window title, for example `wmctrl -a 'KOVAN • Teams'`, start the desk with `KOVAN_DESK_TITLE='KOVAN • Teams'` so the window keeps that name. Without it the window is renamed `KOVAN • Desk — …` and the launcher no longer finds it. Details and an example are under [window title](cli.md#desk).

| Mode | Right side | Typing on the right |
| --- | --- | --- |
| `kovan desk` | Rail only, regardless of other clients | No input to the source |
| `kovan desk --interactive` | Normal client | Goes to the pane |

`--interactive` is refused with `Managed desks are read-only. Use the authorized input client.` when an [activity feed](cli.md#activity-and-the-read-only-desk) manages the source socket.

## Use the desk

### Local operator keyboard

For a dedicated operator installation, the owner can grant keyboard access to one exact managed socket. Save an owner-only regular file at `PREFIX/lib/kovan/operator.toml` with mode `0600`. Use the socket path from the activity configuration. A group list or activity report cannot grant input.

```toml
socket = "/absolute/path/to/your/socket"
keyboard = true
```

Run `kovan -S /absolute/path/to/your/socket desk --operator --groups teams.toml` outside tmux. The initial focus is on the list to protect existing drafts. Click a pane or press **Enter** to type on the right. **F9** returns to the list. **F10** focuses the current terminal. Other clients sharing that session can see focus changes.

Only use this on a trusted local account. The grant applies to the whole socket and is checked at launch. End the desk before revoking the grant. Ordinary `desk`, `--monitor`, `--interactive` and SSH machine policies stay unchanged.

| Key | Where | Action |
| --- | --- | --- |
| **F9** | Anywhere | Focus the rail |
| **F10** | Anywhere | Focus the terminal on the right |
| **↑ ↓** or **j k**, mouse wheel | Rail | Move the selection |
| **Enter** or click a row | Rail | Show that pane on the right and focus it |
| **/** | Rail | Search group names, labels and states. **Esc** clears |
| **r** | Rail | Refresh now |
| **q** or **Ctrl-c** | Rail | Close the desk. When you came from Home, you return to Home |

The full list, including paging and text size, is in [Keyboard reference](keyboard.md#desk-rail).

The rail refreshes every two seconds. With `--interactive`, typing on the right goes to the attached terminal exactly as in any tmux client, and the source server's own prefix key (usually **Ctrl-b**) still works there. The desk's private server has no prefix of its own.

Things to know:

- In interactive mode, switching panes changes the window selection of the source session. Other clients attached to the same session see that change.
- A pane in copy mode cannot be opened. Leave copy mode in its own window first.
- If the right-hand client goes away (for example, its session is closed), the local desk closes. The machine desk keeps its rail instead, and you choose another row explicitly. Neither desk moves your keystrokes to a different pane by itself.
- The groups file is read once when the desk starts. Reopen the desk after editing it.

## States

Every rail row ends with a state. Sidebar and Home use the same states, with the same meaning.

| State | Meaning | What to do |
| --- | --- | --- |
| **WORKING** | The agent reported activity, or its screen matches an activity rule | Leave it alone |
| **STANDBY** | A ready signal matched: the agent is waiting for a new prompt | Give it work |
| **DONE** | The agent reported completion, or the screen shows an explicit completion marker | Review the result |
| **NEEDS YOU** | A prompt, approval or question is waiting for input | Open it and answer |
| **UNKNOWN** | A recognized agent, but its state could not be established: copy mode, an unreadable screen or no matching rule | Open it and look |
| **SHELL** | No known agent was identified in the pane | Nothing, or [label the pane](#label-a-pane) if an agent runs behind a wrapper |
| **DOWN** | tmux kept the pane after its process exited | Restart or close it |
| **STALE** | The desk reads every session in parallel within 2 s; this session did not answer in time, so its rows are its last good read | Wait for the next refresh, or look at that session's server |

How a state is chosen, in order:

1. A pane whose process exited and that tmux retained is **DOWN**.
2. A fresh report from `kovan report AGENT STATE`, run inside that pane, wins for 30 seconds.
3. Without a fresh report, a pane in copy mode is **UNKNOWN** (or **SHELL** if no agent is known).
4. Otherwise KOVAN reads the visible screen of a recognized agent and applies its detection rules.
5. If an [activity feed](cli.md#activity-and-the-read-only-desk) is configured, background jobs for the pane's window turn any state except **BLOCKED** and **DOWN** into **WORKING**, and an **IDLE** pane without a fresh entry in the feed becomes **UNKNOWN**.

Markers in the rail, for a recognized agent: `◇` before the name means the feed has no entry for its window, `?` before the name means the feed is unavailable or stale, and `?` after the name means an idle title without a confirmed empty composer. The bottom line explains the selected marker.

A state is a navigation hint. It does not prove that work succeeded, and a quiet shell is not proof of completion. The machine desk adds two rail states of its own: **OFFLINE** (the machine could not be reached) and **EMPTY** (reached, but no panes).

### Label a pane

If an agent runs under a wrapper that hides its process name, set the provider and a label on the pane before launching it:

```sh
tmux set-option -p @kovan-agent codex
tmux set-option -p @kovan-name reviewer
```

In a session of `kovan start`, `tmux` can answer `server exited unexpectedly`: the tmux of your system is older there, as on Ubuntu 24.04. Write `~/.local/lib/kovan/tmux` in its place. [Session and target errors](troubleshooting.md#session-and-target-errors)

Remove them when you switch tools: `tmux set-option -pu @kovan-agent` and `tmux set-option -pu @kovan-name`.

## Groups file

A groups file arranges the rail into named teams without renaming, moving or restarting anything. It is TOML with one `[[group]]` table per group.

| Key | Required | Meaning |
| --- | --- | --- |
| `name` | Yes | Heading shown in the rail. Must be non-empty, unique in the file and free of control characters |
| `session` | Yes | Exact tmux session name to take panes from |
| `windows` | No | Exact tmux window names, in display order. Omit to take every remaining pane of the session |

Any other key is rejected. The file must be at most 256 KiB.

### Full example

```toml
# teams.toml: keep it outside the project if names are private.

# Two windows of the "studio" session, design first.
[[group]]
name = "Frontend"
session = "studio"
windows = ["design", "accessibility"]

# Named windows of the same session.
[[group]]
name = "Backend"
session = "studio"
windows = ["api", "tests"]

# Everything left in "studio": shells, scratch windows.
[[group]]
name = "Studio, other"
session = "studio"

# A whole second session under one heading.
[[group]]
name = "Release"
session = "release"
```

```sh
kovan -L kovan desk --groups teams.toml
kovan -L kovan home --groups teams.toml --json
```

- `kovan -L kovan home --groups teams.toml --json`: check the grouping once, as JSON

Matching rules:

- Groups are applied in file order. Each pane appears once, in the first group that matches it.
- `windows` matches the window **name**, not its index. Panes are ordered as the names are listed.
- A group with no `windows` takes all panes of its session that earlier groups did not take.
- A group that matches no pane is hidden.
- Panes that no group matches are still listed, under their session name.

If the file is invalid, the desk does not start and prints one of the errors in [Troubleshooting](troubleshooting.md#groups-file-errors).

## Machine desk

`kovan desk --machines FILE` shows one rail across several endpoints: local tmux servers, Unix sockets and SSH hosts listed in a machines file. The rail groups rows as `machine · session`. An unreachable machine stays listed as **OFFLINE**. Add `--mesh` to append a read-only roster from an installed `mesh-list` command. Roster rows cannot be opened.

```sh
kovan desk --machines machines.toml
kovan desk --machines machines.toml --mesh
```

Each `[[machine]]` entry defaults to monitoring. Set `input = true` only for a personal endpoint where you intend to type. Managed endpoints always refuse interactive joins.

## Read-only monitor

```sh
kovan -S /path/to/socket desk --groups teams.toml --monitor
```

The monitor shows the grouped rail for one server without attaching a terminal on the right, for example on a wall display that should never accept typing. It needs `-S` with a socket path and a groups file, in this order. It does not need 60 columns and takes no desk lock. Selecting a row does not open it. Search, scrolling, **r** and **q** work as usual, and the bottom line reads *Read only*.

The plain `kovan desk` shows the same rail and keeps a single-desk lock.

## Related

- [Keyboard reference](keyboard.md) for every key on every screen
- [Workflows](workflows.md) for running tasks across the panes you see in the rail
- [Troubleshooting](troubleshooting.md#the-desk-does-not-start) when the desk refuses to open
