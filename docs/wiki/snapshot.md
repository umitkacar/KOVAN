# Snapshot

**One reading of a whole server, as JSON: who sits where, in which state, why, and how old that knowledge is.** Everything that draws agents elsewhere, such as the phone app, begins here.

## See it

```sh
kovan -L kovan snapshot
kovan -L kovan snapshot --names
```

The first has no names and no text. On Linux it still holds a number that stands for this computer, so two of them can be told to come from one place. The second adds the names of sessions, windows and panes.

For one pane there is its text, too:

```sh
kovan -L kovan -t main preview %0 --json --lines 80
```

It gives 40 lines by itself and at most 500.

## The address of a pane

`%0` is only sure while you look. A snapshot gives a `pin`: server, its start, session, window, pane and process. When one of them has changed, the pin fits nobody any more, and a command that carries it refuses. So nothing arrives at a neighbour who has moved in.

## Snapshot, list or inbox?

| You want | Take |
| --- | --- |
| all panes of a server, for a program | `kovan snapshot` |
| the panes of one session, with their tasks | `kovan list` |
| only what needs a person | `kovan inbox`, see [Attention](attention.md) |

## What it does not do

- **It is a moment and no stream.** Read it again when you want to know again.
- **It never holds** a task title, a line of a screen, a command or a report. `preview` does: treat it like the terminal itself.
- **It gives no right to type.** An address says who it is and not that you may.
- **An answer that tmux did not finish is not passed on.** KOVAN asks again, and says so when it stays without one.

All fields are in the [JSON page](../json-api.md#snapshot).

<!-- made by scripts/docs-graph.py -->

## Near it

- It reads: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- It reads: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.
- Reads it: [The question of an agent](question.md). What an agent that needs you asks, word for word, with its choices. KOVAN never answers it.
- Reads it: [Desk](desk.md). All agents on the left and one live terminal on the right, without moving a pane.

| | |
| --- | --- |
| **Commands** | [`kovan snapshot`](../cli.md#snapshot) · [`kovan preview`](../cli.md#preview) |
| **Go deeper** | [JSON interfaces for automation](../json-api.md) |
| **In the code** | [`src/mux/snapshot.rs`](../../src/mux/snapshot.rs) · [`src/mux/snapshot/follow.rs`](../../src/mux/snapshot/follow.rs) · [`src/mux/snapshot/views.rs`](../../src/mux/snapshot/views.rs) · [`src/mux/screens.rs`](../../src/mux/screens.rs) · [`src/mux/cache.rs`](../../src/mux/cache.rs) · [`src/mux/whole.rs`](../../src/mux/whole.rs) · [`src/mux/preview.rs`](../../src/mux/preview.rs) |
| **Proved by** | [`snapshot.sh`](../../tests/snapshot.sh) · [`follow.sh`](../../tests/follow.sh) · [`snapshot_operator.sh`](../../tests/snapshot_operator.sh) · [`views.sh`](../../tests/views.sh) · [`screens.sh`](../../tests/screens.sh) · [`cut_answers.sh`](../../tests/cut_answers.sh) · [`printed.sh`](../../tests/printed.sh) |

[Map of KOVAN](README.md)

<!-- end -->
