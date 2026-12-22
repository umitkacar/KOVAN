[Command reference](cli.md#hook) / [Agent State v2](agent-state-v2.md)

# Live events of Claude Code and Codex

Both programs can run a command when something happens to them. `kovan hook` is such a command. It turns the event into one small record on the agent's pane. **No state uses the record yet.** Today's detection from the screen is unchanged.

## Switch it on

KOVAN writes no settings. Print them, read them, and add them yourself:

```sh
kovan hook --print claude   # for a Claude Code settings file
kovan hook --print codex    # for a Codex hooks.json
```

Codex runs a new or changed hook only after you trusted it with `/hooks`.

## The record

`@kovan-hook` on the pane, ten fields without the leading version: time of the event, provider, signal, background tasks, watches, agent process with its start, open question, open tools. An open tool is a short hash of its call and a time. There is no prompt, answer, tool name, command, path or provider ID in it.

The record belongs to one agent process. Another agent in the same shell starts with an empty one.

## What the events mean

Measured on Linux with Claude Code 2.1.354 and Codex 0.179.0, in 19 short scenarios. The times are examples, not limits.

| Event | Claude Code | Codex | Recorded as |
|---|---|---|---|
| `SessionStart` | 0.3 s after the start | with the first prompt | `idle`. After a compaction: nothing |
| `UserPromptSubmit` | after 0.1 s. Also when a background task ends | after 0.7 s | `working` |
| `PreToolUse` | yes | yes | `executing`, and the tool is open |
| `PermissionRequest` | at once | at once | an open question |
| `PostToolUse` | yes | yes | `working`, and the tool is closed |
| `Stop` | with a list of background tasks | without one | `done`, with their number for Claude |
| `Interrupt` (Esc) | after 0.1 s, `Stop` does not come | after 0.05 s | `interrupted` |
| `StopFailure` | not seen in the runs | not there | `failed` |
| `PreCompact`, `PostCompact` | yes | yes | `working`, then `done` if a person asked for it |
| `SessionEnd` | yes | yes | `ended` |
| a crash | nothing | nothing | the process has to tell |

Three traps:

- **There is no event for the answer to a permission.** The question closes with the end of the last open tool, with the end of the turn or with the next prompt. Until then the screen has to say whether it is still there.
- **`SubagentStop` also comes without a sub-agent**, about a second after an ordinary `Stop`. It is not used. Of a sub-agent only a permission request is used.
- **Codex does not report the end of a command that it left running.** Such a command stays open in the record.

## Limits

- One document of at most 4 MiB. One call ends after 200 ms at the latest. An event that is lost this way is not repeated.
- At most 16 open tools; the oldest is dropped.
- Hooks can overtake each other. An older event closes or opens its own tool and decides nothing else.
- Linux only: on macOS KOVAN does not name the agent process yet, so nothing is recorded.
- Not tested: an API error, a tool that runs for minutes, a refusal by its menu entry, sub-agents in Codex, automatic compaction.
