# Sidebar

**A narrow list on the left of a window: every pane of the session, its [state](agent-state.md), and one key to go there.** It is a pane like any other, so it works wherever tmux works.

## See it

In a session of `kovan start` it is there already. In your own tmux:

```sh
kovan open
```

| Key | In the sidebar |
| --- | --- |
| **Tab** | from the sidebar back to the terminal you came from |
| **↑ ↓**, **Enter** | choose a pane, go there |
| **/** | search |
| **n** | only what needs you |
| **?** | all keys |
| **q** or **Esc** | close the sidebar, nothing else. While you search, Esc ends the search first |

Without the sidebar, `kovan next` goes to the next pane that needs you, then to one that is done.

## What a row says

The name of the pane and its state, in one word and a colour. **UNREAD** marks work that ended while you were elsewhere. Above the agents stand the windows of the session: a click goes there. The last row speaks up when the [layout is not saved](checkpoint.md).

## Names

KOVAN finds the agent by its process. When a wrapper hides it, say it yourself:

```sh
tmux set-option -p @kovan-agent codex
tmux set-option -p @kovan-name reviewer
```

In a session of `kovan start`, `tmux` can answer `server exited unexpectedly`: the tmux of your system is older there, as on Ubuntu 24.04. Write `~/.local/lib/kovan/tmux` in its place. [Session and target errors](../troubleshooting.md#session-and-target-errors)

## What it does not do

- **It types nothing into a pane.** A click or Enter moves the focus and that is all.
- **It does not come back by itself.** Closed is closed. `kovan open` brings it back.
- **It shows one session.** For a whole server take the [desk](desk.md), for several computers [machines](machines.md).
- **Others see the change of focus,** when they look at the same session: tmux has one active window for all.

<!-- made by scripts/docs-graph.py -->

## Near it

- It runs on: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.
- It shows: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- It shows: [Task board](board.md). A title and a lane for each pane, apart from what its agent does right now.
- It leads to: [Attention](attention.md). Who needs you now, in one list, and a command that waits until it is so.

| | |
| --- | --- |
| **Commands** | [`kovan open`](../cli.md#open) · [`kovan next`](../cli.md#next) · [`kovan list`](../cli.md#list) |
| **Settings** | [`NO_COLOR`](../settings.md) |
| **Pane options** | [`@kovan-sidebar`](../settings.md#pane-options) · [`@kovan-name`](../settings.md#pane-options) · [`@kovan-window-sidebar`](../settings.md#pane-options) |
| **Go deeper** | [Terminal guide](../terminal-guide.md) · [Keyboard reference](../keyboard.md) |
| **In the code** | [`src/sidebar.rs`](../../src/sidebar.rs) · [`src/rail.rs`](../../src/rail.rs) · [`src/watch.rs`](../../src/watch.rs) · [`src/zoom.rs`](../../src/zoom.rs) |
| **Proved by** | [`experience.py`](../../tests/experience.py) · [`sidebar_hint.rs`](../../tests/sidebar_hint.rs) · [`sidebar_race.sh`](../../tests/sidebar_race.sh) · [`window_sidebar.sh`](../../tests/window_sidebar.sh) |

[Map of KOVAN](README.md)

<!-- end -->
