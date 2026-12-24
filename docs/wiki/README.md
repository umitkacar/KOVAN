# Map of KOVAN

KOVAN in 16 ideas. Each has one short page: what it is, how you see it, what it does not do, and where it stands in the code.

**New here?** [Install](../install.md), then [From zero](../from-zero.md). **You know the command?** [CLI reference](../cli.md). **A message you do not understand?** [Troubleshooting](../troubleshooting.md).

```mermaid
flowchart LR
  subgraph ground["What everything stands on"]
    server["Server and session"]
    checkpoint["Checkpoint and recovery"]
    check-up["Check-up and language"]
  end
  subgraph see["Seeing"]
    sidebar["Sidebar"]
    agent-state["Agent state"]
    live-events["Live events"]
    question["The question of an agent"]
    snapshot["Snapshot"]
    desk["Desk"]
  end
  subgraph act["Reaching"]
    attention["Attention"]
    machines["Machines"]
    launch["Launch"]
  end
  subgraph work["Working together"]
    board["Task board"]
    handoff["Handoff"]
    flow["Flow"]
    review["Review"]
  end
  sidebar -->|runs on| server
  sidebar -->|shows| agent-state
  sidebar -->|shows| board
  sidebar -->|leads to| attention
  agent-state -->|runs on| server
  live-events -->|makes surer| agent-state
  question -->|reads| snapshot
  question -->|leads to| attention
  snapshot -->|reads| agent-state
  snapshot -->|reads| server
  attention -->|waits for| agent-state
  attention -->|shows| handoff
  desk -->|shows| agent-state
  desk -->|opens| server
  desk -->|reads| snapshot
  machines -->|is part of| desk
  machines -->|reads| agent-state
  launch -->|opens| server
  launch -->|waits for| agent-state
  board -->|reads| agent-state
  handoff -->|moves| board
  flow -->|gives work to| agent-state
  flow -->|runs on| machines
  flow -->|leads to| review
  checkpoint -->|keeps| server
  checkpoint -->|keeps| board
  review -->|waits for| attention
  check-up -->|reads| server
```

## What everything stands on

- **[Server and session](server.md)** The tmux server that owns your terminals. They live on when the window closes.
- **[Checkpoint and recovery](checkpoint.md)** The layout, saved by itself, and brought back after a server is lost. Shells only.
- **[Check-up and language](check-up.md)** Is this installation whole, and in which language does it speak?

## Seeing

- **[Sidebar](sidebar.md)** The list on the left of a window: every agent, its state, one key to go there.
- **[Agent state](agent-state.md)** Works, needs you, done, on standby, down or unknown, always with the reason for it.
- **[Live events](live-events.md)** What Claude Code and Codex say about themselves through their own hooks.
- **[The question of an agent](question.md)** What an agent that needs you asks, word for word, with its choices. KOVAN never answers it.
- **[Snapshot](snapshot.md)** All panes of a server in one reading, as JSON: who it is, its state, why, and when it was read.
- **[Desk](desk.md)** All agents on the left and one live terminal on the right, without moving a pane.

## Reaching

- **[Attention](attention.md)** Who needs you now, in one list, and a command that waits until it is so.
- **[Machines](machines.md)** Agents on other computers over SSH, only on the computers that you have named.
- **[Launch](launch.md)** A new agent in a folder with a task. You see everything before anything starts.

## Working together

- **[Task board](board.md)** A title and a lane for each pane, apart from what its agent does right now.
- **[Handoff](handoff.md)** Work goes from one pane to another with a note, and counts only when it is accepted.
- **[Flow](flow.md)** A queue of tasks for many agents: given, seen, accepted, started, asked, handed in.
- **[Review](review.md)** Read a change in the terminal, open the pull request, bring the comments to the agent.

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

It is made from [`concepts.json`](concepts.json) and from the program: 38 commands, 14 settings, 14 pane options, 66 modules and 60 tests. `make check` fails when one of them has no concept, or when a page names one that does not exist. Names and the most important numbers are checked by the script; the sentences were read against the code by the people who built it. The whole graph is [`graph.json`](../graph.json), for a program to read.
