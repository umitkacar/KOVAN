# KOVAN Agent State Engine v2 • observations and transitions

## Decision

Use provider events for observations and task evidence for decisions. A session, a turn, a child task, and an assignment have different lifetimes. The twenty labels below describe several dimensions. The absence of evidence is **UNKNOWN**, never a free slot. Availability, progress and verification are separate decisions.

The labels are names in the JSON. Two of them are other words on the screen: KOVAN shows **STANDBY** (Turkish: BEKLEMEDE) for `idle`. The label `standby`, a duty record, is shown to people as **ON CALL** (NÖBETTE).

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

## Basic engine and replay

The same public build contains the provider adapters, state catalog and bounded
Petri net. No account, licence server or extension is required. The existing
`observe claude` and `observe codex` commands keep their version 1 JSON.

```sh
kovan observe --catalog
printf '%s\n' '[{"pid":12,"kind":"background","status":"busy","state":"blocked"}]' | kovan observe --v2 claude
kovan observe --replay codex <<'JSON'
{
  "attempt": "run-1",
  "snapshot": {"method":"turn/completed","params":{"threadId":"example","turn":{"status":"completed"}}},
  "events": [
    {"attempt":"run-1","seq":1,"event":"queued"},
    {"attempt":"run-1","seq":2,"event":"started"},
    {"attempt":"run-1","seq":3,"event":"delegated"},
    {"attempt":"run-1","seq":4,"event":"child_started"}
  ]
}
JSON
```

The child is still running. The foreground turn is done. The result keeps
`signals.signal=done`, sets `primary=delegated`, and leaves `task.verified=false`.
The primary label is a display choice. Always retain the underlying signals
and task fields. A watch can coexist with an idle process. An approval request
takes priority over a watch. Sending a request alone produces a wait, not
evidence of a running child.

When a verified attempt is replayed alongside a busy provider, the live activity
stays primary (for example, `working`) and `task.verified` stays true. Only an
idle or completed provider observation can display `done` for that attempt.

The catalog has 20 labels. Twelve have a mapping from at least one provider,
four more require replay events (queued, testing, monitoring and delegated).
Standby, scheduled, stalled and offline require external records supplied to
the timeline command. The catalog marks these with
`requires_external_evidence=true`. Support means a parser exists. It does
not imply automatic collection. Unknown, stopped, cancelled, down and
interrupted are preserved outside the catalog. No label authorizes assignment.

## Compare observations over time

`kovan observe --timeline SOURCE` accepts one JSON array on stdin. It reads
1–4096 samples, at most 2 MiB. Each sample contains an integer `at_ms` and
one `row` object, or an explicit null for an absent observation. Use a single
subject per run and strictly increasing nonnegative timestamps. Keep different
hosts, restarts, task attempts and session generations in separate runs.
The CLI rejects mismatched IDs and timestamps. It does not echo IDs, source
text, commands, replies or arbitrary status strings.

```sh
kovan observe --timeline ruflo <<'JSON'
[
  {"at_ms":10,"row":{"agentId":"example","status":"idle"}},
  {"at_ms":35,"row":{"agentId":"example","status":"busy"}},
  {"at_ms":58,"row":{"agentId":"example","status":"busy"}},
  {"at_ms":80,"row":{"agentId":"example","status":"idle"}}
]
JSON
```

This produces three segments. The middle segment has `signal=busy`,
`primary=working`, two samples, `first_ms=35` and `last_ms=58`. These
timestamps bound observations. The actual transition may have occurred
between polls. The result always carries `verification=unverified` and
`dispatch=false`. Use the separate replay command for receipt validation.

| Source | One row and stable key | What the public engine preserves |
|---|---|---|
| `herdr` | Agent row, `pane_id` + `agent_status` | Idle, working, blocked, done and unknown. A negative `interactive_ready` vetoes idle. Even a positive value cannot prove authentication. |
| `orca` | Agent row, `orcaSessionId` + `state` | Working, waiting, blocked, done, interrupted and failed. An empty list becomes a null sample for the tracked subject. |
| `ruflo` | Agent status row, `agentId` + `status` | Busy becomes working. Registration alone gives unknown. A return to idle says nothing about the answer. |
| `ruflo-task` | Task row, `taskId` + `status` | Pending, queued and assigned retain separate signals. Running, completed, failed and cancelled remain distinguishable. |
| `t3` | `threadId` + `status`, or a thread-show object with a nested `thread` | Waiting for a child or a user overrides a running label. A known approval takes priority. An explicit context-size failure carries `cause=context_limit`. |
| `kovan` | One list row, `id` + `state` | Background and waiting refine working when `work_mode` is present. |

Use the product's own export and select the intended row. The timeline reader
does not launch other products, register hooks or modify existing terminals.
The live KOVAN CLI also supports `wait %0 --until background,waiting --json`.
The older `--until working` keeps matching both modes for compatibility.

### Optional evidence on one sample

All time fields use the same millisecond clock as `at_ms`. Each annotation
applies only to its own sample. Source identity, lease authenticity and the
independence of probes are the caller's responsibility.

| Evidence example | Rule |
|---|---|
| `{"kind":"duty","until_ms":5000}` | Idle becomes standby before expiry. |
| `{"kind":"schedule","due_ms":5000}` | Idle becomes scheduled before the due time. |
| `{"kind":"progress","last_ms":30,"deadline_ms":100,"heartbeat_until_ms":200}` | Working becomes stalled only at or after the missed progress deadline, with the last progress before that deadline and a still-valid heartbeat. A wait, approval or unknown observation cannot satisfy this rule. |
| `{"kind":"endpoint","failed_probes":2,"until_ms":5000}` | A missing row can become offline after at least two reported failed probes, before expiry. A single miss stays unknown. |

For example, a monitor with no new output is not sufficient evidence of a
stall. Supply a progress record only if a meaningful progress check is due.

Reference interfaces include [Herdr agent states](https://herdr.dev/tui/docs/concepts/),
[Orca sessions](https://github.com/stablyai/orca/blob/main/docs/site/content/docs/model/agents-sessions.mdx),
[Ruflo agents](https://github.com/ruvnet/ruflo/blob/main/v3/mcp/tools/agent-tools.ts),
[Ruflo tasks](https://github.com/ruvnet/ruflo/blob/main/v3/mcp/tools/task-tools.ts)
and [T3 thread status](https://github.com/pingdotgg/t3code/blob/main/packages/client-runtime/src/state/threadStatus.ts).
These are independent products. Versions and surfaces can differ.

### Replay contract

Use one attempt per input and exactly one snapshot row. Supply an opaque
attempt ID of 1–128 bytes and 1–256 events with the same ID, consecutively
numbered from 1. The caller must correlate the snapshot, work revision, test
run, reviewer, watch lease and child identity before replay. When the revision
changes, use a new attempt or send `changed`. The engine does not authenticate receipts, assess
their age or check reviewer independence. A successful replay validates only
the supplied order. It does not change the live sidebar or authorize dispatch.

| Evidence | Permitted order |
|---|---|
| Assignment | `queued` → `started` |
| Watch | `watch_started` → `watch_stopped` |
| Delegation | `delegated` → `child_started` → `child_finished` |
| Test | `test_started` → `test_passed` or `test_failed` |
| Review | `review_started` → `review_passed` or `review_failed` |
| Join | `verified` after both passes, no outstanding watch or child |
| Another version | `changed` or `moved` at any time after `started` and before the end |

`changed` says that the work itself is another one: a test and a review that run
or have passed no longer count, and both can start again. `moved` says that only
the base is another one, on which the work lands. It takes the test away and
leaves the review. `verified` is refused until the missing checks have passed.

A test or a review may carry `subject`, an opaque word of 1–128 bytes without
control characters, the same at its start and at its end. The late answer to a
check that was overtaken is then accepted and counts for nothing, and the output
has `test_subject` and `review_subject` of the present checks. Without subjects
a late answer cannot be told from the answer to the check that runs now.
With git, use the full commit of the reviewed head for a review. It stays the
same when only the base moves, and every new commit asks for a new review. Use
the tree that will land for a test: `git merge-tree --write-tree BASE HEAD` gives
it before the merge. Do not use `git patch-id --stable`: it ignores indentation,
so two changes with another meaning can share one word. KOVAN runs no git.

Testing and review may overlap. A failed check ends the attempt. Pending
branches in a failed trace describe the last recorded state. Invalid transitions,
unknown events, gaps and cross-attempt steps fail the whole replay. A caller
may consume the versioned JSON in a separate process. Missing extensions
never change the Basic result. No module is loaded dynamically.

## Next steps

1. Replay opt-in streams with a key comprising provider, host, session generation, turn, task and attempt. Reject duplicate or late observations. Expire orphaned events.
2. Compare the proposed projection with labelled cases for mixed foreground and background work, permission plus children, silent watches and network loss. Measure false readiness and missed approvals separately.
3. Only then evaluate a Petri net in shadow mode for slot contention, uncertain delivery and the test-plus-review join. It must not infer progress from process activity.

## Primary sources

- [Claude Agent View](https://code.claude.com/docs/en/agent-view#list-sessions-as-json), [hooks](https://code.claude.com/docs/en/hooks), [Monitor](https://code.claude.com/docs/en/tools-reference#monitor-tool), [SDK task events](https://github.com/anthropics/claude-agent-sdk-python/blob/main/src/claude_agent_sdk/types.py).
- [Codex App Server](https://developers.openai.com/codex/app-server/) and [hooks](https://developers.openai.com/codex/hooks/). Check the installed protocol with `codex app-server generate-json-schema --out DIR`. The command is experimental and schemas may change.
