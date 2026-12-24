[KOVAN](../README.md) / [Documentation](../README.md#documentation) · [Türkçe](tr/workflows.md)

# Workflows

Copy-paste recipes for running several agents with KOVAN 0.9: dispatch work, get it acknowledged, wait for a state, hand a task to another pane, review the result and restore after a restart.

KOVAN records and routes **task metadata**. It never types a prompt into an agent, never starts a model and never decides that work is finished. You, or an integration you trust, do those steps.

## Two ways to pass work

| | Handoff | Flow |
| --- | --- | --- |
| Moves | A task title from one pane to another | A task to any enrolled, eligible worker |
| Approval | You accept each handoff | The coordinator places work automatically, the worker acknowledges |
| Progress | None, only the title | seen, accept, started, heartbeat, ask/answer, result, verify |
| Best for | Ad hoc "please check this" between two panes | A queue of similar jobs and an audit trail |
| Commands | `task`, `handoff`, `accept`, `cancel`, `history`, `restore` | `kovan flow PROJECT …` |
| Reference | [CLI](cli.md#handoff-journal) | [Flow](flow.md) |

## Set up once

Start a workspace and open a few agent windows:

```sh
kovan start studio
```

- `kovan start studio`: in a regular terminal; Ctrl-b c for more windows

Run the recipes below from a **second terminal**, so you never type into an agent by mistake. A small shell helper keeps the server and session fixed:

```sh
studio() { kovan -L kovan -t studio "$@"; }
flow()   { kovan -L kovan flow studio "$@"; }
studio list
studio board --print
```

Replace `%1`, `%2`, `%3` in the examples with real IDs from `studio list`. Pane IDs belong to one server and change after a restart, so list again whenever in doubt.

## Dispatch

### Enroll workers

A worker is a named pane with one skill. Enroll each agent pane once:

```sh
flow enroll reader review %2
flow enroll builder build %3
flow status
```

- `flow status`: JSON: workers, eligibility, jobs

A worker receives work only while all of these hold: it is enabled, it has the requested skill, it is not the task's origin, its pane has no task title and no other active Flow task, and its screen shows a recognized **empty Claude or Codex prompt**. A shell, a demo pane, a draft in the composer or copy mode does not qualify. When an [activity feed](cli.md#activity-and-the-read-only-desk) is configured, the feed must also be fresh and report zero background jobs for that window. KOVAN checks the pane again before assignment, acceptance and start.

### Submit a task

```sh
flow submit docs1 author review "Check the install guide"
```

`docs1` is your request ID, `author` is the origin name and `review` the required skill. If no worker qualifies, the task stays **waiting**. Nothing schedules it until you ask:

```sh
flow tick
flow watch author 600
```

- `flow tick`: place waiting work once
- `flow watch author 600`: keep placing and print new alerts for 10 minutes

Re-running the same `submit` with the same ID and arguments is safe and returns the recorded task. The same ID with different content is refused.

## Acknowledge

The worker side records each real event, in order. Use the attempt number from `flow show ID` (it starts at 1).

```sh
flow mail reader
flow seen docs1 reader 1
flow accept docs1 reader 1
flow started docs1 reader 1
flow read docs1 reader 3
```

- `flow mail reader`: unread events for reader
- `flow seen docs1 reader 1`: the offer was read
- `flow accept docs1 reader 1`: takes it; `flow decline docs1 reader 1` does not
- `flow started docs1 reader 1`: work actually began
- `flow read docs1 reader 3`: mark reader's events up to seq 3 as read

Acceptance and start are assertions by the caller. Recording an offer does not start a model. Then give the agent its instructions yourself, in its pane.

## Track and answer

```sh
flow heartbeat docs1 reader 1
flow ask docs1 reader 1 "Which platform?"
flow answer docs1 author 1 "Linux desktop"
flow desk
flow show docs1
```

- `flow heartbeat docs1 reader 1`: at least every 5 minutes while running
- `flow ask docs1 reader 1 "Which platform?"`: worker asks; task waits for input
- `flow answer docs1 author 1 "Linux desktop"`: origin answers; task runs again
- `flow desk`: live read-only view, Tab / Enter / Esc / q
- `flow show docs1`: full thread as JSON

After five minutes without a heartbeat in accepted or running, the next `tick` or `watch` emits one **stalled** event. Nothing is retried automatically.

| Need | Command |
| --- | --- |
| Stop new placements for a worker | `flow pause reader` · later `flow resume reader` |
| Cancel work that has not started | `flow cancel docs1 author 1` |
| Stop running work | Origin: `flow cancel docs1 author 1`, then worker: `flow stopped docs1 reader 1` |
| Mute alerts at night (UTC) | `flow quiet author 22 7` · clear with `flow quiet author 0 0` |
| Jump to a worker's pane | `flow jump reader` |

## Wait for a state

`kovan wait` blocks until a pane reaches one of the requested states, or the deadline passes. It never changes focus.

```sh
studio wait %2 --until blocked,done --timeout-ms 600000 --json
case $? in
  0)   echo "matched: open the pane and look" ;;
  124) echo "timed out: check the pane and the target" ;;
  *)   echo "error: list again before retrying" ;;
esac
```

Valid states are `working`, `blocked`, `idle`, `done`, `down` and `unknown`. The default budget is 30 seconds. An ordinary shell reads `unknown`, so waiting on it for `idle` usually times out. Only ask for `unknown` explicitly, and never treat that match as permission to dispatch. For the whole session at once, read the inbox instead:

```sh
studio inbox
kovan -L kovan inbox --all --json
kovan -L kovan inbox --all --stale
```

- `studio inbox`: blocked, done and pending handoffs
- `kovan -L kovan inbox --all --stale`: only handoffs pending four hours or more

An integration running inside its own pane can make its state explicit. Reports expire after 30 seconds:

```sh
kovan report codex working
kovan report clear
```

- `kovan report codex working`: run inside that pane

## Hand off a task

```sh
studio task %1 "Verify checkout rounding"
studio lane %1 review
studio handoff %1 %2 --note "Compare cart and receipt totals" --stage verify --json
studio inbox
```

- `studio inbox`: shows a PENDING row with the handoff ID

The source keeps its task. The destination is unchanged until you accept. Stages are `discover`, `build` (default), `verify` and `decide`. The source needs a task title and the destination must have none.

Look at what you are about to accept, then accept it. That writes the title on %2:

```sh
studio history ID
studio accept ID
```

Or decline it. No pane changes:

```sh
studio cancel ID
```

Acceptance writes only the title. Select the destination pane and give the agent its instructions yourself.

A request still pending after four hours shows its age and `review overdue` in the inbox (`needs_review` in JSON). List them with `kovan inbox --all --stale`, then accept or cancel each one yourself. KOVAN never closes an old request on its own.

## Review

Look at the change itself:

```sh
kovan review
kovan review --staged
kovan review --prs --repo OWNER/REPO
kovan review --pr 42 --repo OWNER/REPO
kovan review --open
kovan review --pr 42 --comments --wait
```

- `kovan review`: tracked working-tree diff in the review viewer
- `kovan review --staged`: staged changes
- `kovan review --prs --repo OWNER/REPO`: open pull requests through the GitHub CLI
- `kovan review --open`: read the pushed branch, then open a request after a typed yes
- `kovan review --pr 42 --comments --wait`: for the agent: ends when somebody has written

Record the outcome. For Flow, the worker reports and a **third** name verifies:

```sh
flow result docs1 reader 1 ok "Install check passed" "checks/install.log"
flow verify docs1 reviewer 1
```

Use `failed` or `partial` instead of `ok` when that is the truth. The evidence field is a text reference. Flow never opens it or runs it. Neither the worker nor the origin can verify their own task.

For handoffs, move the card when you are satisfied:

```sh
studio lane %2 done
studio task --clear %2
```

- `studio lane %2 done`: moves the card; `studio lane %2 auto` lets KOVAN choose the lane again
- `studio task --clear %2`: free the pane for the next task

Lanes are your planning view. They do not change the agent's state.

## Restore and recover

### After a restart

Handoff history and the Flow ledger live in your user state directory, independent of tmux.

```sh
kovan history
kovan start studio
studio list
studio restore ID %7
```

- `kovan history`: every recorded handoff, even with no server running
- `kovan start studio`: recreate the session
- `studio list`: find an empty pane, say %7
- `studio restore ID %7`: new linked record; copies the saved title only

A restored pane never inherits another agent's conversation. Reopen the project and resume your agent separately.

### Failed or lost work in Flow

| Situation | Do this |
| --- | --- |
| A command's reply was lost | `flow show ID`, then replay the identical command. Conflicting content is refused |
| Declined, cancelled, or verified as failed or partial | `flow retry docs1 author 1 docs1b` creates a linked attempt 2 |
| A worker's pane was replaced | Cancel or resolve its work, then `flow enroll` the new pane |
| An interrupted handoff | Follow [Interrupted handoff](troubleshooting.md#interrupted-handoff) |

## Across machines

- Combine saved inbox snapshots offline: [`kovan fleet`](cli.md#fleet).
- One rail across SSH hosts and proposals between them: [Machine desk](machines.md).
- Drive one Flow coordinator from another desktop: `kovan flow --via machines.toml NAME studio status` ([details](flow.md#one-coordinator-from-another-desktop)).
- Start or resume KOVAN on a remote host: `kovan remote --print build-box studio` shows the SSH command, `kovan remote build-box studio` runs it.

See also: [The desk](desk.md) · [Keyboard reference](keyboard.md) · [Troubleshooting](troubleshooting.md)
