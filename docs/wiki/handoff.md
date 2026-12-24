# Handoff

**Work goes from one pane to another with a note, and counts only when somebody accepts it.** Until then nothing has changed at the other pane.

## See it

Two panes, `%0` with a task and `%2` without one:

```sh
kovan -L kovan -t main task %0 "Check the flags"
kovan -L kovan -t main handoff %0 %2 --note "Half of the tests are green" --stage verify
```

It prints a number that begins with `h`. Take it over there:

```sh
kovan -L kovan -t main accept h1797375551939000001
```

Now `%2` has the title of the task on the [board](board.md). `kovan history` lists what went where, also after the server has gone.

## The way of one handoff

```text
pending ──accept──→ accepted ──restore──→ a new one, restored
   ├─────cancel──→ cancelled
   └──72 hours───→ expired: shown, and can only be cancelled
```

- **Stages** say what is asked for: `discover`, `build`, `verify` or `decide`.
- **One at a time.** The other pane must have no task and no other open handoff.
- **It is proven again at the end.** `accept` refuses when the window, the program or the server of that pane is not the one that was meant.
- **Expiry.** An open handoff older than 72 hours cannot be accepted any more; you can send a new one at once. `KOVAN_HANDOFF_EXPIRE_HOURS` changes that, from 1 to 8760.

## What it does not do

- **It tells the agent nothing.** Go to the pane and give the instructions yourself. No command of KOVAN types into it.
- **It clears nothing.** The first pane keeps its title until you take it away: `kovan task --clear %0`.
- **It passes on the title and not the conversation.** `restore` copies a finished title into an empty pane, no more.
- **Accepted is not done.** Only the [review](review.md) shows whether the work is right.

## Handoff, transfer or Flow?

| You want to | Take |
| --- | --- |
| pass a task to a pane beside it | `kovan handoff` |
| pass it to another computer | `kovan transfer`, see [Machines](machines.md) |
| give many tasks to many agents, and get questions and results back | [Flow](flow.md) |

The journal is one private file on your computer. [Where it lies and what is in it](../json-api.md)

<!-- made by scripts/docs-graph.py -->

## Near it

- It moves: [Task board](board.md). A title and a lane for each pane, apart from what its agent does right now.
- Shows it: [Attention](attention.md). Who needs you now, in one list, and a command that waits until it is so.

| | |
| --- | --- |
| **Commands** | [`kovan handoff`](../cli.md#handoff) · [`kovan accept`](../cli.md#accept) · [`kovan cancel`](../cli.md#cancel) · [`kovan restore`](../cli.md#restore) · [`kovan history`](../cli.md#history) · [`kovan transfer`](../cli.md#transfer) |
| **Settings** | [`KOVAN_HANDOFF_EXPIRE_HOURS`](../settings.md) |
| **Go deeper** | [Workflows](../workflows.md) · [Getting started](../getting-started.md) |
| **In the code** | [`src/mux/journal.rs`](../../src/mux/journal.rs) |
| **Proved by** | [`workflow.sh`](../../tests/workflow.sh) · [`handoff_expiry.rs`](../../tests/handoff_expiry.rs) |

[Map of KOVAN](README.md)

<!-- end -->
