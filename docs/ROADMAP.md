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
| Separate integration · mobile | A separate companion for operator decisions | Test on a physical phone after the host workflow is stable. The phone phase comes after live desktop validation. |

## Coordination milestones

| Increment | Owner of the decision | Exit check |
| --- | --- | --- |
| A01–A03 · Observe | Operator | Resolve the provider and state independently. Verify that a candidate that appears idle is fresh, authorized and suitable. |
| A04–A06 · Deliver | Recipient | Separate recorded, seen, accepted and started. Do not count a task that reached the inbox as started. |
| A07–A10 · Verify | Reviewer | Report a stall once and return a verifiable outcome to the origin. Link the question, the answer and the result to the correct task. |
| A11–A12 · Automate later | Operator | Opt in, limit each attempt to one worker and keep a stop control. Validate the phone phase separately. |

See the [prioritized backlog](BACKLOG.md) for the state model, usability fixes and exact tests.

## Current evidence

The desktop candidate combines [coordinated work](flow.md) with the [machine desk](machines.md). It passed two-computer Linux application recovery and local duplicate-delivery checks. The opt-in action is restricted to inventory. Persistent cloud agents, company policy engines and a phone client are outside the desktop scope.

**Next validation** · Repeat a lost reply with simultaneous writers on independent hosts. Interrupt work at each boundary, check recovery on macOS, and run the [matched timing protocol](competition.md#how-to-measure-a-lead). The [backlog](BACKLOG.md) identifies which checks still need field evidence.

## Comparison policy

Preserve the [historical matrix](comparison-archive.md). The [desktop comparison](competition.md) uses the same checks without mobile interaction for all products. Re-score only on reproducible evidence. Measure time, missed notifications, incorrect focus and recovery separately before claiming an advantage.
