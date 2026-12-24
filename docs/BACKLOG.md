[Roadmap](ROADMAP.md) / [Master guide](MASTER-GUIDE.md) / [Testing](testing.md)

# Agent coordination backlog

**Goal** · A person should know who received a task, whether work began, what needs a decision and where to find the result.

**Example** · Leaving someone a note does not show that they read it or started the work. KOVAN should show each step with separate evidence. An agent should not be sent a task merely because it appears idle.

## What exists now

The [0.9 Flow coordinator](flow.md) is a local, single-user desktop queue with optional SSH access. Named roles describe the operator's workflow. Independent OS identity remains outside this candidate. [`kovan launch`](workspace-recovery.md#preview-a-task) starts one agent with a task. Control from a phone is a program of its own: [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app). The original title-only handoff command keeps its existing behavior.

**Field report.** In one 15-pane sample the detector identified seven Claude panes as idle and left eight Codex panes unknown. Two inbox entries were observed, with zero confirmed replies at the time. These observations motivated the backlog. They are not a general accuracy study.

## Priority and acceptance

P0 protects identity and delivery. P1 closes the work loop. P2 adds automation after the underlying evidence is reliable. Status describes this candidate, not a production deployment.

| ID | Priority and status | Deliverable | Required evidence |
| --- | --- | --- | --- |
| A01 | P0 · Linux and macOS pass | Recognize Codex under a foreground Bash → Node wrapper and detect the compact empty composer | Reproduce the missing provider and the footer mismatch separately. Reject background children, PID changes, ambiguous siblings, drafts and queued input. Preserve working and approval signals. |
| A02 | P0 · local pass | Fresh state with timestamp, source and age | Show a real working → idle transition and measure its delay. Disconnect the source and mark it stale. Never infer a successful task from idle. |
| A03 | P0 · local pass | Find eligible idle agents | Match capability, project, permission, fresh idle evidence and unclaimed capacity. Exclude unknown, blocked, offline and queued seats. With no match, leave the task waiting. |
| A04 | P0 · local races and two computers passed | Deliver a request once and record a receipt | Existing journal deduplication covers identical retries. Test simultaneous duplicate requests and a lost reply across independent hosts. Expose refused, unconfirmed and recorded separately. |
| A05 | P0 · local pass, Linux and macOS | Notify the intended recipient | Add an unread badge, a jump action and an explicit seen receipt. Check reconnect, quiet hours and repeat delivery. Reading a list must not acknowledge it. |
| A06 | P0 · local pass · trusted roles | Confirm ownership and actual start | Keep operator acceptance distinct from a worker acknowledgement. Require the assigned worker to return a task ID, attempt ID and a start event. Ignore unrelated terminal activity and stale acknowledgements. |
| A07 | P1 · clock tests passed | Detect a stall or decision request | A prompt opens one actionable alert. An expired heartbeat marks progress unconfirmed. A slow job with a fresh heartbeat stays running. Retry only after a human decision. |
| A08 | P1 · local pass, Linux and macOS | Report the result to the origin | Attach status, summary, evidence reference and attempt ID. Deliver once across reconnect. Preserve failure, cancellation and partial evidence. A reviewer closes the task. |
| A09 | P1 · local pass | Two-way task conversation | Link questions and replies to the request, preserve ordering and unread state, and prevent cross-project delivery. Keep raw terminal transcripts out by default. |
| A10 | P1 · Linux and macOS over SSH, a restarted Linux computer | Validate the transport on two computers | Verify same-number panes, stale identities, link interruption, reconnection and independent operation. Keep roster data separate from authority to execute. |
| A11 | P2 · inventory only | Opt-in dispatch and wake-up | Require explicit enrollment, allowed actions, a lease and a stop control. Prove at most one worker starts each attempt. A busy worker keeps its existing input. No blind terminal typing. |
| A12 | P2 · separate app · in use on one iPhone | Mobile interaction, in [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app) | A message typed on a physical iPhone reached its agent once, over the home network. Over a mobile network the list and a live terminal were read; typing there and a cancellation still need a recorded check. |
| U01 | P1 · Linux and macOS pass | Make the sidebar easier to follow | Distinguish cursor and actual focus, fit help at 26 columns, clarify Enter and Tab, and label reset accurately. Test keyboard, click and inherited SSH environments. |

## Evidence against the checks

- **A01–A03** · [Private terminal](../tests/flow.sh) exercises an observed working → idle transition, a paused enrollment, an occupied pane and loss of the server. [State tests](../src/mux/machines/flow.rs) reject an unfinished Claude draft and queued Codex input. Results do not establish a detector accuracy percentage.
- **A04–A06** · [Contention test](../tests/flow_race.py) checks 100 concurrent submissions and start pairs. The machine protocol and two competing inventory workers are exercised locally. The remote CLI returned the same waiting record on two SSH connections. On 23 December (commit 82f5989) a Mac and the Linux machine that keeps the queue submitted 125 requests at the same moment, while the SSH connection of the Mac was ended at one of five points. The other way round, with the queue on the Mac, 60 requests went from Linux with every step of their work cut as well, and 100 between two Linux machines. No job was recorded or started twice, and none was lost. One request without any cut got no answer within the limit of seven seconds; KOVAN said so, and the second try stood once. Its cause is not known. A cable that is pulled, a connection that freezes and a computer that restarts were not part of it.
- **A07–A09** · A five-minute deadline is exercised using controlled timestamps. The private workflow records a question, answer and single immutable result. Real multi-host interruptions at each lifecycle boundary, a long-running field trial and a separately authenticated reviewer remain open.
- **A10** · [Two physical computers](competition.md#two-computer-trial) passed the five-marker application-outage check. On 23 December a Mac kept its rail open while the server of a Linux machine ended and began again with the same name and the same pane number, three times: words typed meanwhile reached nobody, the new server got nothing before it was chosen, and one word afterwards. On 24 December (commit 1c88c6c) a Linux computer restarted eight times under one open desk of another one, four times in order and four times at once, with nothing written or closed; all were virtual machines on one host. Its row read OFF after 3 to 7 seconds and came back by itself within two seconds of the first login that worked, and its new pane got nothing before it was chosen. In six of the rounds the desk was used with a third computer meanwhile, and every word typed there arrived once and in order. What is typed after a computer has gone and before another terminal is chosen is lost, and the desk does not say how much. A cable that is pulled was not part of it.
- **A11** · Only the explicitly enabled inventory action runs. The operator can pause it. No arbitrary prompt, provider credential or external launch is part of this action.
- **A12** · Built as [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app). Its [table](https://github.com/umitkacar/kovan-z-app/blob/main/docs/parity.md) names the tests of each row. Desktop scoring excludes this item for every product.
- **U01** · [Terminal UI](../tests/experience.py) and [demo](../tests/demo.py) cover focus, search, click, Tab and the SSH zoom hint. Physical GNOME zoom was measured on an earlier build. On a Mac, Home, the sidebar, the desk and the board were used by keys alone, without one mouse event; the machine desk and the Flow view were not.

## Task lifecycle


| Event | Operator label | Evidence |
| --- | --- | --- |
| Proposed | Proposal ready | Local proposal with destination and scope |
| Recorded | Reached the inbox | Destination returned the matching record ID |
| Seen | Seen | Explicit recipient acknowledgement |
| Accepted | Work accepted | Named worker accepted this attempt |
| Started | Work started | Worker start event tied to the same attempt |
| Needs input | Awaiting decision | Task-specific question or approval prompt |
| Progress uncertain | Progress unconfirmed | Heartbeat deadline passed, with last known time |
| Result available | Result arrived | Worker outcome and evidence reference reached the origin |
| Verified | Checked | Review recorded by a distinct label on the immutable result. Identity is not independently attested |

Declined, cancelled and failed are distinct outcomes. Cancellation after a start is a request until the worker confirms it. Timing out does not imply cancellation. If a result arrives after cancellation, preserve it against its original attempt without reopening or assigning another task.

## Release order

1. **Observe** — A01–A03. Compare independent labels and state transitions in a disposable session before recommending a worker.
2. **Deliver** — A04–A06. Demonstrate a recorded request with no response, then a separate acknowledgement and start. Include a rejected duplicate.
3. **Close the loop** — A07–A10 and U01. Exercise failure, disconnect, a human answer and a delivered result across two hosts.
4. **Automate** — A11 after operator opt-in. A12 has its own repository and its own releases.

Track provider recognition and state correctness separately. Report confusion counts by provider, unknown rate, event latency (median and p95), duplicate starts, wrong destinations, jobs without acknowledged results and reconnect time. Every figure needs the sample size and a reference observation. Never use API consumption or number of running agents as a success metric.
