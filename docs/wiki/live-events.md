# Live events

**Claude Code and Codex can say by themselves what happens to them.** With their hooks KOVAN knows the moment a turn begins, that a question is open, and that work goes on in the background. Without them it reads the screen, and everything else works.

## See it

KOVAN changes no settings of your agents. It prints the lines, you read them and put them in:

```sh
kovan hook --print claude
kovan hook --print codex
```

Codex runs a new hook only after you have trusted it with `/hooks`. Afterwards you can read what one agent did since it began, as far back as 256 changes of state:

```sh
kovan -L kovan timeline PIN
```

`PIN` is the full address of a pane. `kovan -L kovan snapshot` has it for each one.

Only `kovan snapshot`, `kovan question` and `kovan timeline` use what the hooks say. The sidebar and `kovan list` go on reading the screen.

## Screen and hook together

- A question on the screen wins over a record without one.
- A hook never makes a pane `idle`. Only the screen can do that.
- Old evidence stays old: the time is that of the event and not of your look.
- When a process cannot be told from others, the state is `unknown` and says why.

## What it does not say

- **It is a hint and not a proof.** Every command that an agent runs could write such a record. Let no merge and no approval rest on it alone.
- **Nobody reports the answer to a permission.** Neither program has an event for it. The question closes when its tool, its turn or its sub-agent ends, or with the next prompt.
- **A crash reports nothing.** Then the process has to tell.
- **It keeps no words.** Times, kinds and numbers go into the record, no prompt and no command.

Each event of both programs, and what KOVAN makes of it, is in the [long page](../live-events.md).

<!-- made by scripts/docs-graph.py -->

## Near it

- It makes surer: [Agent state](agent-state.md). Works, needs you, done, on standby, down or unknown, always with the reason for it.

| | |
| --- | --- |
| **Commands** | [`kovan hook`](../cli.md#hook) · [`kovan timeline`](../cli.md#timeline) |
| **Pane options** | [`@kovan-hook`](../settings.md#pane-options) · [`@kovan-timeline`](../settings.md#pane-options) |
| **Go deeper** | [Live events of Claude Code and Codex](../live-events.md) |
| **In the code** | [`src/mux/hook.rs`](../../src/mux/hook.rs) · [`src/mux/timeline.rs`](../../src/mux/timeline.rs) · [`src/observe/hook.rs`](../../src/observe/hook.rs) · [`src/observe/history.rs`](../../src/observe/history.rs) · [`src/observe/hook/orders.rs`](../../src/observe/hook/orders.rs) |
| **Proved by** | [`hook.sh`](../../tests/hook.sh) · [`timeline.sh`](../../tests/timeline.sh) · [`timeline.rs`](../../tests/timeline.rs) · [`same_folder.sh`](../../tests/same_folder.sh) |

[Map of KOVAN](README.md)

<!-- end -->
