[KOVAN](../README.md) / [Documentation](../README.md#documentation)

# Keyboard reference

Every key KOVAN handles, per screen, taken from the input handlers in the source. Keys not listed here do nothing on that screen. Inside an attached interactive terminal, every key goes to the program in that pane, except the tmux prefix and, in the desk, **F9** and **F10**. The default desk is read-only: its terminal ignores typing.

**Ctrl-c** closes every KOVAN screen listed below, the same as its quit key.

| Screen | Opened by |
| --- | --- |
| [Home](#home) | `kovan` or `kovan home` outside tmux |
| [Sidebar](#sidebar) | `kovan open` inside tmux, `kovan start`, `kovan demo` |
| [Desk rail](#desk-rail) | `kovan desk`, `kovan desk --interactive`, `kovan desk --monitor`, `kovan desk --machines FILE`, opening a pane from Home |
| [Task board](#task-board) | `kovan board` |
| [Flow desk](#flow-desk) | `kovan flow PROJECT desk` |
| [Review viewer](#review-viewer) | `kovan review` |
| [Settings](#settings) | **,** in Home, or `kovan settings --screen` |
| [Demo examples](#demo-examples) | `kovan demo` |
| [Managed session](#managed-session) | `kovan start` |

## Home

### List

| Key | Action |
| --- | --- |
| **↑ ↓** · **j k** · mouse wheel | Move the selection |
| **PgUp PgDn** | Move by one page |
| **Home End** | First or last pane |
| **Enter** · **o** · click a pane | Home opens a monitor for shared servers at any width. The `kovan` and `kovan-demo` servers open directly for typing unless an activity feed manages their socket. |
| **p** | Toggle a read-only preview of the selected pane |
| **/** | Search session, pane name, window, task, pane ID, badge (`shell`, `idle`, `working`, …) and agent |
| **n** | Toggle Needs You: only BLOCKED, DONE and DOWN panes |
| **0** | Show all workspaces |
| **1**–**9** | Show only that workspace, numbered as in the left column |
| **Esc** | Clear the search, Needs You and the workspace filter |
| **r** | Refresh now. Home also refreshes every three seconds |
| **N** (large) | New agent. Three questions in the last row: which agent, which folder, which task. Then you read the preview of [`kovan launch`](workspace-recovery.md#preview-a-task), and **Enter** there starts it. **Esc** goes one question back |
| **w** | Start or resume the `main` shell session |
| **d** | Start the offline demo |
| **,** | Open the [settings](#settings) |
| **s** | Type an SSH destination. See below |
| **+ - =** | Larger, smaller, reset text size (GNOME Terminal on X11 only) |
| **?** | Show the key help. Any key closes it |
| **q** | Quit Home |

With the mouse: click a workspace in the left column to filter by it, and click **N**, **s**, **w**, **d** or **? Shortcuts** at the bottom of that column for the same actions.

With no pane to list, the footer reads **r** Refresh, **?** Keys, **q** Quit, and the hints offer **N**, **w**, **s** and **d** (or **r** after a failed scan). When the window is smaller than 40 × 9, Home shows only "enlarge window or q" and accepts **q**, **-** and **=**.

### Preview

The preview is passive. Ordinary keys are ignored and never reach the pane.

| Key | Action |
| --- | --- |
| **Enter** · **o** · click **[ Open ]** | Open the previewed pane, as **Enter** does in the list |
| **p** · **Esc** | Close the preview |
| **↑ ↓** · **PgUp PgDn** | Move to another pane while previewing |

### Search and SSH prompt

| Key | In search | In the SSH prompt |
| --- | --- | --- |
| Printable characters | Add to the search and select the first match | Add to the destination (letters, digits and `. _ - @` only) |
| **Backspace** | Delete one character | Delete one character |
| **↑ ↓** | Move among the matches | — |
| **Enter** | Open the selected match; with no match or nothing typed, apply the search | Connect with `ssh -t -- HOST kovan start main` |
| **Esc** | Clear the search | Cancel |

## Sidebar

The sidebar lists every pane in the current tmux session. It only changes focus when you press **Enter**, **Tab** or click.

| Key | Action |
| --- | --- |
| **↑ ↓** · **j k** · mouse wheel | Move the selection without moving focus |
| **PgUp PgDn** | Move by one page |
| **Home End** | First or last row |
| **Enter** · click a row | Focus the selected pane |
| Click a window name at the top | Focus a pane in that window |
| **Tab** | Return to the previous pane |
| **/** | Search name, window, pane ID, agent and badge. **Enter** focuses the selected match. **Esc** clears |
| **n** | Toggle Needs You: BLOCKED, DOWN and unread rows |
| **a** | Jump to the next attention row (BLOCKED, DOWN or unread) |
| **r** | Refresh now |
| **+ - =** | Larger, smaller, reset text size (GNOME Terminal on X11) |
| **?** | Show help. **?**, **Esc** or **Enter** close it |
| **Esc** | Clear the search, then turn off Needs You, then close the sidebar |
| **q** | Close this sidebar. Other windows keep theirs |

**▌** marks the selection and **▸** marks the active pane. When the focus moves to a pane, including back from the sidebar to the pane you left, the selection moves to that row. While you browse in the sidebar, search or use Needs You, the selection stays where you put it. If **Tab** has no previous pane to return to, the sidebar asks you to choose one with **Enter**.

## Desk rail

The same keys work in the local desk and the machine desk. See [The desk](desk.md).

| Key | Action |
| --- | --- |
| **F9** | Focus the rail (from anywhere in the desk) |
| **F10** | Focus the terminal on the right (from anywhere in the desk) |
| **↑ ↓** · **j k** · mouse wheel | Move the selection |
| **PgUp PgDn** | Move by half a page |
| **Home End** | First or last row |
| **Enter** · click a row | Focus the selected terminal in interactive mode. In a monitor, **Enter** ends search and keeps the filter |
| **/** | Search group, label and state. **Esc** clears the query |
| **Backspace** | Delete one search character |
| **Esc** | Clear the search |
| **r** | Refresh now. The rail also refreshes every two seconds |
| **n** | Toggle Needs You: BLOCKED, DONE, DOWN and unread rows, and what cannot be read, such as a computer that is away. **Esc** shows all again |
| **N** (large) | New agent beside the selected pane, in its folder: choose with the arrows, **Enter** starts it, any other key goes back. Only in `desk --interactive` |
| **?** | Show the keys that work here. Any key closes them |
| **+ - =** | Larger, smaller, reset text size, outside search (GNOME Terminal on X11) |
| **q** | Close the desk, outside search. Source sessions keep running |

In `desk --interactive`, the source prefix (usually **Ctrl-b**) works in the right terminal. Both the default desk and the [explicit monitor](desk.md#read-only-monitor) show only the rail. Use navigation keys to browse and **q** to exit. **Enter** opens no terminal in the monitor.

## Task board

| Key | Action |
| --- | --- |
| **← →** · **h l** | Move between lanes |
| **↑ ↓** · **j k** | Move between cards |
| **1** **2** **3** **4** | Move the selected card to todo, doing, review, done |
| **0** | Return the card to automatic placement |
| **Enter** | Focus the card's pane and close the board |
| **r** | Rescan now |
| **q** · **Esc** | Close the board |

`kovan board --print` prints the same lanes as text, with no keys.

## Flow desk

Read-only view of one [Flow](flow.md) project. It redraws every two seconds and never schedules work.

| Key | Action |
| --- | --- |
| **Tab** | Switch between the Workers and Tasks columns |
| **↑ ↓** · **j k** | Move the selection, or scroll an open thread |
| **PgUp PgDn** | Move by one page |
| **Home End** | First or last row |
| **Enter** | In Tasks, open the selected task's thread. Unread counts stay unchanged |
| **Esc** | Close the thread |
| **r** | Refresh now |
| **q** | Quit |

In the Workers column, **+** marks a worker that is eligible for new work, the number is its unread mail, and each row reads `NAME@PID`, the tmux server PID of the bound pane. A task without a worker reads *Unassigned*. An empty column shows the `enroll` or `submit` command to start with.

## Review viewer

| Key | Action |
| --- | --- |
| **↑ ↓** · **j k** | Scroll one line |
| **PgUp PgDn** | Scroll one page |
| **← →** · **h l** | Pan left or right |
| **n** · **p** | Next or previous file |
| **g** · **Home** | First line |
| **G** · **End** | Last line |
| **?** | Toggle the key list |
| **q** · **Esc** | Quit |

## Settings

Opened with **,** in Home. The [command](cli.md#settings) does the same.

| Key | Action |
| --- | --- |
| **↑ ↓** · **j k** · click a row | Select a switch |
| **Enter** · click the selected row | Forbid it at once, or ask whether to allow it |
| **y** | Answer the question with yes. Any other key leaves it forbidden |
| **Esc** · **q** | Back to Home. Opened with `--screen`, it ends |

## Demo examples

These keys work inside the example panes started by `kovan demo`. The sidebar beside them uses the [sidebar keys](#sidebar).

| Key | Action |
| --- | --- |
| **Enter** | Cycle the example to its next state |
| **Tab** | Move focus to the sidebar |
| **q** | Close the demonstration |

## Managed session

`kovan start` creates a session with an empty tmux configuration, so the standard tmux bindings apply. The most useful ones:

| Key | Action |
| --- | --- |
| **Ctrl-b d** | Detach. Run `kovan start NAME` again to return |
| **Ctrl-b c** | New window, with a sidebar of its own. A [setting](settings.md) switches that off |
| **Ctrl-b ←** | Go into the sidebar. **Tab** there goes back to the pane you left |
| **Ctrl-b z** | Zoom or unzoom the current pane |

The mouse is enabled in managed sessions. Sessions on your own tmux server keep your own configuration.

## Without a mouse

Each click has a key. A window name at the top of the sidebar: **Ctrl-b** and the number of the window. A workspace after the ninth in Home: **/** and its name.

## Without colours

Set `NO_COLOR=1` ([no-color.org](https://no-color.org)) and KOVAN's own screens draw without colours. States are words, **▌** marks the selection and **▸** or **▶** the active pane. A sidebar takes the setting of the `kovan open` or `kovan start` that opens it; press **q** in an open one and run `kovan open` again. The live terminal and previews in colour keep the colours of the program that runs there.

## Text size

Text zoom belongs to your terminal. In GNOME Terminal use **Ctrl + plus**, **Ctrl + minus** and **Ctrl + 0**. On a local GNOME Terminal under X11 with `gdbus`, `xprop` and `xdotool` installed, KOVAN screens also show **[−] Reset [+]** buttons and accept **+**, **-** and **=**. On Wayland, over SSH or in other terminals, the sidebar and the desk rail answer these keys with a reminder of the native shortcuts, and Home ignores them.
