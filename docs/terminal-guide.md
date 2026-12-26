[KOVAN](../README.md) / [Documentation](../README.md#documentation) · [Türkçe](tr/terminal-guide.md)

# Terminal guide

[Tour](#take-a-tour) · [Workspace](#the-workspace) · [Keyboard](#keyboard-guide) · [Internals](#how-it-works) · [Build](#build-both-components)

| Where you are | Run | What happens |
| --- | --- | --- |
| In a regular shell | `kovan` | See local sessions, shell panes and agents in Home |
| Inside tmux | `kovan open` | Add a sidebar to this window and keep your current focus |
| Resuming a workspace | `kovan start` | Start or resume the main workspace directly |
| Starting a project | `kovan start studio` | Create or return to a named workspace |
| Checking activity | `kovan list` | Read the current session as JSON |
| Looking for a decision | `kovan next` | Focus the next blocked pane, then a finished pane |
| Following a task | `kovan -L kovan flow studio desk` | See eligible workers, unread events and task threads in one [live view](flow.md) |
| Organizing work | `kovan board` | Open the four-column task board |
| Reading a change | `kovan review` | Review unstaged changes to tracked files |
| Comparing live endpoints | `kovan machines machines.toml` | See a fresh list with machine-qualified targets |
| Monitoring multiple servers | `kovan desk --machines machines.toml` | See every configured machine. Enable typing per host with `input = true` |
| Inspecting the optional local roster | `kovan roster` | Get a read-only view when mesh-list is installed |
| Previewing a site | `kovan browse` | Open an optional WebKit companion on Linux |

For a persistent user installation, run `make install` after the initial Cargo fetch and add `$HOME/.local/bin` to PATH. See [installation and upgrades](machines.md#install) for custom prefixes. An existing different installation will not be overwritten.

## Take a tour

![The compact KOVAN sidebar in GNOME Terminal, with windows above a list of agents.](compact.png)

*The demo runs entirely on your machine. All three conversations are local examples.*

1. Press **Enter** in a demo pane. Its example cycles through blocked, working, done and idle. No real agent is launched.
2. Press **Tab** to select the sidebar, then **n** to see only the items that need you.
3. Press **Esc**, type **/api** and press **Enter** once to focus the matching pane. In the sidebar, **Tab** returns to the previous terminal.
4. From a second shell, run `kovan -L kovan-demo -t demo board` to try the board against the same three examples.
5. Press **q** inside an example to close the demo. In a sidebar, **q** closes just the sidebar. Press **Tab** in an example to reopen it.

The examples use their own `kovan-demo` socket and `demo` session. Reserve that session for demonstrations.

## The workspace

### One window, two surfaces

> [!IMPORTANT]
> **Shared tmux server?** Use `kovan desk` to monitor without attaching a client. Older builds affected by [#17](https://github.com/umitkacar/kovan-z/issues/17) need `kovan -S /absolute/socket desk --groups teams.toml --monitor` with your own paths.

Run `kovan desk` to check who needs you without changing focus or window size. On your own server, `kovan desk --interactive` keeps the team list on the left and a live terminal on the right. Each `[[machine]]` entry defaults to monitoring. Set `input = true` only for a personal endpoint where you intend to type. Managed endpoints always refuse interactive joins.

- **F9** moves focus to the rail. Type **/** to search and **Enter** to switch. **F10** returns to the terminal.
- **Ctrl-b d** detaches the right client. Press **q** in the rail to close the view. Use **Ctrl-b** with your own binding if you changed the prefix.
- For a direct entry, run `kovan -L default -t studio desk`. Add `--groups teams.toml` to reuse a personal grouping.
- The rail lists sessions from the selected server. A new private display server owns only the view. tmux clients on a shared source session can still see its window selection change.
- The interactive desk needs at least 60 columns. The default monitor can run in a narrower window. KOVAN-managed sessions already have their own sidebar.


### Start with the terminal you know

Run `kovan` outside tmux for **Home**. It reads the local `default` and `kovan` sockets without opening an agent, installing a hook or connecting to a remote host. To inspect a specific tmux server use `kovan -L NAME home` or `kovan -S SOCKET home`. The inventory refreshes every three seconds. Labels and process names appear immediately. Click a row to open the workspace, or use **p** for a read-only preview. Start Home in a regular terminal when attaching, to avoid nesting clients.

| Key | In Home |
| --- | --- |
| **0** · **1–9** | Show all sessions or choose a workspace |
| **↑ ↓** · **j k** | Move the selection |
| **/** · **n** | Search or toggle Needs You |
| **Enter** · click a pane | Monitor the selection, or attach to an unmanaged personal KOVAN session |
| **p** · **Esc** | Preview without typing, then return to the list |
| **o** or **Open** | Open the selected terminal according to the desk’s input policy |
| **N** · **w** · **d** | Start an agent, start a local shell or try the offline demo |
| **s** | Enter an SSH destination. Enter connects, Esc cancels |
| **?** · **q** | Show help or exit |

To skip Home, `kovan start` starts or resumes `main` on the `kovan` socket. A new managed server uses an empty tmux configuration. The managed session enables the mouse and applies KOVAN’s status bar. **Ctrl-b d** detaches. Run the same command to come back.

Already have your own tmux layout? Use `kovan open` in any window where you want the sidebar. KOVAN leaves global options alone. All windows in the same session are searchable. Selecting a window affects other clients sharing that tmux session.

Start your preferred agent normally. On Linux, KOVAN can also recognize a single foreground Bash → Node → Codex chain. It can identify an agent under a Node launcher when the foreground process is unambiguous. Node-only agent CLIs without a distinct foreground child can appear as a shell. If a wrapper hides its process name, set a pane label and provider before launching it.

```sh
tmux set-option -p @kovan-name reviewer
tmux set-option -p @kovan-agent codex
```

In a session of `kovan start`, `tmux` can answer `server exited unexpectedly`: the tmux of your system is older there, as on Ubuntu 24.04. Write `~/.local/lib/kovan/tmux` in its place. [Session and target errors](troubleshooting.md#session-and-target-errors)

Remove these overrides when switching tools with `tmux set-option -pu @kovan-name` and `tmux set-option -pu @kovan-agent`.

### Open a terminal for typing

Home opens a monitor for shared servers at any width. The `kovan` and `kovan-demo` servers open directly for typing unless an activity feed manages their socket. Use **Ctrl-b d** to detach from a direct connection or **q** to leave the monitor.

Press **p** to inspect a pane without attaching. The preview is read-only. **Open**, **Enter** or **o** opens the selected workspace. **Esc** goes back. Use `desk --interactive` for an unmanaged personal server when you want to type. Ordinary text typed into a preview is never forwarded.

### Text size

In GNOME Terminal, use **Ctrl + plus**, **Ctrl + minus** and **Ctrl + 0** to enlarge, shrink and reset text. The terminal menu offers the same controls. On compatible local GNOME Terminal X11 desktops, Home and the sidebar show **[−] Reset [+]** when there is enough width. The center button resets the font size. In an SSH session use your local terminal’s zoom shortcuts.

The optional controls use the focused window’s GTK actions through `gdbus`, `xprop` and `xdotool`. Home and the sidebar also accept **+**, **-** and **=** outside text entry. No global profile settings change. On Wayland, over SSH or in another terminal, use that terminal’s own shortcuts. **Ctrl-b z** changes the size of a tmux pane, independently of text zoom.

### Group a workspace

Group existing windows without renaming, moving or restarting them. Store a local file such as `teams.toml` outside the project if it contains private names.

```toml
[[group]]
name = "Interface"
session = "studio"
windows = ["design", "accessibility"]

[[group]]
name = "Other studio panes"
session = "studio"
```

```sh
kovan -L kovan home --groups teams.toml
kovan -L kovan home --groups teams.toml --json
```

Groups match the exact session and window names in file order. Each pane appears once. A group with no window list takes the remaining panes of that session. Unmatched panes stay available under their original session. The JSON form returns a one-time inventory without attaching. Reopen Home to pick up file edits.

### Plan work without losing the pane

![KOVAN task board with checkout tests in Doing, a label decision in Review, and release notes in Done.](board.png)

Each card represents a live or retained tmux pane. Use the pane ID from `kovan list` in place of `%2`.

```sh
kovan task %2 "Review the checkout flow"
kovan lane %2 review
kovan board
kovan board --print
kovan lane %2 auto
kovan task --clear %2
```

In the board, use **h j k l** or the **arrow keys** to move, **1–4** to assign a lane, **0** to restore automatic placement, and **Enter** to focus the pane. Press **q** to exit.

Automatic placement sends working panes to **Doing**, blocked or down panes to **Review**, explicit completions to **Done**, and remaining panes to **Todo**. Manual placement changes the card’s lane without changing the agent’s state. Titles and overrides live in tmux pane options and disappear with the pane.

### Hand work to another pane

![Handoff lifecycle: kovan handoff creates a pending record, kovan accept saves the intent as assigning and then accepted once tmux applies the title, kovan cancel withdraws it, and kovan restore copies a recorded task into an empty pane as a new restored record.](img/handoff-lifecycle.png)

See who needs input, wait for one pane or leave an explicit review request. All commands work without a model API. Use two live pane IDs from the same session and replace `%2` and `%5` below.

```sh
kovan inbox
kovan inbox --all --json
kovan wait %2 --until blocked,done --timeout-ms 30000 --json
kovan task %2 "Check the checkout totals"
kovan handoff %2 %5 --note "Compare the receipt with the cart" --stage verify
```

The last command prints a handoff ID. Replace `ID` with that value. The source keeps its task. An operator accepts or cancels the request. KOVAN never types into the destination or starts an agent.

```sh
kovan history ID
kovan accept ID
kovan history --json
```

- **Inbox** orders blocked panes, retained exits, open requests and completions. It omits handoff notes and raw screen text. Use `-t SESSION` for one session or `inbox --all` for one server. Add `--stale` to list only handoffs pending four hours or more. Incomplete scans return nonzero.
- **Wait** accepts one or more of `working,idle,blocked,done,down,unknown`. It exits with 0 on a match, 124 on timeout (default 30 seconds) and 1 on errors, including a missing pane. Only a retained exit counts as `down`.
- **Handoff** supports `discover`, `build` (default), `verify` and `decide`. The stages are labels. An operator can pass a task between different tools without granting execution rights. Use `kovan cancel ID` to close a request, including an old one after server shutdown. Cancellation never clears a pane.
- **Recovery** uses `kovan restore ID %7` to copy the title to an empty pane and record the parent ID. Inspect the note in history. Agent conversations, processes and shell state are never restored. Each restore creates a separate record. If an interrupted update shows `assigning`, inspect the destination and retry `kovan accept ID` on that record to reconcile it.
- **Storage** uses `$XDG_STATE_HOME/kovan/handoffs.json` or `~/.local/state/kovan/handoffs.json`. This private, plain-text file contains titles, notes, stages, timestamps and local target identifiers. Keep sensitive data out of notes. History spans local servers. With `-t`, history filters by the recorded session name even offline, while the live inbox follows session renames.

### Compare saved inboxes

Export an inbox on each machine and bring the files together through your normal file transfer process. Use a private directory because labels and task titles are visible. For example, on the first host run `kovan inbox --all --json > studio.json`. After collecting a second snapshot, run

```sh
kovan fleet studio=studio.json lab=lab.json
kovan fleet studio=studio.json lab=lab.json --html > overview.html
```

The text and self-contained HTML views show age at export. They never initiate a network connection. Refresh the files to update the view. Host labels are supplied by the operator.

### Review code and pull requests

```sh
kovan review
kovan review --staged
kovan review --prs --repo umitkacar/kovan-z
kovan review --pr 1 --repo umitkacar/kovan-z
```

Use **n / p** to jump between files, **j / k** to scroll, **h / l** to pan and **?** for help. Piping the output gives plain text. Local review uses Git. The optional GitHub views use your configured [GitHub CLI](https://github.com/cli/cli) and are read-only. The PR list shows up to 50 open requests. Metadata and patches come from separate requests and can change while loading.

### Preview a local app

<details>
<summary>Linux browser companion · screenshot and requirements</summary>

![KOVAN WebKit browser showing its local welcome page and keyboard shortcuts.](browser.png)

```sh
kovan browse
kovan browse http://localhost:3000
```

This opens a separate GTK window with a temporary WebKit session. Use **Ctrl-L** for the address, **Ctrl-R** to reload and **Ctrl-Q** to quit. It accepts HTTPS and loopback HTTP navigation. Sites you open can make network requests.

The optional browser needs a Linux graphical desktop and Python 3 with PyGObject, GTK 3 and WebKit2GTK 4.1. On Ubuntu the relevant packages are `python3-gi`, `gir1.2-gtk-3.0` and `gir1.2-webkit2-4.1`. The terminal itself has no GTK dependency.

</details>

### Resume a session over SSH

```sh
kovan remote --print build-box studio
kovan remote build-box studio
```

The first command prints the planned command without connecting. The second uses [OpenSSH](https://github.com/openssh/openssh-portable) to run `kovan start studio` on the host you name. Configure your SSH alias and install KOVAN with its bundled client on the remote host first. The remote host owns that session. Use the [machine desk](machines.md) to list explicitly configured endpoints together.

## Keyboard guide

| Key | Sidebar action |
| --- | --- |
| **↑ ↓** or **j k** | Move the selection without moving terminal focus |
| **Enter** or click | Focus the selected pane |
| **/** | Search names, provider, status, pane ID or window |
| **Enter** while searching | Focus the selected match in one step |
| **Tab** in the sidebar | Return to the previous pane |
| **Esc** | Clear a filter, close help or leave the sidebar |
| **n** | Toggle Needs You for blocked, down and unread items |
| **a** | Cycle through visible attention items |
| **?** | Show or hide help |
| **r** | Refresh now |
| **q** | Close the sidebar |

## How it works

![In interactive mode the rail and a tmux client share one window. The detector reads pane state and the journal records handoffs locally.](img/architecture.png)

| Layer | Responsibility | Implementation |
| --- | --- | --- |
| Terminal | Sessions, windows, PTYs, scrollback and focus | [tmux C core](../vendor/tmux) |
| Observation | Session inventory, screen snapshots and title-change notifications | [Rust transport](../src/mux.rs) · [Event listener](../src/watch.rs) |
| Detection | Provider identification, rule selection and conservative fallback | [Detector](../src/detect) · [22 manifests](../src/detect/manifests) |
| Coordination | Short-lived status reports and manual task ownership | [Lifecycle](../src/mux/lifecycle.rs) · [Tasks](../src/mux/tasks.rs) |
| Flow | Persistent task lifecycle, questions, heartbeats and receipts | [Coordinator](../src/mux/machines/flow.rs) · [Desk](../src/mux/machines/flow/desk.rs) |
| Handoffs | Human-approved task transfer, local history and snapshots | [Journal](../src/mux/journal.rs) · [Inbox](../src/mux/inbox.rs) · [Wait](../src/mux/wait.rs) · [Fleet](../src/mux/fleet.rs) |
| Interface | Sidebar, board, diff viewer and examples | [Sidebar](../src/sidebar.rs) · [Board](../src/board.rs) · [Review](../src/review.rs) · [Demo](../src/sample.rs) |

The sidebar listens for tmux title changes and coalesces bursts. Periodic snapshots cover text-only activity and gaps when the event listener rearms. KOVAN reads visible screens for recognized agents. Pane labels and rule names appear in JSON, while raw titles and screen contents stay out of it.

### Reading the badges

| Badge | Meaning |
| --- | --- |
| **WORKING** | The agent reports activity or matches an activity rule |
| **NEEDS YOU** | A prompt, approval or other request needs input |
| **STANDBY** | A ready signal matched. A generic Codex title alone is insufficient |
| **DONE** | A completion report or an explicit completion footer matched |
| **UNREAD** | This sidebar observed a background completion or a working-to-idle transition |
| **DOWN** | tmux retained a pane whose process exited |
| **SHELL** | No known agent was identified |
| **UNKNOWN** | The state could not be established, including scrollback without a fresh report |

Unread markers are local to a sidebar instance. Focus acknowledges a result. Reading the CLI list does not clear it. Removed panes disappear. A status is a navigation hint. It cannot prove a job succeeded or authorize input.

### Lifecycle signals

An integration running inside its own tmux pane can report status explicitly. KOVAN does not install global agent hooks.

```sh
kovan report claude working
kovan report claude blocked
kovan report claude done
kovan report clear
```

Reports expire after 30 seconds. Renew a long-running signal or clear it when switching tools. A fresh report remains visible in copy mode. A retained dead pane always shows DOWN. Without a report the screen detector suspends classification in copy mode. Try an isolated screen classification with `printf 'Allow command?\n' | kovan classify --agent codex`.

### Address a specific workspace

```sh
kovan -L kovan -t studio list
kovan -L kovan -t studio next
kovan -L kovan -t studio board
```

Use `-S /absolute/socket` for a custom socket and `-t SESSION` to select a session on a shared server.

## Build both components

The repository contains the tmux 3.8a **release source** and the release’s generated build files. The C build uses an isolated build folder and never downloads a tarball. Future changes to the C core can be made in `vendor/tmux`. Run `make core` to compile them. KOVAN uses its own `core/tmux` executable, resolved relative to the Rust binary. A system tmux executable is unnecessary. For existing sessions, use a compatible tmux 3.8a server.

The first line fetches the Rust dependencies, once, if they are missing. Everything below it uses only local inputs:

```sh
cargo fetch --locked
make
make check
./target/release/kovan demo
```

The test suite also requires Python 3, jq, Bash, Git, Clippy and rustfmt. `make check` runs formatting, Clippy with warnings treated as errors, Rust tests and isolated tmux scenarios. The optional `tests/compare.py` measures fresh CLI invocations on example screens and requires a separate Herdr CLI. It is not a live latency or accuracy test.
