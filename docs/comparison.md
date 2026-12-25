[KOVAN](../README.md) / [Documentation](../README.md#documentation)

# Which workspace fits your workflow?

**Snapshot · 17 December 2026 · KOVAN 0.9.0-alpha.2** · [Desktop view (19 checks)](competition.md) · [Two-computer trial](competition.md#two-computer-trial) · [Offline comparison](compare.html) · [Matrix as data](comparison-data.json)

Start with the task you care about. A developer already running tools inside tmux may prioritize direct typing and shell automation. Someone reviewing changes from a phone may prioritize a mobile client and remote management. A point in one category cannot compensate for a required feature in another.

## Method

The checks were defined before the 0.7 workflow changes and are unchanged. Each category has two equally weighted checks. **AB** earns two points. **A** or **B** earns one. **—** earns none because we did not establish either check from the cited evidence. A blank can mean a documentation gap. The count covers first-party surfaces, including optional features and disclosed betas. Arbitrary third-party plugins and hypothetical scripts do not qualify.

| Category | Check A | Check B |
| --- | --- | --- |
| Terminal | Split an interactive terminal | Keep a persistent navigator visible while typing |
| Activity | Distinguish working from ready | Show that a person needs to answer or approve |
| Attention | Signal completion or a notification | Filter, acknowledge or focus outstanding items |
| Organization | Associate named work with a pane or agent | Organize work manually into groups or projects |
| Handoff | Explicitly pass a task between agents or their panes | Retain useful task context after the process exits |
| Review | Inspect local code changes | Review or create a pull request |
| Automation | Read structured status from a CLI or API | Wait for a named state with an explicit timeout |
| Remote | Attach to work on a remote host | Manage multiple connected machines together |
| Continuity | Return to retained work after disconnecting | Recover stored work after a server restart |
| Interfaces | Use a web UI or integrated browser companion | Interact with an agent through a mobile client |

KOVAN is scored only from its own source and the `kovan --help` output of the 0.9.0-alpha.2 build. Other tools are scored from their public repositories at the commit named in each section, reviewed on 15 December 2026 for the original six products. Ruflo was added on 17 December using the same checks. Links are pinned to that commit so a reader sees the same text we scored. The [desktop view](competition.md) re-reads tmux, Orca, cmux and T3 Code at later commits. Every score in both views agrees.

## Evidence matrix

**20 checks, including the mobile client.** The desktop totals below the table omit that check.

| Category | KOVAN 0.9 | tmux | Herdr | Orca | cmux | T3 Code | Ruflo |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Terminal | AB | AB | AB | AB | AB | AB | AB |
| Activity | AB | — | AB | AB | AB | AB | AB |
| Attention | AB | AB | AB | AB | AB | AB | AB |
| Organization | AB | AB | AB | AB | AB | AB | AB |
| Handoff | AB | — | AB | AB | AB | AB | AB |
| Review | AB | — | — | AB | A | AB | AB |
| Automation | AB | A | AB | AB | AB | AB | AB |
| Remote | AB | A | AB | AB | AB | AB | A |
| Continuity | AB | A | AB | AB | AB | AB | AB |
| Interfaces | AB | — | B | AB | AB | AB | AB |
| **Total / 20** | **20** | **9** | **17** | **20** | **19** | **20** | **19** |

**Desktop totals out of 19** · KOVAN 19, tmux 9, Herdr 16, Orca 19, cmux 18, T3 Code 19 and Ruflo 18.

The [desktop view](competition.md) is this matrix without Interfaces B, the mobile check, for every tool. Herdr, Orca, cmux, T3 Code and Ruflo lose a point there. The desktop view also lists the [conditions behind each KOVAN point](competition.md#evidence-matrix), such as Linux-only browsing and an authenticated GitHub CLI for pull requests.

A saved note and a resumed agent conversation both qualify as retained context, although they carry different amounts of information. A text diff and a full editing surface also differ. The table makes no claim about speed, detection accuracy or polish.

### Changes since the 14 December snapshot (KOVAN 0.7)

| Tool | Cell | Was | Now | Reason |
| --- | --- | --- | --- | --- |
| KOVAN | Remote | A | AB | 0.9 adds a live machine desk (`kovan machines FILE`, `kovan desk --machines FILE`) and a two-computer Linux trial; 0.7 only read saved snapshots offline. |
| tmux | Attention | — | AB | Bell and activity monitoring highlight a window, and the `M-n` binding moves to it. Neither identifies an agent's state. |
| tmux | Terminal | A | AB | The status line lists windows while you type, and in mouse mode a click on it selects a window. This meets the persistent navigator check, as the [desktop view](competition.md#evidence-matrix) records. |
| cmux | Handoff | B | AB | `cmux agent message` routes task text to another agent through its hooks and `cmux agent inbox` tracks replies. |
| T3 Code | Automation | A | AB | The `t3_thread_wait` tool accepts a named settlement condition and a timeout. |

Totals moved from KOVAN 18 → 19, tmux 6 → 9, cmux 18 → 19 and T3 Code 19 → 20. Herdr (17) and Orca (20) are unchanged. The tmux, cmux and T3 Code changes credit evidence the 0.7 review overlooked; they do not date when the features shipped.

## Sources and scope

### KOVAN 0.9 · 20

Evidence is the 0.9.0-alpha.2 source and its `kovan --help` output.

- **Terminal AB** · Splits come from the bundled tmux 3.8a. `kovan open` adds a sidebar while focus stays in the terminal. `kovan desk` keeps a left rail beside a read-only view of the selected pane, and `kovan desk --interactive` lets you type there on an unmanaged personal server ([rail](../src/rail.rs), [sidebar](../src/sidebar.rs), [desk](desk.md)).
- **Activity AB** · Screen classification with per-agent [manifests](../src/detect/manifests) separates working, ready and blocked panes; `kovan report AGENT STATE` lets a wrapper publish a state ([architecture](architecture.md#how-a-state-is-detected)).
- **Attention AB** · `kovan next` focuses the next blocked or done pane; `kovan inbox` lists attention items; the sidebar `a` key filters to attention.
- **Organization AB** · `kovan task %ID TITLE`, `kovan lane` and `kovan board` attach named work to panes; `--groups FILE` groups workspaces ([tests](../tests/groups.rs)).
- **Handoff AB** · `kovan handoff %FROM %TO --note`, `accept`, `cancel` and `kovan transfer` pass work explicitly; `kovan history` reads the journal even after shutdown ([journal](../src/mux/journal.rs)).
- **Review AB** · `kovan review` and `--staged` read local diffs; `--pr N` and `--prs` read GitHub pull requests through `gh` ([review](../src/review.rs)). Since 0.9.0-alpha.6 it also [opens one](cli.md#open-a-pull-request) after a typed yes.
- **Automation AB** · `kovan list` prints JSON; `kovan wait %ID --until STATE --timeout-ms N --json` waits for a named state with a deadline ([wait](../src/mux/wait.rs)).
- **Remote AB** · `kovan remote HOST` starts or resumes KOVAN over SSH. `kovan machines FILE` gives a live inventory and `kovan desk --machines FILE` puts local and SSH machines on one rail ([machine desk](machines.md), [machines source](../src/mux/machines.rs), [network test](../tests/network.py)).
- **Continuity AB** · tmux sessions survive client disconnects. After a server restart, `kovan restore ID %TO` copies a recorded task into an empty pane from the journal, which lives outside tmux ([what persists](architecture.md#data-and-journals)). The later [workspace checkpoint](workspace-recovery.md) also restores a saved layout and labels in fresh shells.
- **Interfaces A** · `kovan browse [URL]` opens an optional Linux WebKit window ([browser](../src/browser.py)). Linux only.
- **Interfaces B** · The iPhone app [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app) is paired with a code and six digits. On 24 December, an iPhone 12 Pro with app 0.5.2 and KOVAN 0.9.0-alpha.6 on a Mac showed the request of a Claude Code with its command, sent one Allow and one Deny to that question alone, and stopped a running turn; the effect of each was seen at the agent it was meant for. The connection was cut and came back on the same phone, and on an iPhone 14 Pro between Wi-Fi and Tailscale. One run each. The other tools were scored from their documents on 17 December; this point was added when it had been seen.

The two-computer trial in [competition.md](competition.md#two-computer-trial) covered Linux only. The later trials with macOS, a restarted Linux computer and a server that ended during typing stand in the [backlog](BACKLOG.md#evidence-against-the-checks). A network that is lost during typing remains untested.

### tmux · 9

Manual at [61b92c7](https://github.com/tmux/tmux/blob/61b92c7ce77c37fc5ef8bb5717cbcf3b72ac783c/tmux.1): splits, persistent sessions, named windows and sessions, formats and attach. [`monitor-bell`](https://github.com/tmux/tmux/blob/61b92c7ce77c37fc5ef8bb5717cbcf3b72ac783c/tmux.1#L6297-L6302) marks a window and the [`M-n` binding](https://github.com/tmux/tmux/blob/61b92c7ce77c37fc5ef8bb5717cbcf3b72ac783c/tmux.1#L396-L397) moves to the next window with a bell or activity marker, which meets both Attention checks under the original wording. `choose-tree` is modal, but the [status line lists windows](https://github.com/tmux/tmux/blob/037105eafd2b63b05a108277d377048188c710aa/tmux.1#L8385-L8410) while you type, and with mouse mode on a click there [selects a window](https://github.com/tmux/tmux/blob/037105eafd2b63b05a108277d377048188c710aa/key-bindings.c#L533), which meets Terminal B. The bundled tmux core has the same `MouseDown1Status` binding. Formats give structured fields (Automation A); `wait-for` is a generic channel, not a named-state wait with a timeout. A session on an SSH host gives Remote A and survives a client disconnect (Continuity A); sessions do not survive a server restart without third-party plugins. tmux is a multiplexer baseline and a component of KOVAN.

### Herdr · 17

Repository head [fc0f99a](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/README.md) is unchanged since the 14 December review. The README documents working, blocked and idle states, several SSH machines in one window with independent reconnects, and layout restore after a server or machine restart. The [CLI reference](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/docs/next/website/src/content/docs/cli-reference.mdx#L345-L361) documents `agent prompt` to another agent and `agent wait --until STATUS --timeout MS`. The [Herdr product page](https://herdr.dev/) documents an iPhone, iPad and Android app that can answer an agent, which earns Interfaces B. We found no first-party web UI or integrated browser (Interfaces A) and no diff or pull request review (Review).

### Orca · 20

Repository head [0dd0820](https://github.com/stablyai/orca/blob/0dd082039d4cfe3f0daa69ac236a1fe890c05e61/README.md) documents split panes for agents, terminals, browsers and diffs, diff annotation, drafting commits and pull requests, SSH hosts and a Remote Orca Server, a built-in browser and iOS and Android apps. [Orchestration](https://github.com/stablyai/orca/blob/0dd082039d4cfe3f0daa69ac236a1fe890c05e61/docs/site/content/docs/cli/orchestration.mdx) covers dispatch, results and bounded waits. [Session restore](https://github.com/stablyai/orca/blob/0dd082039d4cfe3f0daa69ac236a1fe890c05e61/docs/site/content/docs/model/session-restore.mdx) restores worktrees, splits, scrollback and the focused tab after a restart, and keeps agent processes running across an app quit; a host reboot ends the processes but the layout returns. [Mobile](https://github.com/stablyai/orca/blob/0dd082039d4cfe3f0daa69ac236a1fe890c05e61/docs/site/content/docs/mobile.mdx) and [commit and push](https://github.com/stablyai/orca/blob/0dd082039d4cfe3f0daa69ac236a1fe890c05e61/docs/site/content/docs/review/commit-push.mdx) support Interfaces B and Review B.

### cmux · 19

Repository head [11a8b26](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/README.md) (macOS desktop plus a separate TUI) documents notification rings and a notification panel, vertical tabs, splits, an in-app browser, `cmux ssh`, cloud machines, session restore and an [iOS beta](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/README.md#is-there-an-ios-app) on TestFlight. [`cmux agent message` and `cmux agent inbox`](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/CLI/CMUXCLI%2BAgentMessages.swift#L3-L32) deliver task text to another agent through its hooks (Handoff A). The [diff viewer](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/CLI/CMUXCLI%2BTypedDiffViewer.swift#L118-L121) handles staged and unstaged changes (Review A). [`cmux pr`](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/CLI/CMUXCLI%2BPullRequest.swift#L4-L30) links an existing pull request to the sidebar; creation and review stay with `gh`, so Review B is not met. The TUI documents [named terminals, states and waits](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/cmux-tui/spec/cli.md), [agent hooks](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/cmux-tui/docs/agent-hooks.md) and [machines](https://github.com/manaflow-ai/cmux/blob/11a8b26ee1eabcaa9f9c0e628cc40e70cfc9c8ac/cmux-tui/docs/machines.md). The column combines the desktop and TUI.

### T3 Code · 20

Repository head [b99374d](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/README.md) documents desktop, web and iOS and Android clients on one server, and remote machines over LAN, Tailscale or T3 Connect. [Thread organization](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/docs/user/thread-sidebar.md), [delegation](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/docs/user/subagents.md), [source control](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/docs/user/source-control.md) (review and merge pull requests), [remote access](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/docs/user/remote-access.md) and [terminals](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/docs/user/terminal.md) with scrollback across reconnects cover the other categories. The [terminal drawer](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/apps/web/src/components/ThreadTerminalDrawer.tsx) provides splits. The [`t3_thread_wait` tool](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/apps/server/src/mcp/toolkits/orchestrator/tools.ts#L304-L317) takes a [timeout and `untilDelegatedWorkSettled` / `untilOutput` conditions](https://github.com/pingdotgg/t3code/blob/b99374db6e923f5a3bc1672561295aa01d4d36e3/packages/contracts/src/orchestratorMcp.ts#L653-L686), which earns Automation B. The wait timeout is capped at 45 seconds per call.

### Ruflo · 19

**19/20 overall · 18/19 desktop** · Reviewed on 17 December 2026 at [9c032d2](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/README.md). This is a source and documentation review. The checks span optional integrations that can require different clients, permissions and accounts. The desktop calculation removes only Interfaces B for every project. A phone-dependent operation elsewhere in the rubric still counts, so the score does not promise a single desktop configuration.

| Category | A · evidence | B · evidence |
| --- | --- | --- |
| Terminal | [Agent Teams](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/docs/USERGUIDE.md#L1854-L1920) documents a split-pane mode through Claude Code and tmux. This requires the experimental integration. | The optional Claude Code [prompt band](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/plugins/ruflo-console/hooks/views/bar.ts#L235-L259) links to console views while you type. |
| Activity | The [phone host](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/phone-host/README.md#L84-L94) tracks active and completed turns for Claude and Codex. | [The Room](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/plugins/ruflo-console/README.md#L80-L85) surfaces approvals and questions. |
| Attention | [Task completion hooks](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/docs/USERGUIDE.md#L1902-L1920) can notify the lead. | [Needs you](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/plugins/ruflo-console/README.md#L82-L85) opens a session from the queue and acknowledges finished work after preview. |
| Organization | [Task creation](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/task-tools.ts#L261-L304) binds task descriptions and assigned agents. | [Named teams](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/docs/USERGUIDE.md#L1872-L1895) group tasks and workers. |
| Handoff | [Claim transfer and acceptance](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/claims-tools.ts#L232-L369) pass work to a named claimant. | [Saved sessions](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/session-tools.ts#L414-L468) can include tasks and memory. |
| Review | [Diff analysis](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/commands/analyze.ts#L45-L133) inspects local file changes and risk. This is a change summary. | [PR creation](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/github-tools.ts#L291-L321) uses authenticated GitHub CLI access. A local fallback record alone would not qualify. |
| Automation | [Task status](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/task-tools.ts#L309-L344) returns structured data. | [Managed agent prompt](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/managed-agent-tools.ts#L362-L400) waits for idle with a caller-supplied time limit. This requires a managed session. |
| Remote | [Full phone pairing](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/phone-host/README.md#L84-L97) permits remote terminal and agent tabs. Both ends must opt in. | **Unconfirmed.** [Federation](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/plugins/ruflo-federation/commands/federation.md#L6-L20) lists peers, exchanges messages and manages trust. We found no operator view or command for managing terminal sessions across multiple connected hosts together. |
| Continuity | A phone disconnect [stops stream listeners](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/phone-host/src/full-methods.mjs#L252-L269). The client can [list and resubscribe](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/phone-host/src/full-methods.mjs#L345-L371) to surviving terminals with scrollback. | [Session restore](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/v3/@claude-flow/cli/src/mcp-tools/session-tools.ts#L480-L552) reloads saved task records after restart. Live processes are outside this check. |
| Interfaces | [RuVocal](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/ruflo/src/ruvocal/README.md#L1-L12) provides a web interface. | [Mobile pairing](https://github.com/ruvnet/ruflo/blob/9c032d260830b225d9c75e995d664b1a8cdfe625/phone-host/README.md#L13-L25) supports the RuFlo or Orca phone app. |

## Where KOVAN leads and where it trails

**Where KOVAN is strong**

- It ties the full-coverage tools on every desktop check: 19 of 19 in the desktop view, with Orca and T3 Code.
- It is the only tool in the table that runs inside tmux with the user's existing terminal and shell, as a single Rust binary with its own bundled tmux core and no hosted account.
- Its handoff is an explicit, recorded, acceptable and cancellable transfer, with a journal that survives the tmux server ([flow](flow.md)).
- It is scriptable end to end from a shell: JSON listing, timed waits, inbox, handoff and history.

These are design differences, not measured leads. Three things have been [timed side by side with Herdr](#measured-side-by-side): coming back after a kill, finding the agent that asks, and going to another computer. KOVAN is ahead in none of them. **KOVAN does not lead any product in this table**.

**Where KOVAN trails**

- **Mobile client.** The check is met, and others are ahead all the same: Orca and T3 Code ship store apps, Herdr has a phone app, cmux has an iOS beta. [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app) can be built from its source and is in no store yet. There is no Android package.
- **Restart recovery depth.** KOVAN's Continuity B was scored for restoring a recorded task title into an empty pane. Herdr and Orca restore the whole layout and scrollback; Orca keeps agents alive across an app quit. KOVAN rebuilds windows, splits, folders, task labels and lanes from its last [checkpoint](workspace-recovery.md), up to 30 seconds old. The scrollback and the running programs are lost, the shells are new, and no agent is started again: KOVAN names each pane where Claude Code or Codex ran, with the line that gets the last conversation of its folder [back](workspace-recovery.md#get-an-agent-back).
- **Pull requests.** KOVAN reads them, [opens one](cli.md#open-a-pull-request) from a branch that is on GitHub after a typed yes, and [brings the comments](cli.md#comments-for-the-agent-that-opened-it) to the agent that opened it. It does not write a draft text, push or merge. Orca drafts them and T3 Code opens, reviews and merges them.
- **Agent launch.** In the [launch check outside the score](competition.md#can-i-start-an-agent-with-a-task), cmux starts an agent with an initial prompt in one TUI command and T3 Code starts a thread with a message. Herdr launches into a prepared shell pane and Orca starts a worker from an existing task. KOVAN's [`launch`](workspace-recovery.md#preview-a-task) starts Claude Code or Codex with the task after one Enter, and with `--wait` it says whether the agent has begun, needs you or has ended.
- **Distribution.** KOVAN has a [source installer and local package targets](install.md). A tested local artifact does not establish that a signed public download is available.
- **Platforms and field evidence.** KOVAN's machine desk was tried between Linux computers and between a Mac and a Linux computer, also with a server that ended while somebody typed ([evidence](BACKLOG.md#evidence-against-the-checks)). A Linux computer that restarted eight times under an open desk came back by itself. A cable that is pulled, a Mac that restarts and more than one Mac are untested. The integrated browser is Linux only.

### Measured side by side

**KOVAN claims no lead in any of the three.** All three trials are whole. The second and the third were run in three batches each and counted twice, by separate programs. A lead has to be there in every batch.

All of it: Herdr 0.9.5 as released, Ubuntu 24.04 in throwaway guests, stand-ins in place of real agents, keys sent by a program. The stand-ins write no title into their terminal, as real agents do. Not measured: Orca and the other products, macOS, a line with a delay, a link that is lost.

#### Coming back after a kill

The server is killed while 12 windows with 30 panes are open. The clock runs from the first command to a shell that answers in the restored layout. Each tool was killed 90 times.

| | Whole layout back | Median | 95 of 100 within | Commands |
|---|---:|---:|---:|---:|
| Herdr 0.9.5 | 90 of 90 | **1.18 s** | **1.33 s** | **1** |
| KOVAN, 24 December, before 0.9.0-alpha.6 | 90 of 90 | 2.58 s | 2.71 s | 3 |

Herdr was ahead in time and in commands. Its time may even be too high: the program that watched left three questions of Herdr about the terminal unanswered, which a real terminal answers at once. Measured in an Ubuntu 24.04 guest. A program sent the commands, so the time that a person needs to type them is not in it. Newer KOVAN versions offer the last layout [with one question](workspace-recovery.md#after-a-crash); that way has not been measured yet.

#### Finding the agent that asks

Twenty agents are open and one of them asks for a decision, a hundred times. The clock runs until the screen shows which one it is. Each field: the time within which 95 of 100 were shown.

| | First batch | Second batch | Third batch |
|---|---:|---:|---:|
| Herdr 0.9.5, list sorted by attention | 0.31 s | 0.31 s | 0.30 s |
| KOVAN 0.9.0-alpha.8 | 0.33 s | 0.34 s | 0.32 s |
| Herdr 0.9.5, as it comes | 40 not shown | 55 not shown | 39 not shown |

KOVAN was 0.02 to 0.03 s behind in every batch, when Herdr's list is sorted by attention. As it comes, Herdr's list had room for 11 of the 20 agents at this window size, so in 39 to 55 of 100 it did not show within four seconds which one asked; that something asked, it showed within about 0.30 s in 95 of 100. KOVAN met the bar that we had [set for it](competition.md#how-to-measure-a-lead), half a second for 95 of 100.

Against KOVAN: its list stood still once for 1.8 seconds, in a warm-up question, and showed an agent as asking that had its answer already; the question behind it took 0.64 s, over our bar. That was in the first batch, and in neither of the others. A trial with a slowed disk showed the same standstill while the layout was being saved; 0.9.0-alpha.9 no longer waits for that. And KOVAN called the ten quiet Codex stand-ins UNKNOWN where Herdr says idle. The screens of this trial come from KOVAN's own repository, which favours KOVAN.

#### Going to another computer

From a pane on this computer to one on another and back, a hundred switches in each batch. The clock runs from the first key to an answer from the pane. Each field: the median, and the time within which 95 of 100 were done.

| The way there | First batch | Second batch | Third batch |
|---|---:|---:|---:|
| Herdr 0.9.5, click | 0.03 s, 0.05 s | 0.04 s, 1.15 s | 0.03 s, 0.86 s |
| Herdr 0.9.5, keys | 0.18 s, 0.19 s | 0.19 s, 0.94 s | 0.18 s, 0.19 s |
| KOVAN 0.9.0-alpha.8, click | 0.40 s, 0.44 s | 0.44 s, 0.53 s | 0.39 s, 0.47 s |
| KOVAN 0.9.0-alpha.8, keys | 0.52 s, 0.92 s | 0.50 s, 0.57 s | 0.47 s, 0.50 s |

| The way back | First batch | Second batch | Third batch |
|---|---:|---:|---:|
| Herdr 0.9.5, click | 0.03 s, 0.06 s | 0.04 s, 1.19 s | 0.03 s, 0.90 s |
| Herdr 0.9.5, keys | 0.18 s, 0.19 s | 0.19 s, 0.67 s | 0.18 s, 0.29 s |
| KOVAN 0.9.0-alpha.8, click | 0.04 s, 0.04 s | 0.04 s, 0.05 s | 0.03 s, 0.04 s |
| KOVAN 0.9.0-alpha.8, keys | 0.14 s, 0.15 s | 0.13 s, 0.14 s | 0.13 s, 0.14 s |

Herdr is quicker as a rule on the way there. In the second and the third batch it had slow spells and at times made one wait for a second or more: 10 of its 200 switches in the second batch, 4 in the third and one in the first, 12 of the 15 by the click. The cause is not known; the third batch ran on another disk and had them too. KOVAN is steadier, slower on the way there and a little quicker on the way back by keys.

KOVAN met its own bar, one second for 95 of 100, by keys only just in the first batch. It loses its time there, where it opens a new SSH connection for each switch; keeping one open is not built yet. Neither lost anything when the typing waited for the pane: in the 1,248 such switches nothing went to a wrong computer and no half-typed line changed. What is typed before the pane is there was not judged.

## Roadmap to lead

All twenty checks are met, and that only ties Orca and T3 Code. To lead, KOVAN needs deeper versions of the thin ones, and a published timing win under the [matched trial protocol](competition.md#how-to-measure-a-lead).

1. **Mobile client (Interfaces B).** Built and [seen on a phone](#kovan-09--20). What is left: a store, and an Android package.
2. **Crash restore of layout and task titles.** Built, and tried on 23 December with a killed server: 40 of 40 random workspaces were rebuilt on Linux, 38 of them equal in every saved field, 2 without one of their two sidebars, and one workspace of six panes on macOS. Since then a pane whose folder is gone opens in the nearest folder above it and no longer holds up the others. It also names the agents that sat there and offers the line to go on, and starts none. Since 24 December [one command](workspace-recovery.md#after-a-crash) is enough: `kovan start` offers the kept layout, and Enter brings it back. What is left: restart a whole computer, and see a real agent go on after a recovery.
3. **One-key agent launch.** Built as [`kovan launch --wait`](workspace-recovery.md#know-whether-the-agent-has-begun): it starts Claude Code or Codex in a new session, registers the kind of agent and the task, waits with a limit and says what became of it. A real Codex 0.179.0 was started once on Linux on 24 December, in a folder that it had never seen: `begun` after 1.4 seconds, and it did its task. What is left: a Codex that asks first, and one that ends at once.
4. **Prebuilt packages.** Built: since 0.9.0-alpha.6 a release has signed archives for Linux (x86-64) and macOS (Apple Silicon), a disk image and an Ubuntu package, each with the bundled tmux, and a signed list of checksums. What is left: one package manager that fetches KOVAN by its name. The formula for Homebrew is attached to each release; its tap is not there yet.
5. **Multi-machine management.** Move from inventory and switching to running and supervising delegated work on another machine from the same rail, with macOS hosts, host restart and a dropped link tested. Those three were tried on 23 December: a Mac as the target, a link that is cut, and eight real restarts of a host under one open rail. What somebody types after a cut and before another terminal is chosen is lost. What is left: supervising delegated work from the rail.
6. **Pull request creation and comments.** Built as [`kovan review --open`](cli.md#open-a-pull-request) and [`--comments`](cli.md#comments-for-the-agent-that-opened-it), and used once on a real repository: the request was opened, and a review woke the agent that waited for it.
7. **Measured lead.** Attention, machine switching and recovery have been [timed against Herdr](#measured-side-by-side), and KOVAN leads in none. What is left: a connection to another computer that stays open, the one-question recovery on the clock, and the same trials against a full-coverage peer.

## Verification boundaries

KOVAN was exercised on Linux with private tmux sessions; competitors were scored from documentation and source, not by running them for this snapshot. Earlier binary checks of Herdr 0.9.5, cmux TUI, Orca 1.4.309 and T3 Code 0.1.16 are described in the [desktop comparison](competition.md). We did not test a physical phone, macOS desktop or other projects' test suites. Documentation can describe features newer than any released binary.

For corrections, open an issue with the product, version, check letter, a first-party reference and the shortest reproduction. Comparisons are separate from the [source inventory](../THIRD_PARTY.md).
