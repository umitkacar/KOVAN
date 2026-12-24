# Flow

**Many tasks, many agents, and at every moment it is known whose turn it is.** Flow is a queue on your computer. It gives a task to a pane that is free and can do it, and keeps each step.

## See it

A pane that reviews, and a task for it:

```sh
kovan -L kovan flow studio enroll reader review %2
kovan -L kovan flow studio submit docs1 author review "Check the install guide"
kovan -L kovan flow studio desk
```

## The way of a task

```text
waiting → recorded → seen → accepted → running → result → verified
                                          ⇅
                                       question
```

`status` has a list of who waits for whom, the oldest first:

```text
  WAITS FOR                 SINCE    TASK          TITLE
  a reviewer                14 min   docs1         Check the install guide
```

After five minutes without an answer to an offer, or without a sign of life, Flow notes it for the one who gave the task. It takes nothing away from anybody.

## Who checks?

Never the one who did the work. `verify` runs in the pane of another agent. With `--subject` the result names its version, for example a commit, and a review of another version is refused.

## What it does not do

- **It starts no model and types into no pane.** An offer is a note. Somebody, or a script of yours, has to take it.
- **It believes what it is told.** `started` and `result` are the words of the one who says them. Verified means that another one has looked.
- **It does not run in the background.** It looks at the clock when somebody asks, or while `kovan flow studio watch author 600` runs.
- **It does not repeat by itself.** A failed task is tried again when you say `retry`.
- **It is for one person.** All agents work under your account, and their names are labels and no locks.

Every step with its command is in the [long page](../flow.md).

<!-- made by scripts/docs-graph.py -->

## Near it

- It gives work to: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- It runs on: [Machines](machines.md). Agents on other computers over SSH, only on the computers that you have named.
- It leads to: [Review](review.md). Read a change in the terminal, open the pull request, bring the comments to the agent.

| | |
| --- | --- |
| **Commands** | [`kovan flow`](../cli.md#flow) |
| **Go deeper** | [Follow a task from request to review](../flow.md) |
| **In the code** | [`src/mux/machines/flow.rs`](../../src/mux/machines/flow.rs) · [`src/mux/machines/flow/claims.rs`](../../src/mux/machines/flow/claims.rs) · [`src/mux/machines/flow/desk.rs`](../../src/mux/machines/flow/desk.rs) |
| **Proved by** | [`flow.sh`](../../tests/flow.sh) · [`flow_claims.sh`](../../tests/flow_claims.sh) · [`flow_race.py`](../../tests/flow_race.py) |

[Map of KOVAN](README.md)

<!-- end -->
