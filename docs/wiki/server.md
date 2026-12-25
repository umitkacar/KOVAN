# Server and session

**Your terminals belong to a tmux server and not to the window that shows them.** Close the window, lose the connection, open it on another screen: agents and shells go on.

## See it

```sh
kovan start --detach studio
kovan -L kovan -t studio list
kovan start studio
```

The first line begins a session without showing it, the second reads it, the third opens it. **Ctrl-b d** leaves it again and ends nothing.

## The words

| Word | What it is |
| --- | --- |
| Server | One tmux process with all its sessions. KOVAN's own is called `kovan` |
| Session | One workspace on it, with a name such as `studio` |
| Window | One screen of a session, with one sidebar |
| Pane | One terminal in a window. Its address is `%0`, `%1` and so on |

## Whose server?

- **KOVAN's own:** `kovan start` uses the server `kovan` and none of your tmux settings, so it looks the same everywhere.
- **Yours:** with `-L NAME` or `-S SOCKET` KOVAN works on a server that you have already, with your own `tmux.conf`. `kovan open` adds a sidebar there and leaves the rest alone.
- **Outside tmux** commands need to know which one you mean: `-L kovan`, and `-t SESSION` when it has more than one session.

KOVAN brings its own tmux, built from pinned sources. An older tmux of your system can be read, for example that of Ubuntu 24.04.

## What it does not do

- **It does not survive a restart of the computer.** What can come back then, is in [Checkpoint and recovery](checkpoint.md).
- **It hides nothing.** Whoever may use your account can attach to the server as well.
- **It does not take over a session of the same name.** When `main` is there and KOVAN has not made it, `kovan start` says so and stops.

<!-- made by scripts/docs-graph.py -->

## Near it

- Runs on it: [Sidebar](sidebar.md). The list on the left of a window: every agent, its state, one key to go there.
- Runs on it: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- Reads it: [Snapshot](snapshot.md). All panes of a server in one reading, as JSON: who it is, its state, why, and when it was read.
- Opens it: [Desk](desk.md). All agents on the left and one live terminal on the right, without moving a pane.
- Opens it: [Launch](launch.md). A new agent in a folder with a task. You see everything before anything starts.
- Keeps it: [Checkpoint and recovery](checkpoint.md). The layout, saved by itself, and brought back after a server is lost. Shells only.
- Reads it: [Check-up and language](check-up.md). Is this installation whole, and in which language does it speak?

| | |
| --- | --- |
| **Commands** | [`kovan start`](../cli.md#start) |
| **Settings** | [`XDG_STATE_HOME`](../settings.md) · [`XDG_RUNTIME_DIR`](../settings.md) · [`TMUX_TMPDIR`](../settings.md) · [`KOVAN_BUILD_ID`](../settings.md) · [`KOVAN_BUILD_REVISION`](../settings.md) · [`KOVAN_ASK_BY_PROGRAM`](../settings.md) |
| **Pane options** | [`@kovan-session`](../settings.md#pane-options) · [`@kovan-ending`](../settings.md#pane-options) |
| **Go deeper** | [Getting started](../getting-started.md) · [Architecture](../architecture.md) |
| **In the code** | [`src/main.rs`](../../src/main.rs) · [`src/mux.rs`](../../src/mux.rs) · [`src/mux/wire.rs`](../../src/mux/wire.rs) |
| **Proved by** | [`start.sh`](../../tests/start.sh) · [`slow_server.sh`](../../tests/slow_server.sh) · [`plain_tmux.sh`](../../tests/plain_tmux.sh) · [`core-links.sh`](../../tests/core-links.sh) · [`targeting.rs`](../../tests/targeting.rs) · [`target_conflict.rs`](../../tests/target_conflict.rs) · [`non_utf8_args.rs`](../../tests/non_utf8_args.rs) · [`wire.py`](../../tests/wire.py) |

[Map of KOVAN](README.md)

<!-- end -->
