# KOVAN Agent State Engine v2 • Claude Code and Codex

## Decision

Use provider events for observations and task evidence for decisions. A session, a turn, a child task, and an assignment have different lifetimes. The twenty labels below describe several dimensions. The absence of evidence is **UNKNOWN**, never a free slot. Availability, progress and verification are separate decisions.

## Trigger map

**D** is a direct signal for the named scope. **C** requires correlation, metadata or a policy. **K** requires a KOVAN or external task record. These are design options. Only the preview subset below runs in this change.

| Label | Claude Code | Codex | Required check |
|---|---|---|---|
| IDLE | D live process `status=idle` | D loaded thread `idle` | Never treat idle as assignment permission. |
| STANDBY | K duty record | K duty record | Explicit on-call schedule in force. |
| QUEUED | K assignment queue | K assignment queue | A queue receipt precedes start. |
| SCHEDULED | K scheduled run | K scheduled run | Named schedule and next due time. |
| WORKING | D `status=busy` | D `turn/started` or active thread with empty flags | Coarse activity. An outstanding request takes priority. |
| THINKING | C no general live reasoning signal assumed | D `item/started` of type `reasoning` | An item type is sufficient. Never collect reasoning text. |
| EXECUTING | C tool start and matching result. PreToolUse alone precedes permission | D started command, file change or tool call | End on matching item completion or interrupted turn. |
| TESTING | C known test runner started | C command execution linked to a test plan | Verify run ID and exit status. No guesses from arbitrary text. |
| REVIEWING | C assigned review with a matched start | D `enteredReviewMode` item | Exit review on a matching event. Independent verification is separate. |
| BACKGROUND | D background session kind or named running child | C known background operation or subagent with independent lifecycle | Session kind is not a count of children. |
| MONITORING | C confirmed active Monitor subscription | C active, registered watch with a target | Require a watch ID, target, lease and stop condition. A timer alone proves nothing. |
| DELEGATED | C SubagentStart correlated to a handoff | C completed spawn or handoff with child acknowledgement | Do not mark the child as started from a dispatch attempt. |
| WAITING | D `waiting` with input, dialog or worker reason | D `waitingOnUserInput` or active sleep/wait item | Retain the reason and expected resumption event. |
| APPROVAL | D `waitingFor=permission prompt` or sandbox request | D `waitingOnApproval` | Request hooks can resolve automatically. Clear on resolution. |
| PAUSED | D SDK task update `paused` | D goal status `paused` | Interrupted does not imply resumable. |
| BLOCKED | D background session `blocked` | D goal status `blocked` | Distinguish authorization, input and operational failures. |
| STALLED | K progress deadline | K progress deadline | Require fresh evidence, no progress, and no legitimate wait. |
| DONE | D background session `done` or SDK task completion | D completed turn or complete goal | Always show scope. A completed turn is not verified work. |
| FAILED | D background `failed` or StopFailure for a turn | D failed turn | A failed tool can be recovered within the same turn. |
| OFFLINE | C confirmed endpoint loss | C confirmed endpoint loss | One probe failure, an absent PID or `notLoaded` is insufficient. |

Keep `stopped`, `interrupted`, and `killed` as explicit source outcomes. Preserve simultaneous facts such as **busy + blocked** and **idle + monitoring**. In the attention list, prioritize approvals and input requests over ordinary activity.

## Read-only preview

```sh
claude agents --json | kovan observe claude
printf '%s\n' '{"method":"thread/status/changed","params":{"threadId":"example","status":{"type":"active","activeFlags":["waitingOnApproval"]}}}' | kovan observe codex
```

One bounded JSON document on stdin. Claude input is an Agent View array. Codex input is one App Server notification, supplied by a client already receiving events. No program is spawned, no connection opened, no hook installed and no pane modified. The output is a projection of that input in order. Each observation has its own scope. It carries no prompts, task text, directories, user names or provider identifiers. Correlation remains the responsibility of the caller.

This preview maps Claude session kind, live process status, waiting reason and background state independently. Codex supports thread status, turn start/completion, selected item starts and goal updates. Unrecognized values yield `unknown`. The examples do not subscribe to unrelated CLI sessions. No result can authorize dispatch. Do not apply event samples as durable current state.

## Next steps

1. Replay opt-in streams with a key comprising provider, host, session generation, turn, task and attempt. Reject duplicate or late observations. Expire orphaned events.
2. Compare the proposed projection with labelled cases for mixed foreground and background work, permission plus children, silent watches and network loss. Measure false readiness and missed approvals separately.
3. Only then evaluate a Petri net in shadow mode for slot contention, uncertain delivery and the test-plus-review join. It must not infer progress from process activity.

## Primary sources

- [Claude Agent View](https://code.claude.com/docs/en/agent-view#list-sessions-as-json), [hooks](https://code.claude.com/docs/en/hooks), [Monitor](https://code.claude.com/docs/en/tools-reference#monitor-tool), [SDK task events](https://github.com/anthropics/claude-agent-sdk-python/blob/main/src/claude_agent_sdk/types.py).
- [Codex App Server](https://developers.openai.com/codex/app-server/) and [hooks](https://developers.openai.com/codex/hooks/). Check the installed protocol with `codex app-server generate-json-schema --out DIR`. The command is experimental and schemas may change.
