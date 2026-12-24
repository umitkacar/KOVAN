# Attention

**Who needs me now?** One list has the answer for people, one command waits for it in a script.

## See it

```sh
kovan -L kovan inbox --all
```

First come panes that wait for an answer, then those that have ended, then open [handoffs](handoff.md), then finished work, failed turns and text that was typed and never sent. Reading it changes nothing and marks nothing as seen.

Wait until one agent needs you or is done:

```sh
kovan -L kovan -t main wait %0 --until blocked,done --timeout-ms 600000
```

| Exit | What happened |
| ---: | --- |
| `0` | It is so, and the state is printed |
| `124` | The time is over. The last thing seen is printed |
| `1` | The pane is gone, or somebody else sits there now |

Without `--timeout-ms` it waits for 30 seconds. So a script can say "tell me when the tests are through" without looking every minute.

## Several computers, without a network

`kovan inbox --all --json` can be saved to a file. `kovan fleet office=inbox.json` puts such files together, each with a name before it, on a computer that has no connection to any of them, as text or as one HTML page.

## What it does not do

- **It answers nobody.** It leads you there, and you decide.
- **It does not say that work is right.** `done` is the word of the agent.
- **It can miss a moment.** `wait` looks ten times in a second. What came and went between two looks was not seen.
- **`unknown` is no yes.** When KOVAN cannot read a pane, it goes on waiting.

<!-- made by scripts/docs-graph.py -->

## Near it

- It waits for: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- It shows: [Handoff](handoff.md). Work goes from one pane to another with a note, and counts only when it is accepted.
- Leads to it: [Sidebar](sidebar.md). The list on the left of a window: every agent, its state, one key to go there.
- Leads to it: [The question of an agent](question.md). What an agent that needs you asks, word for word, with its choices. KOVAN never answers it.
- Waits for it: [Review](review.md). Read a change in the terminal, open the pull request, bring the comments to the agent.

| | |
| --- | --- |
| **Commands** | [`kovan inbox`](../cli.md#inbox) · [`kovan wait`](../cli.md#wait) · [`kovan fleet`](../cli.md#fleet) |
| **Go deeper** | [Workflows](../workflows.md) · [JSON interfaces for automation](../json-api.md) |
| **In the code** | [`src/mux/inbox.rs`](../../src/mux/inbox.rs) · [`src/mux/wait.rs`](../../src/mux/wait.rs) · [`src/mux/fleet.rs`](../../src/mux/fleet.rs) |
| **Proved by** | [`fleet_inbox.rs`](../../tests/fleet_inbox.rs) · [`workflow.sh`](../../tests/workflow.sh) |

[Map of KOVAN](README.md)

<!-- end -->
