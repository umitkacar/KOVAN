# Task board

**What is each pane there for?** A [state](agent-state.md) says what an agent does now. A task says why it sits there, and it stays when the agent rests.

## See it

```sh
kovan -L kovan -t main task %0 "Check the install guide"
kovan -L kovan -t main board
kovan -L kovan -t main board --print
```

The first gives the pane a title, of 1 to 120 characters and without a `;` at its end. The second opens the board, the third prints it.

| Key | On the board |
| --- | --- |
| arrows | choose a card |
| **Enter** | go to its pane |
| **1** to **4** | put it into a lane by hand |
| **0** | let it move by itself again |

## Four lanes

By itself a card follows its agent:

| The agent | The lane |
| --- | --- |
| works | `doing` |
| needs you, or has ended | `review` |
| is done | `done` |
| everything else | `todo` |

By hand you decide: `kovan -L kovan -t main lane %0 review`. It stays there until you say `auto`.

## What it does not do

- **It tells the agent nothing.** The title is for people. What an agent has to do, you write in its terminal.
- **It is no list of all work.** A card needs a pane. For tasks that wait for an agent there is [Flow](flow.md).
- **It is no history.** When the pane goes, its card goes. A [checkpoint](checkpoint.md) keeps title and lane, a [handoff](handoff.md) keeps who gave it to whom.
- **`done` in a lane is nobody's word** that the work is right.

<!-- made by scripts/docs-graph.py -->

## Near it

- It reads: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- Shows it: [Sidebar](sidebar.md). The list on the left of a window: every agent, its state, one key to go there.
- Moves it: [Handoff](handoff.md). Work goes from one pane to another with a note, and counts only when it is accepted.
- Keeps it: [Checkpoint and recovery](checkpoint.md). The layout, saved by itself, and brought back after a server is lost. Shells only.

| | |
| --- | --- |
| **Commands** | [`kovan board`](../cli.md#board) · [`kovan task`](../cli.md#task) · [`kovan lane`](../cli.md#lane) |
| **Pane options** | [`@kovan-task`](../settings.md#pane-options) · [`@kovan-lane`](../settings.md#pane-options) |
| **Go deeper** | [Workflows](../workflows.md) |
| **In the code** | [`src/board.rs`](../../src/board.rs) · [`src/mux/tasks.rs`](../../src/mux/tasks.rs) |
| **Proved by** | [`workflow.sh`](../../tests/workflow.sh) |

[Map of KOVAN](README.md)

<!-- end -->
