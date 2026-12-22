[Command reference](cli.md#hook) / [Agent State v2](agent-state-v2.md)

# Live events of Claude Code and Codex

Both programs can run a command when something happens to them. `kovan hook` is such a command. It turns the event into one small record on the agent's pane. [`kovan snapshot`](json-api.md#snapshot) joins the record with the screen. The other commands still read the screen alone. Without hooks nothing changes anywhere.

## Switch it on

KOVAN writes no settings. Print them, read them, and add them yourself:

```sh
kovan hook --print claude   # for a Claude Code settings file
kovan hook --print codex    # for a Codex hooks.json
```

Codex runs a new or changed hook only after you trusted it with `/hooks`.

## The record

`@kovan-hook` on the pane has twelve fields, separated by `/`: version, time of the event that decided the signal, provider, signal, background tasks, watches, agent process with its start, last turn boundary, last clearing of tools, open question of the main turn, open question of a sub-agent, open tools. An empty field is `-`. An open tool is a short hash of its call and a time. All times are milliseconds since the computer was started, so setting the clock changes nothing. There is no prompt, answer, tool name, command, path or provider ID in it.

The record belongs to one agent process. Another agent in the same shell starts with an empty one. An agent that this agent runs as a tool, such as `codex exec` or `claude -p`, writes nothing into it.

**The record is a hint and not a proof.** Each command that the agent runs could call `kovan hook` as well and say something else. So no dispatch, merge or approval may rest on it alone, and a question on the screen wins over a record without one.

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
- **`SubagentStop` also comes without a sub-agent**, about a second after an ordinary `Stop`. It is not used. Of a sub-agent only a permission request is used, and the end of its next tool, which closes that request. The main turn goes on beside it and does not close it.
- **Codex does not report the end of a command that it left running.** Such a command stays open in the record.

## Screen and hook together

`snapshot` shows one state and keeps every fact with its witness in `signals`. The first line that fits decides:

| Case | State | `state_reason` |
|---|---|---|
| The pane ended, or the screen shows a question | as the screen says | the screen's |
| A question is open in the record, and the screen shows no work | `blocked` | `hook_question_open` |
| The turn is open | `working` | `hook_turn_open`, or the screen's |
| The turn is open, but the prompt is ready and the window has printed nothing for 3 s | `idle` | the screen's |
| The turn is over for more than 1 s, and the screen shows work | as the screen says: a turn can start by itself | the screen's |
| Claude counted background tasks, and something still runs below the agent | `working`, `work_mode` `background` | `hook_background_work` |
| Codex left a command running, and a process from that time lives below it | the same | `hook_background_work` |
| The same, but the process cannot be told from others | `unknown` | `hook_background_not_certain` |
| Anything else | as the screen says | the screen's |

- A hook never makes a pane `idle`. Only the screen can do that.
- An open question is not hidden: for the first second not even by work on the screen, because the screen is drawn later.
- A tool may run for hours. The age of its start ends nothing, as long as the agent process lives.
- A watch, such as Claude's Monitor, is a fact in `signals` and does not make the agent busy.
- A pane in copy mode cannot be read. Then the record alone says that a turn or a question is open.

## Limits

- One document of at most 4 MiB. A larger one is read to its end and ignored. One call ends after 200 ms at the latest. An event that is lost this way is not repeated.
- At most 16 open tools; the oldest is dropped.
- Hooks can overtake each other. Each part of the record has its own time: an event of an earlier turn opens no question and no tool, and an older question does not replace a newer one.
- Do not add `"async": true` to the hook. Both programs wait for a hook before they go on, and that keeps the start of a tool before its end.
- Linux only: on macOS KOVAN does not name the agent process yet, so nothing is recorded.
- Not tested: an API error, a tool that runs for minutes, a refusal by its menu entry, sub-agents in Codex, automatic compaction.
