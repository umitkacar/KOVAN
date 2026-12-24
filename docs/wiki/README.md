# Map of KOVAN

KOVAN in 16 ideas. Each has one short page: what it is, how you see it, what it does not do, and where it stands in the code.

**New here?** [Install](../install.md), then [From zero](../from-zero.md). **You know the command?** [CLI reference](../cli.md). **A message you do not understand?** [Troubleshooting](../troubleshooting.md).

## What everything stands on

| Idea | In one sentence | It |
| --- | --- | --- |
| **[Server and session](server.md)** | The tmux server that owns your terminals. They live on when the window closes. | carries: [Sidebar](sidebar.md), [Agent state](agent-state.md), [Snapshot](snapshot.md), [Desk](desk.md), [Launch](launch.md), [Checkpoint and recovery](checkpoint.md), [Check-up and language](check-up.md) |
| **[Checkpoint and recovery](checkpoint.md)** | The layout, saved by itself, and brought back after a server is lost. Shells only. | keeps [Server and session](server.md), [Task board](board.md) |
| **[Check-up and language](check-up.md)** | Is this installation whole, and in which language does it speak? | reads [Server and session](server.md) |

## Seeing

| Idea | In one sentence | It |
| --- | --- | --- |
| **[Sidebar](sidebar.md)** | The list on the left of a window: every agent, its state, one key to go there. | runs on [Server and session](server.md)<br>shows [Agent state](agent-state.md), [Task board](board.md)<br>leads to [Attention](attention.md) |
| **[Agent state](agent-state.md)** | Works, needs you, done, on standby, down or unknown, always with the reason for it. | runs on [Server and session](server.md) |
| **[Live events](live-events.md)** | What Claude Code and Codex say about themselves through their own hooks. | makes surer [Agent state](agent-state.md) |
| **[The question of an agent](question.md)** | What an agent that needs you asks, word for word, with its choices. KOVAN never answers it. | reads [Snapshot](snapshot.md)<br>leads to [Attention](attention.md) |
| **[Snapshot](snapshot.md)** | All panes of a server in one reading, as JSON: who it is, its state, why, and when it was read. | reads [Agent state](agent-state.md), [Server and session](server.md) |
| **[Desk](desk.md)** | All agents on the left and one live terminal on the right, without moving a pane. | shows [Agent state](agent-state.md)<br>opens [Server and session](server.md)<br>reads [Snapshot](snapshot.md) |

## Reaching

| Idea | In one sentence | It |
| --- | --- | --- |
| **[Attention](attention.md)** | Who needs you now, in one list, and a command that waits until it is so. | waits for [Agent state](agent-state.md)<br>shows [Handoff](handoff.md) |
| **[Machines](machines.md)** | Agents on other computers over SSH, only on the computers that you have named. | is part of [Desk](desk.md)<br>reads [Agent state](agent-state.md) |
| **[Launch](launch.md)** | A new agent in a folder with a task. You see everything before anything starts. | opens [Server and session](server.md)<br>waits for [Agent state](agent-state.md) |

## Working together

| Idea | In one sentence | It |
| --- | --- | --- |
| **[Task board](board.md)** | A title and a lane for each pane, apart from what its agent does right now. | reads [Agent state](agent-state.md) |
| **[Handoff](handoff.md)** | Work goes from one pane to another with a note, and counts only when it is accepted. | moves [Task board](board.md) |
| **[Flow](flow.md)** | A queue of tasks for many agents: given, seen, accepted, started, asked, handed in. | gives work to [Agent state](agent-state.md)<br>runs on [Machines](machines.md)<br>leads to [Review](review.md) |
| **[Review](review.md)** | Read a change in the terminal, open the pull request, bring the comments to the agent. | waits for [Attention](attention.md) |

## Other pages

- [KOVAN master guide](../MASTER-GUIDE.md): What KOVAN wants to be
- [Roadmap](../ROADMAP.md): What comes next
- [Agent coordination backlog](../BACKLOG.md): What is not begun
- [Which workspace fits your workflow?](../comparison.md): KOVAN beside the others, with evidence
- [Which workspace fits your workflow?](../comparison-archive.md): The older comparison
- [Desktop comparison](../competition.md): The desktop comparison
- [Desktop quality review](../quality-audit.md): A review of the desktop
- [Verify a candidate](../testing.md): How a candidate is verified
- [iTerm2 front end](../iterm2.md): The front end for iTerm2, a preview
- [CLI reference](../cli.md): Every command and flag

## How this map stays true

It is made from [`concepts.json`](concepts.json) and from the program: 39 commands, 15 settings, 15 pane options, 72 modules and 66 tests. `make check` fails when one of them has no concept, or when a page names one that does not exist. Names and the most important numbers are checked by the script; the sentences were read against the code by the people who built it. The whole graph is [`graph.json`](../graph.json), for a program to read.
