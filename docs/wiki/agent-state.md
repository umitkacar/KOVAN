# Agent state

**One word for each agent, and the reason for it.** KOVAN reads what the terminal already shows. It asks the agent nothing and types nothing.

| On the screen | In JSON | It means |
| --- | --- | --- |
| WORKING | `working` | A turn is running, or work goes on behind it |
| NEEDS YOU | `blocked` | It waits for your answer or your permission |
| DONE | `done` | It has said that it has finished |
| STANDBY | `idle` | Its prompt is empty and ready |
| DOWN | `down` | The program has ended, its pane is still there |
| UNKNOWN | `unknown` | KOVAN cannot tell, and says so |

Four finer words can stand there: **APPROVAL** is a `blocked` that asks for a permission, **BACKGROUND** and **WAITING** are kinds of `working`, and **STALE** marks a row that was not read again in time.

## See it

Every agent of a session, with state and reason:

```sh
kovan -L kovan -t main list
```

`state` is the answer, `state_reason` the rule behind it, `state_source` the witness. To try a rule without an agent, give it a screen:

```sh
printf 'Allow command?\n' | kovan classify --agent codex
```

It prints `{"detail":"live_strong_blocker","state":"blocked"}`.

## Three witnesses

1. **The screen.** Rules for each known agent read the rows that are visible now. A question on the screen wins over the hooks.
2. **The agent's own hooks,** when you have added them. They know that a turn has begun before the screen shows it, and that a question is open. Only `kovan snapshot` joins them with the screen; `kovan list` reads the screen alone. [Live events](live-events.md)
3. **A report.** A program of yours can say it for its own pane: `kovan report codex blocked`. It counts for 30 seconds, so a program that has died cannot go on saying "working". Until then it wins over the screen: whoever reports, answers for it.

When the witnesses do not agree and neither is certain, the state is `unknown`.

## What it does not say

- **`idle` is no invitation.** An empty prompt does not say that the work was good, nor that the agent is free for you.
- **`done` is what the agent says.** Whether it is right, you see in the [review](review.md).
- **Scrolled up?** An old part of a conversation proves nothing about now. In copy mode the state is `unknown`. A Codex that is scrolled up in its own view reads NEEDS YOU, without a question: go back to the bottom.
- **An agent it does not know** is `unknown`, never `idle`.

## When it looks wrong

Look at the reason first: `state_reason` names the rule. [Troubleshooting](../troubleshooting.md) has the usual cases. A screen that is read wrongly makes a good report; take out what is private before you send it.

<!-- made by scripts/docs-graph.py -->

## Near it

- It runs on: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.
- Shows it: [Sidebar](sidebar.md). The list on the left of a window: every agent, its state, one key to go there.
- Makes it surer: [Live events](live-events.md). What Claude Code and Codex say about themselves through their own hooks.
- Reads it: [Snapshot](snapshot.md). All panes of a server in one reading, as JSON: who it is, its state, why, and when it was read.
- Waits for it: [Attention](attention.md). Who needs you now, in one list, and a command that waits until it is so.
- Shows it: [Desk](desk.md). All agents on the left and one live terminal on the right, without moving a pane.
- Reads it: [Machines](machines.md). Agents on other computers over SSH, only on the computers that you have named.
- Waits for it: [Launch](launch.md). A new agent in a folder with a task. You see everything before anything starts.
- Reads it: [Task board](board.md). A title and a lane for each pane, apart from what its agent does right now.
- Gives work to it: [Flow](flow.md). A queue of tasks for many agents: given, seen, accepted, started, asked, handed in.

| | |
| --- | --- |
| **Commands** | [`kovan classify`](../cli.md#classify) · [`kovan report`](../cli.md#report) · [`kovan observe`](../cli.md) |
| **Settings** | [`KOVAN_ACTIVITY_FILE`](../settings.md) |
| **Pane options** | [`@kovan-agent`](../settings.md#pane-options) · [`@kovan-report`](../settings.md#pane-options) · [`@kovan-report-owner`](../settings.md#pane-options) · [`@kovan-sample`](../settings.md#pane-options) |
| **Go deeper** | [KOVAN Agent State Engine v2](../agent-state-v2.md) |
| **In the code** | [`src/detect/mod.rs`](../../src/detect/mod.rs) · [`src/detect/manifest.rs`](../../src/detect/manifest.rs) · [`src/detect/claude_capture.rs`](../../src/detect/claude_capture.rs) · [`src/detect/launcher.rs`](../../src/detect/launcher.rs) · [`src/detect/startup.rs`](../../src/detect/startup.rs) · [`src/mux/join.rs`](../../src/mux/join.rs) · [`src/mux/lifecycle.rs`](../../src/mux/lifecycle.rs) · [`src/mux/home/activity.rs`](../../src/mux/home/activity.rs) · [`src/observe.rs`](../../src/observe.rs) · [`src/observe/basic.rs`](../../src/observe/basic.rs) · [`src/observe/claude.rs`](../../src/observe/claude.rs) · [`src/observe/codex.rs`](../../src/observe/codex.rs) · [`src/observe/petri.rs`](../../src/observe/petri.rs) · [`src/observe/petri/orders.rs`](../../src/observe/petri/orders.rs) · [`src/observe/timeline.rs`](../../src/observe/timeline.rs) |
| **Proved by** | [`join.sh`](../../tests/join.sh) · [`report.sh`](../../tests/report.sh) · [`behind_shell.sh`](../../tests/behind_shell.sh) · [`osc_progress.rs`](../../tests/osc_progress.rs) · [`observe_v2.rs`](../../tests/observe_v2.rs) |

[Map of KOVAN](README.md)

<!-- end -->
