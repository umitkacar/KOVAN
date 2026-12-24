# Launch

**A new agent in a folder, with its first task.** Before anything starts you see the program, the folder and the task, and you press Enter.

## See it

From a terminal outside tmux. The first one costs nothing, since it is only a shell:

```sh
kovan launch shell "$PWD" "Look around"
kovan launch claude "$PWD" "Read the README and tell me what is missing"
```

**Enter** starts it, **q** and Enter does not. `kovan` alone opens Home, where you choose sessions with the keys. `kovan demo` shows three agents that are none, without a network.

The task can stay away: the agent opens and waits for you. `--session` gives its session a name.

```sh
kovan launch claude "$PWD" --session shop
```

## From a script

```sh
kovan launch claude "$PWD" "Read the README" --yes --wait --json
```

`--wait` looks at the new pane until something is known:

| Exit | What it means |
| ---: | --- |
| `0` | It has begun |
| `3` | It asks something first, for example whether to trust the folder |
| `4` | Nothing was started |
| `124` | Not known in time, 60 seconds without `--timeout-ms` |
| `1` | It has ended, or KOVAN refused. The line says why |

## Two agents in one folder

They can overwrite each other's files. When one sits there already, in the folder, inside it or above it, the preview warns you. With `--yes` nobody would read the warning, so nothing starts. `--shared` says that you mean it.

## What it does not do

- **It gives no permission in your place.** KOVAN never adds an option that lets an agent skip its own questions.
- **It takes no long text.** A task has 1 to 120 characters, no `-` in front and no `;` at its end. Longer words belong into a file that the agent reads.
- **It keeps no secret.** The task stands in the list of processes and in the history of your shell. Put no password into it.
- **It does not work on a server that somebody manages** for you.
- **It passes no session on.** A new agent begins with a session of its own, also when another agent launches it. [What is taken away](../../SECURITY.md#the-session-of-an-agent)
- **Begun is not understood.** Look at the first answer.

<!-- made by scripts/docs-graph.py -->

## Near it

- It opens: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.
- It waits for: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.

| | |
| --- | --- |
| **Commands** | [`kovan home`](../cli.md#home) · [`kovan launch`](../cli.md) · [`kovan demo`](../cli.md#demo) |
| **Go deeper** | [From zero](../from-zero.md) · [Getting started](../getting-started.md) · [Three ways to try KOVAN](../examples.md) · [Start a task and recover a workspace](../workspace-recovery.md) |
| **In the code** | [`src/mux/home.rs`](../../src/mux/home.rs) · [`src/mux/home/fresh.rs`](../../src/mux/home/fresh.rs) · [`src/mux/launch.rs`](../../src/mux/launch.rs) · [`src/of_a_session.rs`](../../src/of_a_session.rs) · [`src/sample.rs`](../../src/sample.rs) |
| **Proved by** | [`launch.sh`](../../tests/launch.sh) · [`launch_wait.sh`](../../tests/launch_wait.sh) · [`launch_name.sh`](../../tests/launch_name.sh) · [`launch_shared.sh`](../../tests/launch_shared.sh) · [`folder_names.sh`](../../tests/folder_names.sh) · [`of_a_session.sh`](../../tests/of_a_session.sh) · [`groups.rs`](../../tests/groups.rs) · [`demo.py`](../../tests/demo.py) |

[Map of KOVAN](README.md)

<!-- end -->
