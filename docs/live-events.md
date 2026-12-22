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

`@kovan-hook` on the pane has fourteen fields, separated by `/`: version (`2`), time of the event that decided the signal, provider, signal, background commands, sub-agents and other tasks without a process, watches, agent process with its start, last turn boundary, last clearing of tools, last clearing of sub-agents, open question of the main turn, open questions of sub-agents, open tools. An empty field is `-`. A question of a sub-agent is a short hash of the sub-agent and a time. An open tool is a short hash of its call, the time of its start and the time when its turn ended, or `0`. All times are milliseconds since the computer was started, so setting the clock changes nothing. There is no prompt, answer, tool name, command, path or provider ID in it.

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
| `SubagentStop` | yes, see below | not seen in the runs | the question of this sub-agent is closed |
| `SessionEnd` | yes | yes | `ended` |
| a crash | nothing | nothing | the process has to tell |

Three traps:

- **There is no event for the answer to a permission.** The question closes with the end of the last open tool, with the end of the turn or with the next prompt. Until then the screen has to say whether it is still there.
- **`SubagentStop` also comes without a sub-agent**, about a second after an ordinary `Stop`. So it says nothing about the turn. Of a sub-agent only a permission request is used, and what closes it: the end of the next tool of the same sub-agent, or its own end. The main turn and other sub-agents go on beside it and do not close it. An Esc does, and so does a `Stop` of Claude that lists no sub-agent.
- **Codex does not report the end of a command that it left running.** Such a command stays open in the record, also after an Esc. At the next prompt or turn end it is taken out if no process from its turn lives below the agent.

## Screen and hook together

`snapshot` shows one state and keeps every fact with its witness in `signals`. The first line that fits decides:

| Case | State | `state_reason` |
|---|---|---|
| The pane ended, or the screen shows a question | as the screen says | the screen's |
| A question is open in the record, and the screen shows no work of the turn itself | `blocked` | `hook_question_open` |
| The turn is open | `working` | `hook_turn_open`, or the screen's |
| The turn is open, but the prompt is ready, the window has printed nothing for 3 s, and no process of an open tool lives below the agent | `idle` | the screen's |
| The turn is over for more than 1 s, and the screen shows work | as the screen says: a turn can start by itself | the screen's |
| Claude counted a sub-agent at its last `Stop`, or counted commands and something still runs below the agent | `working`, `work_mode` `background` | `hook_background_work` |
| Codex left a command running, and a process from that time lives below it | the same | `hook_background_work` |
| The same, but the process cannot be told from others | `unknown` | `hook_background_not_certain` |
| Anything else | as the screen says | the screen's |

- A hook never makes a pane `idle`. Only the screen can do that.
- An open question is not hidden: not by work in the background, by a watch or by another agent, and for the first second not even by work of the turn, because the screen is drawn later. The price: after a sub-agent got its answer, the pane can stay `blocked` until the next tool of that sub-agent ends, if the screen shows only background work.
- Old evidence stays old. `evidence_ms` and the `at_ms` of each fact are the time of the event and not of the reading. So a caller that asked for something at a certain moment can tell whether an answer is from before it. A record with a time that lies ahead of the reading is not used at all.
- A tool may run for hours. The age of its start ends nothing, as long as the agent process lives.
- A watch, such as Claude's Monitor, is a fact in `signals` and does not make the agent busy.
- A pane in copy mode cannot be read. Then the record alone says that a turn or a question is open.

## Limits

- One document of at most 4 MiB. A larger one is read to its end and ignored. One call ends after 200 ms at the latest. An event that is lost this way is not repeated.
- At most 16 open tools and 16 open questions of sub-agents; the oldest is dropped.
- If the end of a turn is lost, the pane stays `working` until its prompt is ready and its window is still. tmux counts the output of a whole window, so another pane that keeps printing in the same window can hold it there.
- If the start of a tool is lost, and that tool asks while another one runs, the end of the other one closes the question in the record. The screen still shows it.
- Hooks can overtake each other. Each part of the record has its own time: an event of an earlier turn opens no question and no tool, and an older question does not replace a newer one.
- Do not add `"async": true` to the hook. Both programs wait for a hook before they go on, and that keeps the start of a tool before its end.
- Linux only: on macOS KOVAN does not name the agent process yet, so nothing is recorded.
- Not tested: an API error, a tool that runs for minutes, a refusal by its menu entry, sub-agents in Codex, automatic compaction.
