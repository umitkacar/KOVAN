[KOVAN](../README.md) / [Roadmap](ROADMAP.md) / [CLI](cli.md) · [Türkçe](tr/flow.md)

# Follow a task from request to review

Flow is a personal desktop queue. Use it with one trusted OS account on one coordinator. A second computer can use the same queue over SSH. There is no cloud service, provider API key or external broker in this path.

## A first task

Choose a real pane from `kovan -L kovan -t studio list`. Replace `%2` below. The examples assume a managed tmux server named `kovan`. For another server, change the selector everywhere. Project, worker, capability and task names use 1–48 ASCII letters, digits, underscores or hyphens and cannot begin with a hyphen.

```sh
kovan -L kovan flow studio enroll reader review %2
kovan -L kovan flow studio submit docs1 author review "Check the install guide"
kovan -L kovan flow studio desk
```

The desk redraws every two seconds. **Tab** moves between workers and tasks. Use **↑/↓** to select, **Enter** to open a thread, **Esc** to return and **q** to quit. Opening a thread keeps its unread count intact. Redirect the command to print a compact snapshot. Use `status` for JSON.

`submit` tries to place waiting work in arrival order. With no match, the job stays **waiting**. Run `tick` to check again. Run `watch author 600` in another terminal for ten minutes of scheduling and notifications. The desk by itself never schedules work. Use `jump reader` for a deliberate local focus change.

A worker must be enabled, enrolled for the same project and capability, different from the origin, idle on the recorded pane, free of a task title and free of another active Flow assignment. KOVAN binds the tmux server lifetime, session, window, pane and pane process. A second observation checks the pane before assignment, acceptance and start. A disconnected or stale observation cannot qualify. The five-second age limit concerns the local scan. Agent reports have their own 30-second limit. Neither a pane title nor an idle report alone is sufficient. Only recognized empty Codex or Claude composers currently qualify. A shell, demo pane, ambiguous layout, visible queue, active draft or copy mode is ineligible. If the pane is replaced, cancel or resolve outstanding work and explicitly enroll again.

## Record actual progress

These are separate actions by the participating operator or worker integration. Use each command when the event actually happens. A recorded offer does not start a model. A manual start event is an assertion by the caller.

```sh
kovan -L kovan flow studio mail reader
kovan -L kovan flow studio seen docs1 reader 1
kovan -L kovan flow studio accept docs1 reader 1
kovan -L kovan flow studio started docs1 reader 1
kovan -L kovan flow studio heartbeat docs1 reader 1
kovan -L kovan flow studio ask docs1 reader 1 "Which platform?"
kovan -L kovan flow studio answer docs1 author 1 "Linux desktop"
kovan -L kovan flow studio result docs1 reader 1 ok "Install check passed" "checks/install.log"
kovan -L kovan flow studio show docs1
kovan -L kovan flow studio verify docs1 reviewer 1
```

Use the returned attempt number. The first attempt is 1. Only a different reviewer can record verification, and `verify` must run inside the verifier's own enrolled pane: ACTOR must be the name that pane is enrolled under, the pane that worked the task and the panes of its origin are refused, and `verify` is local only (refused through `--via`). The identity comes from the pane environment (`TMUX`, `TMUX_PANE`); it separates panes, not people, and is no proof against another process of the same user. The reviewer should inspect the exact outcome, summary and evidence before doing so. Evidence is a text reference. Flow does not open a file or run a command from that field. A failed or partial result is retained even after review. Worker and reviewer names have meaning inside a trusted account. They provide no proof of separate human identities.

### Say for which version

```sh
kovan -L kovan flow studio result docs1 reader 1 ok "Install check passed" "checks/install.log" --subject "$(git rev-parse HEAD)"
kovan -L kovan flow studio verify docs1 reviewer 1 --subject "$(git rev-parse HEAD)"
```

`--subject` names the version of the work, in a word of your own. A review for another version is refused, and so is one that leaves the word out when the result has it. A result without a version cannot get one from the reviewer. If the work changes after the result, use a new task or a retry. Flow compares the two words and does not know what they mean. With git, use the full commit of the head that was reviewed: it stays the same when something else lands first, and every new commit asks for a new review.

`show` then has `"review":"subject"`. Without a version, also in a journal from before this option, it has `"review":"no version given"`, and the desk shows `REVIEWED` in place of `VERIFIED`.

The word stands in the thread, as an event after the result. So it survives an older KOVAN that writes the same journal during an update. An older KOVAN does not ask for the word when it records a review: such a review reads `no version given`, although the result names one.

### See who waits for whom

`status` has a list `waiting`. `desk` prints it below the tasks when it is not on a terminal or runs with `--via`. The oldest comes first:

```text
  WAITS FOR                 SINCE    TASK          TITLE
  a reviewer                14 min   docs1         Check the install guide
  origin author             3 min    docs2         Review FAQ
```

An offer waits for its worker from the assignment on, also after it was seen. A question waits for the origin, a result for a reviewer. Running work waits for nobody until its worker has given no sign of life for five minutes. The list says who has to act. It does not say that something is wrong.

| Situation | Action |
| --- | --- |
| Lost response | Query `show ID`. A request can still arrive after a look that shows nothing, so replay the same submission with its original ID and arguments: it stays one job. Conflicting content is refused. An identical result returns the recorded outcome. `seen`, `accept`, `decline`, `started`, `cancel` and `stopped` happen once: repeated by the same actor they are refused with `this step is recorded already; look with show`, from another computer with `repeated`. Then look again, since the first one may have arrived. |
| Read a notification | `mail NAME` returns unread events. Use `read ID NAME SEQ` to acknowledge that recipient's events through a specific sequence. Reads survive a reconnect. |
| Quiet hours | `quiet NAME 22 7` suppresses watch output from 22:00 up to 07:00 UTC. The inbox retains messages. Clear with `quiet NAME 0 0`. Restarting watch may redisplay unacknowledged events. |
| Offer not accepted | After five minutes from assignment in `recorded` or `seen`, the next tick sends one `unopened` event to the origin. Check `mail NAME` for the worker and elapsed time. Marking an offer seen does not restart the timer. The state and reserved slot stay unchanged. The worker can still accept or decline, and the origin can cancel. A retry has its own timer. |
| No progress | After five minutes without a heartbeat in accepted or running, the next tick emits one stalled event and holds capacity. An open question waits for the origin's answer. No automatic retry follows. |
| Stop | `pause NAME` prevents further placement and starts. `resume NAME` checks the bound target. Stop a foreground monitor with Ctrl-C. Pausing does not end a model process. |
| Decline or cancel | `decline ID WORKER ATTEMPT` declines an offer. `cancel ID ORIGIN ATTEMPT` cancels unstarted work. Running work requires `stopped ID WORKER ATTEMPT` or a returned result. A late result stays attached to the cancelled attempt. |
| Try again | Use `retry ID ORIGIN ATTEMPT NEW_ID` after decline, cancellation or a verified unsuccessful result. The linked job gets a higher attempt number. An existing retry cannot fork a second child. |
| Report failure | Replace `ok` with `failed` or `partial` and include the available evidence. A terminal returning to idle never records success. |

## Opt-in inventory worker

Enroll a separate eligible pane with skill `inventory`, submit an inventory job and run `serve` in a separate foreground terminal. This built-in worker performs only a local pane inventory. It records a start inside its own routine and returns the pane count and a timestamped identity reference. It does not type into the pane, execute a title as code, wake an external model or authorize arbitrary actions.

```sh
kovan -L kovan flow studio enroll scout inventory %3
kovan -L kovan flow studio submit scan1 author inventory "Count active workspace panes"
kovan -L kovan flow studio serve scout 30
kovan -L kovan flow studio mail author
```

Both `watch` and `serve` run for 1–3600 seconds. They refresh scheduling while active. Only `serve` consumes the fixed inventory work. No permanent service is installed.

## One coordinator from another desktop

Use an explicitly trusted [machines file](machines.md) and the same KOVAN version on each end. Choose a single authoritative endpoint for a project.

```sh
kovan flow --via machines.toml east studio status
kovan flow --via machines.toml east studio submit docs2 author review "Review FAQ"
kovan flow --via machines.toml east studio show docs2
```

A request travels over the existing machine channel as bounded JSON on standard input. The caller checks the version, echoed arguments and task identity before accepting the reply. An unavailable endpoint or mismatched reply is unconfirmed. Check the original endpoint before retrying. Use the same coordinator for every action. The desk over this route prints one snapshot. Run the interactive desk, jump and monitors locally on the coordinator.

## Storage and limits

The private user directory contains `flow-v1.json` beside the separate handoff journal. Writers wait up to one second for the state lock. External observations run outside the lock. Before a write, Flow checks the snapshot again and retries if another writer changed it. Writes use a synced temporary file and atomic replacement. There is no replication, multi-master conflict resolution, automatic deletion, or background worker after exit. Keep this directory on a local filesystem. Task text, questions and evidence references are plaintext and may also appear in shell history. Keep secrets and transcripts out. Projects filter records and routing within this account. Use separate accounts for separate trust boundaries.

[Real terminal scenario](../tests/flow.sh) · [Duplicate-delivery benchmark](../tests/flow_race.py) · [Source](../src/mux/machines/flow.rs)
