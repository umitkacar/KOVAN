[Master guide](MASTER-GUIDE.md) / [Operator reference](machines.md)

# Roadmap

The release sequence follows acceptance evidence. An implementation in a review branch is not a published release.

| Phase | Scope | Exit evidence |
| --- | --- | --- |
| 0.7 · baseline | Operator handoffs, inbox, waits and recovery | Keep journal and focus tests green. The target task must not change without operator approval. |
| 0.8 · machine desk | Live multi-server desk, SSH route, task proposal, roster visibility, user install | Two real tmux servers can share pane IDs. When one server disconnects, the other must keep working. The receiving operator explicitly accepts a pending title. |
| Network validation | Separate Linux machines, then macOS, SSH route loss and recovery | Prove the selected host receives input exactly once. Link-loss and wrong-target tests on a real network must be recorded. |
| Transport integration | Optional, independently versioned transport and roster adapters | Map a machine identity to an approved endpoint without trusting display labels. Even if the transport changes, the target identity and permission boundary must be preserved. |
| Usability and packaging | Clean installation on a fresh account, accessibility and upgrade path | Measure time to a working first session. The user must be able to complete installation without modifying another program's files. |
| 0.9 · personal desktop | [Flow](flow.md), interactive threads, explicit start, alerts, review and bounded inventory | [Duplicate-delivery check](competition.md#local-contention-trial), private tmux scenarios, [network trial](competition.md#two-computer-trial) |
| Separate app · phone | [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app), an iPhone app with a small server on your own computer | Pairing, reading, typing and allowing one request were used on a physical iPhone. Refusing, stopping an agent and typing over a mobile network still need a recorded check there. |

**Transport boundary** · KOVAN chooses among SSH aliases that you name. It does not discover machines, open tunnels or prove that two aliases are one computer. The roster is shown and is never an address. [Name the routes of one computer](machines.md#prefer-ethernet-then-wi-fi-then-tailscale)

## Coordination milestones

| Increment | Owner of the decision | Exit check |
| --- | --- | --- |
| A01–A03 · Observe | Operator | Resolve the provider and state independently. Verify that a candidate that appears idle is fresh, authorized and suitable. |
| A04–A06 · Deliver | Recipient | Separate recorded, seen, accepted and started. Do not count a task that reached the inbox as started. |
| A07–A10 · Verify | Reviewer | Report a stall once and return a verifiable outcome to the origin. Link the question, the answer and the result to the correct task. |
| A11–A12 · Automate later | Operator | Opt in, limit each attempt to one worker and keep a stop control. The phone app has [its own table](https://github.com/umitkacar/kovan-z-app/blob/main/docs/parity.md). |

See the [prioritized backlog](BACKLOG.md) for the state model, usability fixes and exact tests.

## Current evidence

The desktop candidate combines [coordinated work](flow.md) with the [machine desk](machines.md). It passed two-computer Linux application recovery and local duplicate-delivery checks. The opt-in action is restricted to inventory. Persistent cloud agents and company policy engines are outside the scope. The phone client is a program of its own: [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app).

**Next validation** · A lost reply between a Mac and a Linux machine, with the queue on either side, [passed](BACKLOG.md#evidence-against-the-checks), a killed server was [rebuilt](comparison.md#roadmap-to-lead) on both systems, and a Linux computer that restarted under an open desk came back by itself. What is left: lose the network itself, restart a Mac under an open desk, and run the [matched timing protocol](competition.md#how-to-measure-a-lead). The [backlog](BACKLOG.md) identifies which checks still need field evidence.

## Comparison policy

Preserve the [historical matrix](comparison-archive.md). The [desktop comparison](competition.md) uses the same checks without mobile interaction for all products. Re-score only on reproducible evidence. Measure time, missed notifications, incorrect focus and recovery separately before claiming an advantage.
