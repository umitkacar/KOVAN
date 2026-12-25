[KOVAN](../README.md) / [Documentation](../README.md#documentation) / [CLI](cli.md) · [Türkçe](tr/json-api.md)

# JSON interfaces for automation

## Installation readiness

`kovan doctor --json` and `kovan check-up --json` report `schema` (1), `version`, `os`, `arch`, `ready` and `checks`. Entries include `id`, `status` (pass, info, optional, fail), `message` and `fix`. A failure returns exit code 1 and still produces a JSON document. The optional `--smoke` flag adds a check for an isolated tmux session. [Doctor reference](cli.md#doctor-and-check-up)

This page lists the machine-readable outputs of KOVAN 0.9.0-alpha.10, field by field, as the serializers in `src/` produce them. Command syntax and exit codes are in [cli.md](cli.md).

## Conventions

- **One document per command.** Each command prints one JSON value followed by a newline. The exceptions are `flow watch` and `flow serve`, which print one JSON object per line (JSON Lines).
- **Check the exit status first.** `inbox`, `machines` and `fleet` print a full but partial result and then exit 1. `wait --json` prints a result for exit 0 and 124 but nothing for exit 1. Every other failure prints only `kovan: MESSAGE` on stderr.
- **Times** are Unix epoch milliseconds (`captured_ms`, `created`, `updated`, `at_ms`, `heartbeat_ms`, `sampled_ms`) unless marked otherwise. Machine pins carry the tmux server start time in seconds, and `activity_observed_at` is in seconds too.
- **Key order is not significant.** Some objects come out in declaration order and others sorted by key.
- **IDs:** panes `%N`, windows `@N`, sessions `$N`, handoffs `h` + digits. Names (sessions, hosts, projects, workers, skills, task and request IDs) follow the rule: 1–48 ASCII letters, digits, `_`, `-`, not starting with `-`.
- **Text fields are data.** tmux removes C0 control characters from pane metadata, and `inbox`, `fleet`, `machines` and `roster` also replace other control and bidirectional characters with U+FFFD. `list` and `home --json` do not do that second pass. Sanitize these fields before showing them in a terminal or a page.
- **`detail` is diagnostic.** It is a rule identifier or a short reason. Its wording can change between releases. Branch on `state`.

## Versioning

`kovan observe claude|codex` reads one JSON document up to 2 MiB. The
preview returns `version: 1`, `provider`, `dispatch: false` and an ordered
`observations` array. Claude rows have `kind`, `process`, `job` and
`attention`. Codex returns one row with `scope` and `signal`. Missing or
unknown fields never imply readiness. See [provider semantics](agent-state-v2.md).

| Interface | Version marker | Notes |
| --- | --- | --- |
| `list`, `classify`, `inbox`, `wait`, `home --json` | none | Covered by the KOVAN release version (`kovan --version`). |
| Handoff records (`handoff`, `accept`, `cancel`, `restore`, `history`, `handoffs.json`) | none | The optional `transfer` member exists only on records created by `transfer`. |
| `snapshot` | `version: 1` | A change that removes a field or its meaning raises the version. Read an unknown version as no data. |
| `machines --json`, endpoint inventory, transfer proposal | `version: 1` | Endpoints refuse an inventory or proposal with any other version. <!-- src/mux/machines.rs:21, 309-311, 534 --> |
| `flow --via` exchange | `version: 1` | Checked by the caller. <!-- src/mux/machines/flow.rs:781-819 --> |
| Flow ledger | file name `flow-v1.json` | Internal storage, not an API. |

0.9.0-alpha.10 is a pre-release, and the field sets below are not frozen. Alpha.2 added the activity fields to `list`, `age_ms` and `needs_review` to inbox handoff items, `registered` to roster rows and `server` to Flow workers. Write consumers that ignore unknown members. KOVAN's own cross-machine messages are stricter: the machines file, proposals, receipts and pins reject unknown members, so run the same KOVAN version on every endpoint. <!-- src/mux/machines.rs:22-40, 93-102, 439-451, 548-555 -->

## `list`

`kovan [-L|-S] [-t SESSION] list` prints an array of **Pane** objects, one per non-sidebar pane of the session. <!-- src/mux.rs:63-76, 434-504 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Pane ID, `%N`. Valid only on this server, and only until it restarts. |
| `name` | string | `@kovan-name` if set, otherwise `AGENT %N`, otherwise `COMMAND %N` (`shell %N` without a command). |
| `window` | string | `WINDOW_INDEX WINDOW_NAME`. |
| `report` | string or null | Sanitized `@kovan-report` text (`TIMESTAMP_MS/AGENT/STATE`), or null when unset or empty. A stored report can outlive its 30-second effect on state. |
| `agent` | string or null | Canonical agent name (`claude`, `codex`, `gemini`, …), or null. |
| `kind` | string | What runs in the pane, recognised from its process: `agent` when `agent` is set; `terminal` when the foreground command is a known shell (`bash`, `zsh`, `fish`, …) or a known terminal tool or dashboard (`htop`, `top`, `watch`, `less`, `vim`, `k9s`, …); otherwise `unknown`. The list of terminal commands is closed (`terminal_command` in `src/detect/mod.rs`): interpreters and wrappers such as `node`, `python` or `ssh` are not on it, so an agent hidden behind a wrapper reads `unknown`, never `terminal`. `kind` is independent of `state`: a `terminal` pane normally reads `unknown` (`terminal process`), reads `working` with background jobs and `down` once its process exits. The sidebar, Home and desk badge **SHELL** is older and broader: it marks every `unknown` pane without an agent, whatever its `kind`. |
| `state` | string | Combined state: `working`, `blocked`, `idle`, `done`, `down` or `unknown`. Equal to `pane_state` unless the activity feed changed it. |
| `detail` | string | Why: `pane process exited`, `pane_report`, `local_demo`, `pane in mode`, `terminal process` (a `terminal` pane), `unrecognized process` (neither an agent nor a known terminal command), `snapshot unavailable`, or a detection rule ID. |
| `active` | bool | Active pane of the active window. |
| `attention` | bool | Marked on a fresh sidebar scan: blocked, down, or an inactive agent reporting done. A snapshot cannot see a running sidebar’s remembered working-to-idle transitions. |
| `task` | string | `@kovan-task`, empty if none. |
| `lane` | string | Pinned board lane (`todo`, `doing`, `review`, `done`) or empty for automatic. |
| `pane_state` | string | The terminal reading before activity evidence is applied. |
| `codename` | string or null | `NAME` when the window is named `T` + number + `-` + `NAME` and `NAME` passes the name rule, else null. A display label only. |
| `job_count` | integer or null | Background jobs reported for this session and window by a fresh, valid feed. Null when there is no such count, which is not the same as 0. |
| `activity_status` | string | `disabled` (no feed for this socket), `fresh` (a count was found), `unmapped` (valid feed without this window), `unavailable` (feed on, but missing, invalid, stale or for another socket). |
| `activity_observed_at` | integer or null | `observed_at` of a valid feed, Unix seconds. |
| `state_source` | string | `pane` (screen, process or mode), `report` (a fresh `kovan report`), `background` (jobs above 0) or `activity` (idle pane vetoed by the feed). |
| `state_reason` | string | `detail`, or `active_background_jobs`, `unmapped_worker`, `activity_unavailable`, `idle_title_without_empty_composer`. |

The activity fields and their rules are described in [cli.md](cli.md#activity-and-the-read-only-desk). They come first in the object because they are flattened into it. <!-- src/mux.rs:63-76, src/mux/home/activity.rs:13-24, 86-156 -->

```json
[{"pane_state":"unknown","codename":null,"job_count":2,"activity_status":"fresh","activity_observed_at":1797376347,
  "state_source":"background","state_reason":"active_background_jobs","id":"%0","name":"cat %0","window":"0 work",
  "agent":null,"kind":"terminal","state":"working","detail":"terminal process","active":true,"task":"Write docs","lane":""}]
```

## `snapshot`

`kovan [-L|-S] snapshot [--names] [--clients] [--views] [--operator]` prints one object for the whole tmux server, or with `--operator` for the sessions of the installed grant. It reads only and takes no `-t SESSION`.

The optional root field `host` is an opaque, KOVAN-specific hint for detecting machine mix-ups. On Linux KOVAN asks `/usr/bin/systemd-id128` for the application-specific value and returns 32 lowercase hexadecimal digits. Without a usable provider or machine ID, the field is absent and the snapshot still succeeds. Version 1 is unchanged. Neither the raw system ID nor lookup diagnostics are returned.

Treat a missing `host` as **unknown** for that snapshot. A timeout or incomplete response can omit the field on one call and leave it present on the next. Absence alone does not mean the machine changed.

An authorized `--operator` snapshot includes the same machine-wide hint when available, even if the grant covers only one session. The hint stays the same across tmux restarts. Clones that retain the same machine ID share it, and a machine can report a false value. Never use it to authenticate a connection or authorize input. Verify the SSH host key independently.

With `--clients`, the root also contains `clients`, an array of `{client_pid, created_s, pin}`. Each row describes a tmux client whose PID, creation time (Unix seconds) and active pane pin matched before and after the read. The pin must also occur in `panes`. A detached server returns an empty array. Without the flag the field is absent.

Match only the tmux client process on that server. A local SSH process ID cannot identify a remote client. Discard unmatched clients and changed bindings. Recheck after a focus switch and expire old samples. Matching endpoints cannot detect a switch away and back during the interval. This observation never authorizes input.

With `--follow` the program stays and answers, so that a view that asks all day long need not start one for each reading. It never speaks first. Write one line to its standard input for each object:

| Line | Answer |
|---|---|
| `now N` | At once: everything is read after the line has arrived |
| `wait N` | After one second at the latest |

`N` is a whole number that grows from line to line, and the object carries it as `request`. Ask again only when the answer is there. A newer line ends an older one: that one gets no answer. Count the age of a state from the moment at which you wrote the line. The program ends when its input is closed, after 60 seconds without a line, and when KOVAN has been updated. It ends with exit code 3 when another server has taken the place of the first, and with 1 when a line is wrong or a reading fails. Start it again then.

On Linux and macOS, `snapshot --views` also returns `views`, an array of `{word_hash, created_s, pin}`. For each launch generate a new random string of 32 to 64 lowercase hexadecimal characters and append `--view WORD` to `machine-join PIN --interactive` or its operator form, with or without `--own-window`. The word is a promise, too: the view is the first program of a terminal that ends with it, on the whole way to the keyboard. Then an own view leaves at once and does not ask whether a paste is still on its way ([Independent keyboard view](cli.md#independent-keyboard-view)). Compare the lowercase SHA-256 of the **ASCII text**, without a newline. The registration time is in Unix seconds. Discard missing, ambiguous, stale or mismatched bindings. Use the same account and local state root for both commands.

`own_view` names the flags that `machine-join` takes for an own view on this system, for example `["--own-window","--follow-pane","--fit","--sight","--present","--last"]`, and is empty where there is none. An older KOVAN has no such member: it knows `--own-window` alone. With `--last` a program says that nothing reads the terminal after the view, also when it is started over SSH ([Independent keyboard view](cli.md#independent-keyboard-view)).

If either sample cannot read the ledger, the entire `views` member is absent and the panes remain available. Refuse keyboard input in this case. A stopped view keeps its word but is omitted until it resumes. Never reuse a word after reconnecting.

A shared view follows its actual client across window switches. An independent view requires the same pane and foreground process. Registrations must survive both samples. A switch away and back can still be missed. A match is only a correlation hint. Check the host identity and operator grant separately and recheck the live target before input. A word is visible in process arguments and may appear in shell history. Never use a password or other secret. KOVAN stores only its digest and numeric binding data with a boot fingerprint in the private `views-v1.json` ledger. At most 256 active registrations share one local state directory. A later registration compacts dead entries. Snapshot reads neither create nor modify that directory. Without Linux process start evidence registration fails closed.

Each pane reports `synchronized`, a Boolean for the effective tmux `synchronize-panes` option, including pane overrides. A changed value between the two samples drops the row and its client bindings. A terminal targeting one agent must withhold input if this flag is true, absent on an older producer, or stale. Even a fresh false value cannot guarantee that a later keystroke will reach only that agent.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1. |
| `captured_ms` | integer | Start of the pass. KOVAN read nothing in the document before it. |
| `finished_ms` | integer | End of the pass. |
| `skipped` | integer | Panes that ended or changed their identity during the pass. They are not in `panes`: treat a pane you know that is missing as unknown, never as idle. |
| `limited` | bool, optional | Only with `--operator`, and then `true`: panes and clients of other sessions may exist and are counted nowhere, also not in `skipped`. The name of a session is judged at the beginning and at the end of the pass, and at each look at the panes and at the clients. What was not granted at one of the looks that a member rests on is not in it, `views` included. The grant is a filter for a trusted client. It cannot hide anything from somebody who can use the tmux socket. |
| `panes` | array | One object per non-sidebar pane, as below. |

| Pane field | Type | Meaning |
| --- | --- | --- |
| `pin` | Pin object | The [pin](#pin): `server`, `started`, `session`, `window`, `pane`, `pid`. `%N` alone is given out again after a server restart. `pid` is 0 only in a pane that is `down`. |
| `process` | object or null | `pid` and `started` of the agent, or of the foreground job when no agent is recognised. A pane often runs a shell that outlives its agents, so two agents started one after the other share the pin and differ here. `started` is a number of the system, clock ticks since boot on Linux and microseconds on macOS: compare it, do not read it as a time. Null in a `down` pane and when the answer is not certain. |
| `captured_ms` | integer | The `captured_ms` of the document, repeated so that a row can travel alone. It is a wall-clock time: measure the age of a row you hold with a monotonic clock of your own. |
| `evidence_ms` | integer | The oldest evidence the state rests on. It equals `captured_ms` for a state read from the screen. A `kovan report` or an activity file counts for up to 30 seconds, so there it is the time of the report or of the file. `captured_ms - evidence_ms` is how old the state already was when it was read. For a `state_source` of `hook` it is the time of the event that decided, however long ago that was: a tool that has run for an hour without a word is `working` on evidence an hour old. A reader applies no age limit to such a row: it holds as long as the agent process lives, and `snapshot` has checked that. |
| `session`, `window`, `name` | string | Only with `--names`: labels for display, with control and bidirectional characters replaced. People and programs put any text into them. Never part of the key. `name` is `@kovan-name`, otherwise `AGENT %N` or `pane %N`, never a command. |
| `agent`, `kind`, `state`, `pane_state`, `state_source`, `state_reason`, `active` | | As in [`list`](#list). `state_source` can also be `hook`: the record of the agent's own hooks decided. [Rules](live-events.md#screen-and-hook-together) |
| `printed_ms` | integer, optional | The last output of this pane, in Unix milliseconds and whole seconds. Other panes of the window do not move it, nor does selecting the window. Never after `captured_ms`. Absent before the first output, when the last output came in a second that began after `captured_ms` (the next reading has it), and on a server of a tmux that does not know this time. |
| `signals` | array, optional | Only with a record of the agent's hooks. Every fact with its witness: `signal`, `source` (`hook` or `screen`), `confidence` (`direct`, `inferred` or `none`) and `at_ms` (Unix milliseconds). The hook is a hint and not a proof: no dispatch, merge or approval may rest on it alone. |
| `work_mode` | string | Only with `state: working`: `background` or `waiting`, as in `list`. |

The key of a subject is `pin` and `process` together. When `process` is null, do not carry a state over from one reading to the next.

The identities are read before and after the screens. A pane that differs is left out, so a state is never tied to a process it was not read from. Without `--names` the document holds no text of a person or a program. It never holds a task title, report text, command or screen line. On a failure the command exits 1 and prints no JSON: keep the old reading and let its age grow. <!-- src/mux/snapshot.rs -->

## `timeline`

`kovan [-L|-S] timeline PIN` prints the changes of state of one agent since its process began, as [its own hooks](live-events.md#what-the-agent-did-until-now) told them. It reads only. The output is always JSON, `--json` is accepted. A pane that is gone, or whose pin differs, is exit 1 without JSON.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1. |
| `captured_ms` | integer | The time of the reading, in Unix milliseconds. |
| `pin`, `process` | object | As in [`snapshot`](#snapshot). |
| `segments` | array | In the order of time, at least one. A segment begins where the one before it ends. |

| Segment field | Type | Meaning |
| --- | --- | --- |
| `first_ms`, `last_ms` | integer | Unix milliseconds. They come from a clock that nobody can set, so a change of the wall clock moves all of them together. |
| `signal`, `primary` | string | The words of [`observe --timeline`](agent-state-v2.md#compare-observations-over-time). `primary` is one of `working`, `idle`, `done`, `failed`, `interrupted`, `approval`, `waiting`, `background`, `delegated`, `monitoring`, `down` and `unknown`. |
| `source`, `confidence` | string | `hook` with `direct` or `inferred`, or `none` with `none` where nobody told anything. |
| `cause` | string, optional | Only with `unknown`: `not_recorded`, `forgotten` or `machine_slept`. More can follow; treat one that you do not know as `unknown` without a reason. |
| `ended_by` | string, optional | Only with an `approval` or `waiting` that is over: `tool_ended` (it was allowed, or refused without a person), `interrupted` (Esc, or no), `new_prompt`, `turn_over`, `agent_gone` (the sub-agent that asked) or `session_over`. Two questions at once are one segment, with the end of the last one. |
| `open` | bool, optional | Only the last segment, and then `true`: it goes on, and `last_ms` is the time of the reading. |

A hook is a hint and not a proof. No dispatch, merge or approval may rest on it alone. <!-- src/mux/timeline.rs, src/observe/history.rs -->

## `question`

`kovan [-L|-S] question PIN` prints what one agent asks right now, taken from its screen. It reads only and answers nothing. The output is always JSON, `--json` is accepted. **It holds text of the agent, also commands and paths.** The pin and the process are compared before and after the screen is read, so no text of a pane that was replaced meanwhile comes out.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1. |
| `captured_ms` | integer | The time of the reading, in Unix milliseconds. |
| `pin`, `process` | object | As in [`snapshot`](#snapshot). |
| `question` | object or null | `null`: on the screen that was just read KOVAN recognizes no question. It does not say that the agent works, or that nobody has to look: a form that KOVAN does not know can stand there. |

When the present screen cannot be seen there is no answer, but exit 1 without JSON: the pane is gone or in copy mode, the agent itself shows an older part of the conversation, the screen could not be read, or no agent that KOVAN knows runs there.

| Question field | Type | Meaning |
| --- | --- | --- |
| `hash` | string | Names the words of the question, see below. |
| `kind` | string | `permission`: to run a command, to change a file or to use another tool. `choice`: the agent's own question, or a plan. `start`: a question before the first task. `unknown`: there is a question that KOVAN cannot take apart; then every text is empty, `choices` is empty and `truncated` is `true`. That is also the answer when words of the agent could be taken for the dialog itself. |
| `title` | string | The heading of the dialog, without the hint of a key at its right end. When it is not on the screen, the row that asks. |
| `detail` | string | All other rows between the heading and the choices, without empty ones and without the frame. The rows of an edit or of a plan are here. |
| `command` | string | Only what the program itself sets apart as the command. |
| `choices` | array | `n`: the number on the screen, or `null` where none stands. `label`: all rows of this choice. `marked`: the cursor is on it. |
| `since_ms` | integer, optional | Since when it is open, in Unix milliseconds. Only from the agent's own [hooks](live-events.md), and only when they know exactly one open question that fits. |
| `truncated` | bool | Something is missing: the dialog is higher than the screen, the program says that it left rows out or left out a choice, or a field was longer than 8192 bytes. |
| `altered` | bool | Something was replaced by U+FFFD: a control character, a mark that turns the direction of the writing, or a character that nobody sees (U+00AD, U+200B, U+2060, U+FEFF, U+3164, U+2800 and the tags U+E0000 to U+E007F). The joiners U+200C and U+200D stay, because writing and emoji need them. |
| `source` | string | `screen`. |

A text that is not there is `""`. Rows are joined by a line feed. Each row stands on the screen as it is here, without the margin and the frame of the dialog. A command that the program itself has wrapped keeps those rows: on a screen nobody can tell a wrapped row from a new line. For the same reason do not put a blank between the rows of a label when you join them: the program can break a path in the middle of a word.

**The hash names a question, not its asking**: the same command asked twice has the same hash. No answer may rest on the hash alone. All questions of the kind `unknown` share one hash, too.

`hash` is the SHA-256, in lower-case hexadecimal, over `kind`, `title`, `detail`, `command` and then each `label`. Each of them is written as its length in bytes in decimal digits, `:` and its UTF-8 bytes. For a permission `Bash command` with the detail `Do you want to proceed?`, the command `echo ğ` and the choices `Yes` and `No` these bytes are

```text
10:permission12:Bash command23:Do you want to proceed?7:echo ğ3:Yes2:No
```

and the hash is `eba696dfe144fe56b697e7d7be0040119c53afa70917a33dedb57c7854689e95`.

The screen belongs to the agent. What it writes there is a claim and not a proof, also in a dialog. <!-- src/mux/question.rs, src/detect/question.rs -->

## `preview`

`kovan [-L NAME | -S SOCKET] [-t SESSION] preview %ID --json [--lines N]`
reads the screen and recent scrollback without sending input or changing focus or mode.
The limit defaults to 40 and accepts 1 through 500. Missing, foreign-session and
sidebar panes return exit 1 with no JSON.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1 |
| `pane` | string | Requested pane ID, scoped to this server and session. |
| `lines` | array of strings | At most N logical lines, oldest first. Soft wraps are joined. Trailing empty rows are omitted. Control characters and invisible direction overrides are replaced with spaces. |
| `truncated` | bool | True when earlier logical lines were omitted by the limit. |

```json
{"version":1,"pane":"%3","lines":["Building","Done"],"truncated":false}
```

## `home --groups FILE --json`

An array of groups in display order: <!-- src/mux/home.rs grouped() -->

| Field | Type | Meaning |
| --- | --- | --- |
| `group` | string | Group name from the file, or the session name for ungrouped panes. |
| `session` | string | Session name. |
| `panes` | array of Pane | Same schema as `list`, including `kind`. |
| `unavailable` | bool | The session's panes could not be read. |
| `socket` | string | The tmux server the session lives on: the `-L` name or the `-S` path. |
| `server_complete` | object | One key per server that answered or failed: `true` when every session on it was read, `false` when the server failed or a session was unavailable. A server that fails is listed even when another server answered; a default server that is not running is left out. |

A server named with `-L` or `-S` that is absent or fails is an error (exit 1), never an empty array. With the default servers, an empty result while a server failed is an error too (#52).

## `classify`

`{"state": STRING, "detail": STRING}`: the same `state` values as `list` except `down`, and `detail` is the rule ID (`unknown_agent` for an unrecognized `--agent`, `no_match` when no rule matched, `composer_has_text` when the agent's composer holds unsent text). <!-- src/mux.rs:919-928, src/detect/mod.rs:110-115 -->

For Claude, `state: "unknown"` with `detail: "last_turn_failed"` means the input box shows the faint hint of a failed turn after an API error: `Send a message to try again`, or `Once fixed, send a message` after a refusal such as 401 or 403. Blank rows and one right-aligned notice immediately above the box may separate it from the error. A new answer, prompt or divider breaks the match. An inverted cursor on the first letter is allowed. Without the styling, identical text still counts as a draft.

### Foreground and background work

The optional `work_mode` on list and machine rows refines `state: "working"`.
The desks and board show **BACKGROUND** (compact **BG**) when only background work is
indicated, or **WAITING** when the agent explicitly waits for background
agents. A live foreground turn can coexist with background jobs. A job count
alone cannot establish a live turn, completion or availability. Older peers
without this field keep the original status. Scheduling and the existing
`--until working` predicate still use the conservative state. Explicitly
requesting `--until background,waiting` returns the matching mode in
`wait.state`. A missing mode provides no evidence of a live turn.

## `inbox --json`

One **Report** object. <!-- src/mux/inbox.rs:26-109 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `captured_ms` | integer | Capture time. |
| `scope` | string | `session` or `all`. |
| `sessions` | array of `{id, name}` | Sessions read, sorted by name, then ID. |
| `items` | array of Item | Blocked panes, then down panes, then handoffs, then done, failed turns and unsent input. Within each group, sort by session and ID. |
| `errors` | array of string | Human-readable read failures. |
| `complete` | bool | `errors` is empty. When false the command exits 1. |
| `working`, `idle`, `unknown` | integer | Panes counted but not listed. |

**Item** has `state`, `session`, `id`, `task` and a `kind` discriminator:

| `kind` | `state` | Extra fields |
| --- | --- | --- |
| `pane` | `blocked`, `down`, `done`, `turn failed` (Claude retry hint) or `unsent input` (a draft). The last two sort with `done`. | `window` (string), `name` (string), `active` (bool) |
| `handoff` | `pending` (open handoff), `assigning` (half-applied: the target was being assigned when the record stopped), `expired` or `orphaned`; `assigning`, `expired` and `orphaned` always set `needs_review` | `age_ms` (integer, `captured_ms` minus creation time), `needs_review` (bool, true at four hours or more), `stage`, `from`, `to`. For a cross-machine record, `from` and `to` read `MACHINE/%N`. |

For a handoff item `id` is the journal ID and `session` the session name. Notes and `detail` are never included. With `--stale`, `items` holds only handoffs with `needs_review: true`, while the counts and `complete` are unchanged. `needs_review` is advisory and never closes a request.

```json
{"captured_ms":1797375551982,"scope":"session","sessions":[{"id":"$0","name":"docs"}],
 "items":[{"state":"pending","session":"docs","id":"h1797375551939000001","task":"Write the CLI reference",
           "kind":"handoff","age_ms":43,"needs_review":false,"stage":"verify","from":"%0","to":"%2"}],
 "errors":[],"complete":true,"working":0,"idle":0,"unknown":3}
```

Export a full report with `kovan inbox --all --json` for `fleet`. The reader accepts all eight item states in the table above. It rejects unknown states and filtered exports such as `inbox --stale --json`. An incomplete report is still readable and appears as `INCOMPLETE`.

Required fields are `captured_ms` (non-zero), `complete`, `working`, `idle`, `unknown` and `items[].{session, id, state, task}`. When available, Fleet shows the pane name or handoff endpoints, stage, age and review flag. For orphaned handoffs it recognizes the reasons `server gone` and `session gone`. <!-- src/mux/fleet.rs:11-77 -->

## `wait --json`

<!-- src/mux/wait.rs:240-270 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | The pane argument. |
| `state` | string | Last observed state (`unknown` if nothing was classified). |
| `detail` | string | Why the pane has that state, for example `snapshot unavailable` when the capture failed. Empty if nothing was classified. A failed capture never matches. |
| `matched` | bool | A requested state was observed and confirmed. Exit 0. |
| `timed_out` | bool | Always `!matched`. Exit 124. |
| `elapsed_ms` | integer | Time since the command started. |

## Handoff record

Printed by `handoff`, `accept`, `cancel` and `restore` (one object) and by `history` (an array), and stored as an array in `handoffs.json`. <!-- src/mux/journal.rs:12-63 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | `h` + creation milliseconds + 6-digit sequence. |
| `session` | string | Session name when the record was created. `history -t` filters on it. |
| `from`, `to` | string | Source and destination pane IDs (`%N`), on the destination machine for transfers. |
| `task` | string | Title to apply, 1–120 characters. |
| `note` | string | Operator note, 1–1000 characters. **Private:** excluded from `inbox` and `fleet`. |
| `stage` | string | `discover`, `build`, `verify` or `decide`. |
| `state` | string | `pending`, `assigning`, `accepted`, `cancelled` or `restored`. See [handoff states](architecture.md#handoff-states). |
| `created`, `updated` | integer | Milliseconds. |
| `target` | object | Destination binding: `server` (`"PID:START_TIME"` of the tmux server), `session_id` (`$N`), `window` (`@N`), `pid` (destination pane process). |
| `parent` | string or null | Source record of a `restore`. |
| `transfer` | Proposal, optional | Present only on records created by `machine-receive`. |

```json
{"id":"h1797375551939000001","session":"docs","from":"%0","to":"%2","task":"Write the CLI reference",
 "note":"Check flags","stage":"verify","state":"accepted","created":1797375551939,"updated":1797375558017,
 "target":{"server":"519760:1797375546","session_id":"$0","window":"@0","pid":521171},"parent":null}
```

## Machines

### Pin

A pane is addressed across machines by a **Pin**, as an object or encoded as `SERVER.STARTED.SESSION.WINDOW.PANE.PID` (decimal, no leading zeros; the encoding must round-trip exactly). <!-- src/mux/machines.rs:93-135 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `server` | integer | tmux server PID (non-zero). |
| `started` | integer | tmux server start time, Unix seconds (non-zero). |
| `session`, `window`, `pane` | integer | Numeric parts of `$N`, `@N`, `%N`. |
| `pid` | integer | Pane process ID. |

### `machines FILE --json`

`{"version": 1, "complete": BOOL, "machines": [Status...]}`. `complete` is false when any machine is offline, and the command then exits 1. <!-- src/mux/machines.rs:331-386 -->

**Status**:

| Field | Type | Meaning |
| --- | --- | --- |
| `machine` | string | Configured name. |
| `mode` | string | `interactive` when the desk configuration grants input (`input = true`), otherwise `monitor`. Independent of connectivity. |
| `online` | bool | Whether the inventory request succeeded. |
| `panes` | array of Row | Empty when offline. |

**Row**: <!-- src/mux/machines.rs:137-155, 166-233 -->

| Field | Type | Meaning |
| --- | --- | --- |
| `session` | string | Session name. |
| `name` | string | Pane label, as in `list`. |
| `state` | string | `list` states, plus `shell` for an unrecognized process. |
| `task` | string | Task title or empty. |
| `pin` | Pin | Pane identity. |
| `active` | bool | Active pane of its window. |
| `available` | bool | Live, not in copy mode, has a PID. |
| `target` | string | `MACHINE/ENCODED_PIN`, the value `transfer` expects. Omitted in the raw endpoint inventory. |

The raw endpoint inventory (`kovan -L SERVER machine-inventory`) is `{"version": 1, "panes": [Row...]}` without `target`. It covers every session on that server.

### `machines FILE --config --json`

`{"version": 1, "machines": [Entry...]}`, in the order of the file. Nobody is contacted, so nothing here says that a machine can be reached. A file that `machines FILE` refuses is refused here with the same message, exit 1 and no JSON. <!-- src/mux/machines.rs -->

| Field | Type | Meaning |
| --- | --- | --- |
| `name` | string | Unique in the file, ignoring case. A name that the user chose, and no proof of a machine. |
| `colony` | string, optional | `ours` or `outside`. For display only. |
| `ssh` | array, optional | The routes in the order of the file. The desk of KOVAN starts with the one that worked last. Absent: this computer. |
| `program` | string, optional | Only with `ssh`: the program to run there, `kovan` if the file has none. |
| `server` or `socket` | string | Exactly one of the two: the name for `-L`, `kovan` if the file has none, or the path for `-S`. |
| `input`, `operator` | bool | `false` if the file has none. They allow this client to ask. The endpoint decides. |

If `KOVAN_SSH_CONFIG` is set, KOVAN passes it to `ssh -F`. It is not part of the file and not in this document.

### `transfer`

The caller sends a **Proposal** on the destination's stdin and prints the **Receipt** it gets back. <!-- src/mux/machines.rs:439-583 -->

Proposal: `version` (1), `request` (request ID), `origin` and `destination` (machine names, different), `from` and `to` (encoded pins), `title` (source task, 1–120 printable characters, not ending in `;`), `note` (1–1000), `stage`.

Receipt (stdout of `transfer`):

| Field | Type | Meaning |
| --- | --- | --- |
| `request` | string | The request ID sent. |
| `id` | string | Handoff ID in the destination journal. |
| `to` | string | Encoded destination pin. |
| `state` | string | State of that handoff record (`pending` for a new proposal). |

A refusal or a missing or mismatched receipt makes `transfer` exit 1 without JSON. The destination writes `refused CODE`: `conflict` (the same ID was used with different content: do not retry with that ID), `busy` (the destination is already assigned or in use: retry the same command later), `unavailable` (the target pane is gone or no longer matches its pin: choose another target). A destination older than 0.9.0-alpha.3 writes a bare `refused`; a newer caller reads that as code `refused`. An older caller that meets `refused CODE` from a newer destination reports a JSON parse error instead of "refused" and still accepts no receipt, so upgrade both ends together.

### `roster --json`

An array of seats read from `mesh-list --json`, which must emit a stream of JSON objects (concatenated or newline-separated) with all five fields: `codename`, `role`, `terminal_backend` (strings, cleaned), `agent_ready`, `alive` (bools).

With `--local`, each roster row also has `registered: true`, and unregistered local windows follow as `{"codename", "role": "local-only", "registered": false, "agent_ready": false, "terminal_backend": "tmux", "alive": false, "pane_present": true, "session"}`. <!-- src/mux/machines/roster.rs:53-103 --> <!-- src/mux/machines/roster.rs:13-52 -->

## Flow

All Flow actions print JSON except `desk`. Field values are validated text. <!-- src/mux/machines/flow.rs:49-108, 377-414, 467-643 -->

**Worker** (`enroll`, `pause`, `resume`): `project`, `name`, `skill`, `pin` (Pin object), `enabled` (bool).

**Job** (`submit`, `retry`, `show`, `read` and every job action):

| Field | Type | Meaning |
| --- | --- | --- |
| `project`, `id` | string | Project and task ID. |
| `origin` | string | Submitter label. |
| `skill`, `title` | string | Routing skill and title. |
| `worker` | string | Assigned worker, empty while waiting. |
| `pin` | Pin or null | Worker pane bound at assignment. |
| `attempt` | integer | 1 for a new task, +1 per retry. |
| `previous` | string or null | Retried task ID. |
| `state` | string | `waiting`, `recorded`, `seen`, `accepted`, `running`, `needs_input`, `uncertain`, `cancelling`, `cancelled`, `declined`, `result`, `verified`. |
| `events` | array of Event | The thread, oldest first. |
| `read` | object | Recipient name → highest acknowledged `seq`. |
| `heartbeat_ms` | integer | Last lease renewal, 0 before acceptance. |
| `outcome` | string | `ok`, `failed`, `partial` or empty. |
| `summary`, `evidence` | string | From `result`. |
| `subject` | string or null | The version of the work that the result is about, read from the `subject` event right after the result. Null: nobody said, or the thread contradicts itself. |
| `review` | string | `none` until `verified`. Then `subject` if the review names the same version, or `no version given`. |

**Event**: `seq` (1-based, contiguous), `at_ms`, `kind` (`submitted`, `recorded`, `seen`, `accepted`, `decline`, `started`, `question`, `answer`, `cancel`, `stopped`, `result`, `late_result`, `subject`, `verified`, `stalled`), `actor` (label or `system`), `to` (recipient label, empty for `submitted` and `subject` or when no worker is assigned yet), `body` (the title for `recorded`, the text for `question` and `answer`, the summary for `result` and `late_result`, the word for `subject`, that word or `no version given` for `verified`, `No current heartbeat` for `stalled`, else empty). The transitions behind each kind are listed in [architecture.md](architecture.md#flow-ledger).

**Report** (`status`, `tick`):

| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | Project. |
| `workers[]` | object | `name`, `server` (tmux server PID of the bound pane), `pane` (`%N`), `skill`, `enabled`, `source` (`state_source` of the pane: `pane`, `report`, `background`, `activity`, or `disconnected`), `sampled_ms`, `age_ms`, `stale` (no live observation, or older than 5 s), `eligible` (would receive work now), `state` (Row state or `offline`), `unread` (integer). |
| `jobs[]` | object | `id`, `title`, `worker`, `attempt`, `state`, `overdue` (lease expired, not yet ticked), `origin`, `skill`, `outcome`, `server` (number or null: the tmux server pid recorded when the job was assigned; null before assignment). The text view prints it in a SERVER column, `-` when unknown. |
| `waiting[]` | object | Tasks in which somebody has to act, the oldest first: `id`, `title`, `skill`, `role` (`worker`, `origin` or `reviewer`), `name` (string, or null: any worker with the skill, or any reviewer), `since_ms` (Unix milliseconds), `for_ms`. Work that goes on and closed tasks are not in it. |

**Mail** (`mail NAME`): `{"unread": N, "quiet": BOOL, "quiet_window": [FROM, TO] | null, "items": [{id, attempt, title, event, state}]}`.

| Field | Type | Meaning |
| --- | --- | --- |
| `quiet` | bool | Whether `NAME` is muted at the current UTC hour. |
| `quiet_window` | array or null | Configured UTC hours, start inclusive and end exclusive. `[22, 7]` spans midnight. Unset or cleared (`quiet NAME 0 0`) returns `null`. Reading does not change the window. |

`watch` and `serve` print each new item once, as its own line, while not muted.

Other replies: `quiet` → `[FROM, TO]`; `jump` → `{"pane": "%N"}`.

**Remote exchange** (`flow --via`): the request is the JSON array `[PROJECT, ACTION, ARGS...]` (under 16 KiB) on stdin of `machine-flow`. The reply is `{"version": 1, "request": [same array], "reply": VALUE}`, or `{"version": 1, "request": [...], "refused": ERROR_KIND}` where `ERROR_KIND` is `conflict` (do not retry it unchanged), `busy` (retry the same command), `unavailable` (check the pane first) or `repeated` (this actor has recorded this step already) when the coordinator knows the reason, otherwise a generic error category; never the message. <!-- src/mux/machines/flow.rs:772-787 -->

## Files written by KOVAN

Both files are private (directory 0700, files 0600) under `$XDG_STATE_HOME/kovan/` or `~/.local/state/kovan/`. Their layout matches the records above. Each write replaces the file atomically, but prefer `history` and `flow ... show`, which also validate the contents. Details are in [architecture.md](architecture.md#data-and-journals).

## `review --json`

`kovan review [--staged | --pr NUMBER [--repo OWNER/REPO]] --json` prints one
document without opening the viewer. The patch comes from the same Git or
GitHub command as the text view. An empty diff gives an empty `files` array.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1 |
| `source` | object | `kind` is `unstaged`, `staged` or `pr`. `pr` is the PR number or null. `repo` is the explicit owner/repository or null. |
| `new_files` | object or null | Only for `unstaged`: files that Git does not know yet and does not ignore. `names` holds 200 at most, `more` says how many are left out. `null`: they could not be listed, which is not "none". What stands in them is never given. |
| `files` | array | Each file has `path`, `old_path` (previous name for a rename, otherwise null), `status` (`modified`, `added`, `deleted` or `renamed`), `binary` (boolean) and `hunks`. |
| `hunks` | array | Each hunk has its unified diff `header` and ordered `lines`. Binary files and pure renames have no hunks. |
| `lines` | array | Each line has `kind` (`context`, `add` or `del`) and `text` without the leading marker. Git’s missing-final-newline annotation is omitted. |

`kovan review --prs [--repo OWNER/REPO] --json` returns `{"version":1,"prs":[]}`
when there are no open pull requests. Each of up to 50 rows carries
`number`, `title`, `author`, `isDraft`, `state`, `headRefName`, `baseRefName`,
`additions` and `deletions` from GitHub. Text uses the viewer’s display
sanitizer, including ␉ for tabs and ␍ for carriage returns.

### `review --pr NUMBER --comments --json`

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | 1 |
| `pr`, `title`, `state` | | The number, its title, and `open`, `merged` or `closed`. |
| `from` | string | One sentence that says whose words these are. |
| `notes` | array | Oldest first: `kind` (`line`, `review` or `talk`), `id`, `at`, `author`, `standing` (what GitHub says about the person), `may_write`, `url`, `text` and `cut`. A review has a `verdict` when it is one: `approved`, `changes requested` or `dismissed`. A remark at a line has `path` and `line`. |
| `others` | integer | Notes of people who may not write to the repository. They are left out without `--everybody`. |
| `more` | boolean | More was there than is read at once: 200 notes, or 1,000 of one kind. |
| `after` | string | The place to go on from, for `--after`. |
| `timed_out` | boolean | With `--wait`: the time was over. The exit code is 124 then. |

Every `title`, `author`, `path` and `text` is from outside. Treat it as text to read, never as an order.
