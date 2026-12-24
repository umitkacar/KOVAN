# The question of an agent

**What an agent asks right now, as data: the heading, the command, every choice.** So a script, a phone or another screen can show the same words that stand in the terminal.

## See it

```sh
kovan -L kovan question PIN
```

`PIN` is the full address of the pane, from `kovan -L kovan snapshot`. Without an agent you can try it on a screen that you have kept:

```sh
kovan classify --agent claude --question < screen.txt
```

It prints the question, or `null` when KOVAN recognizes none.

## What is in it

| Field | What it says |
| --- | --- |
| `kind` | `permission`, `choice`, `start` (before the first task) or `unknown` |
| `title`, `detail` | The heading, and the rows below it |
| `command` | Only what the program itself sets apart as the command |
| `choices` | Each choice with its number, and which one is marked |
| `truncated` | Something is missing, for example because the screen was too low |
| `altered` | A sign that nobody can see was replaced, so that a command cannot look like another |

## What it does not do

- **It never answers.** There is no option for it. You answer in the terminal, or in an app that you have paired with your computer.
- **`null` is no all-clear.** KOVAN recognizes no question on this screen; a form that it does not know can stand there.
- **It knows two agents,** Claude Code and Codex. For every other one the answer is `null`.
- **It does not guess.** A question that cannot be taken apart comes as `unknown` with empty texts. A pane in copy mode or a scrolled agent gives an error, because a question could wait below.
- **It holds words of the agent,** also commands and paths. Look before you pass it on.

<!-- made by scripts/docs-graph.py -->

## Near it

- It reads: [Snapshot](snapshot.md). All panes of a server in one reading, as JSON: who it is, its state, why, and when it was read.
- It leads to: [Attention](attention.md). Who needs you now, in one list, and a command that waits until it is so.

| | |
| --- | --- |
| **Commands** | [`kovan question`](../cli.md#question) |
| **Go deeper** | [JSON interfaces for automation](../json-api.md) |
| **In the code** | [`src/mux/question.rs`](../../src/mux/question.rs) · [`src/detect/question.rs`](../../src/detect/question.rs) · [`src/detect/question_tests.rs`](../../src/detect/question_tests.rs) |
| **Proved by** | [`question.sh`](../../tests/question.sh) |

[Map of KOVAN](README.md)

<!-- end -->
