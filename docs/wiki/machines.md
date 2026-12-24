# Machines

**Agents on several computers in one list, over the SSH that you have already.** No account, no server in between. The desk and the list speak only with the computers in your file.

## See it

Write `machines.toml`:

```toml
[[machine]]
name = "here"

[[machine]]
name = "office"
ssh = "me@office"
input = true
```

```sh
kovan machines machines.toml
kovan desk --machines machines.toml
```

The first prints who is there. The second is the [desk](desk.md) for all of them. A file holds 1 to 16 computers. Each needs KOVAN, and an SSH login that asks for no password.

## Watching and typing

- Each computer is for watching. `input = true` lets you type there, and only there.
- When a computer does not answer, its row stays and says so. The others go on.
- When a connection breaks, you choose again. Your keys are never sent on to the next one.

## Only for a moment

`kovan remote office` opens KOVAN there in this terminal, as `ssh` would. `kovan remote --print office` shows the command first.

To hand a task to an agent over there: `kovan transfer`, a [handoff](handoff.md) between computers.

## What it does not do

- **It finds nobody by itself.** The desk knows the computers of the file, and `kovan remote` the one that you type.
- **It opens no port.** It is your SSH, with your keys and your rules.
- **A name is no proof.** Who a computer is, says the host key of SSH. Do not switch off that check.
- **It wakes no computer.** What does not answer is shown as not answering.

More: [the long page](../machines.md), and [how a network is tried](../network-test.md).

<!-- made by scripts/docs-graph.py -->

## Near it

- It is part of: [Desk](desk.md). All agents on the left and one live terminal on the right, without moving a pane.
- It reads: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.
- Runs on it: [Flow](flow.md). A queue of tasks for many agents: given, seen, accepted, started, asked, handed in.

| | |
| --- | --- |
| **Commands** | [`kovan machines`](../cli.md#machines) · [`kovan roster`](../cli.md#roster) · [`kovan remote`](../cli.md#remote) |
| **Settings** | [`KOVAN_SSH_CONFIG`](../settings.md) |
| **Go deeper** | [Live machine desk](../machines.md) · [Three-endpoint network test](../network-test.md) |
| **In the code** | [`src/mux/machines.rs`](../../src/mux/machines.rs) · [`src/mux/machines/desk.rs`](../../src/mux/machines/desk.rs) · [`src/mux/machines/roster.rs`](../../src/mux/machines/roster.rs) · [`src/extras.rs`](../../src/extras.rs) |
| **Proved by** | [`machines.sh`](../../tests/machines.sh) · [`network.py`](../../tests/network.py) |

[Map of KOVAN](README.md)

<!-- end -->
