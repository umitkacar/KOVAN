[Master guide](MASTER-GUIDE.md) / [Roadmap](ROADMAP.md) / [CLI](cli.md)

# Live machine desk · 0.9 candidate

Monitor local and SSH endpoints in one list. Each `[[machine]]` entry defaults to monitoring. Set `input = true` only for a personal endpoint where you intend to type. Managed endpoints always refuse interactive joins. No hosted account or model API is needed.

## Install

Use the [build prerequisites](getting-started.md#build-a-matching-pair) in a checkout containing the 0.9 candidate. Run from a regular shell outside tmux.

```sh
cargo fetch --locked
make install
export PATH="$HOME/.local/bin:$PATH"
kovan --version
```

The default user prefix is `~/.local`. To install alongside another version, run `make install PREFIX="$HOME/.local/kovan-09"` and put that prefix's bin directory on PATH. Keep the executable in `bin/kovan` and the matching tmux binary in `lib/kovan/tmux`. The installer refuses an unrelated or different file and accepts an identical pair. No shell startup file is changed.

## Start locally

Run the following once in a new test environment. Reserve these two server names for this exercise. Save the example configuration as `machines.toml` in a private directory.

```sh
kovan -L desk-a start --detach studio
kovan -L desk-b start --detach studio
```

```toml
[[machine]]
name = "east"
server = "desk-a"
input = true

[[machine]]
name = "west"
server = "desk-b"
```

```sh
kovan machines machines.toml
kovan machines machines.toml --json
kovan desk --machines machines.toml
```

Start with at least 60 columns. The example enables input only on east. Use **F9** to focus the rail, **/** to search, **Enter** to select east and **F10** to return to its terminal. Press **q** in the rail to exit. Selecting a monitor-only row never attaches to it. Omit `input` on every host for a standalone monitor.

An unavailable endpoint stays listed. The desk refreshes endpoints independently. After a disconnect, select an available row explicitly. It never routes keystrokes to the next host by itself. Reopen the desk to read a changed configuration.

## Navigate across machines

Set `colony = "ours"` or `colony = "outside"` in each machine entry to group
the pinned rows by ownership. For example, a team laptop reached over SSH
can be **External** under **OUR COLONIES**. In a mixed file, missing labels
appear under **UNASSIGNED**. Without labels the original flat list remains.
The numbers follow configuration order even when the display is grouped.
Ownership labels never grant access or change keyboard permissions.

For an attached SSH terminal, the desk uses the remote window dimensions
to leave more space on the right. On local GNOME Terminal under X11, click
**Fit** or press **F9** then **f** to fit a shared terminal. This reduces
the local font by up to four steps per action when needed. Remote windows
and other clients retain their existing size. Use **Reset** for the default
font. Older endpoints without `viewport` data still support manual zoom.

The machine list pins one row per endpoint above the scrolling teams when
there is room. **Host** means a local connection and **External** means SSH.
**RO** marks a monitor-only route, and each of its pane rows ends with **%** after the state, so a row you can only watch never looks like one you can type into. Counts are terminal panes, including shells.
An ellipsis indicates a pending probe and **OFF** indicates a failed probe.

Press **F9** to focus the list. Click a machine or press **1** through **9**
in configuration order to jump to its first row. This clears the search and
leaves the right terminal connected. Choose a writable pane with **Enter**.
Use **F10** to return to the terminal. Search accepts digits literally.

Click the **▾** or **▸** beside a machine to collapse or expand its teams.
Click its name or use its number to expand and jump to it. Press **c** to
collapse the selected machine, **C** to collapse all, or **a** to expand all.
Search covers expanded teams. Collapsing only changes the list. Counts keep
updating, the right terminal stays attached, and refreshes and zoom preserve
the folds until you close the desk.

Use the terminal's zoom shortcuts to change the font. The private divider
adjusts on the next refresh when the column count changes. A manual divider
position lasts until the next width change. Very short windows hide the
pinned rows to preserve navigation.

## Open the rail in iTerm2

Use the [iTerm2 launcher](../examples/iterm2-desk.py) with the iTerm2 Python API enabled on your Mac and the `iterm2` package installed in the interpreter. Run it from a regular terminal. Give the window at least 60 columns.

```sh
python3 examples/iterm2-desk.py machines.toml --font-size 14
```

The launcher opens a dedicated tab in the current window. Use `--new-window` to choose a separate window on first launch or `--bin /absolute/path/to/kovan` to choose an installation. Launching again with the same paths focuses the existing desk. Font and mouse settings apply only to its session. Use `--profile NAME` to open the desk with an iTerm2 profile, for example a Dynamic Profile made from the same theme as your GNOME Terminal profile: the profile keeps its own font and colours, and the launcher sets only mouse reporting and title locking (`--font-size` then has no effect). On keyboards where the function row controls media, use **Fn + F9** and **Fn + F10** or click directly in the rail and terminal.

Put both machines in the same file. Use trusted SSH configuration and the same version on both ends. A local example and a remote example follow.

```toml
[[machine]]
name = "Mac"
server = "default"
input = true
operator = true

[[machine]]
name = "Ubuntu"
ssh = "build-host"
server = "default"
program = "/opt/kovan/bin/kovan"
input = true
operator = true
```

### An operator desk across two hosts

In a trusted deployment, an operator can put local and remote teams on one rail. Each endpoint must run a matching KOVAN build. Add `operator = true` and `input = true` to the relevant machine entries. The ordinary interactive path continues to refuse managed sockets. The single-host `operator.toml` grant never authorizes a remote join.

On each endpoint, the account owner must separately enable the exact socket and session names in a private regular file at `PREFIX/lib/kovan/machine-operator.toml` (mode `0600`). This is an opt-in for that installation, shared by anyone with access to the same OS account. It cannot isolate users who already have access to the underlying tmux socket. Only enable sessions the operator may use.

```toml
socket = "/absolute/path/to/the/socket"
keyboard = true
sessions = ["studio"]

[[group]]
name = "Design"
session = "studio"
windows = ["layout", "palette"]
```

The rail shows a machine name and team for each group. Use **/** to search for a machine or operator, **Enter** to join and **F9** to return. The right terminal attaches only after selection. A join checks the endpoint policy and the live target identity again. Switching can affect other viewers of the same session. Disconnect existing clients before revoking access.

## Connect an SSH host

Install the same candidate on the remote machine. Make `kovan` available on its non-interactive PATH and start the intended workspace there. Use an existing trusted SSH alias with non-interactive login already configured. The optional environment variable `KOVAN_SSH_CONFIG` selects a trusted, absolute SSH configuration path. Do not point it at a configuration supplied by someone else.

```toml
[[machine]]
name = "build"
ssh = "build-box"
server = "kovan"
```

Add this stanza to your configuration only when the host is ready. A server name defaults to `kovan`. For a local Unix socket use `socket = "/absolute/path/to/socket"` instead of server or ssh. Use 1–16 named endpoints, with unique names and routes. Labels use up to 48 ASCII letters, digits, underscores and hyphens and cannot start with a hyphen.

SSH commands use batch mode. There is no interactive password prompt in the rail. Inventory and task proposals use a non-interactive stream. The selected attachment gets a PTY. Check network access and the remote installation with the host operator before enabling it. Two local source servers exercise the same routing logic, but do not test a real network or remote OS.

### Prefer Ethernet, then Wi-Fi, then Tailscale

Keep a single alias such as `ssh = "Mac-ts"` or list trusted aliases for
the **same machine and server** in priority order:

```toml
[[machine]]
name = "Mac"
ssh = ["Mac-ethernet", "Mac-wifi", "Mac-ts"]
```

Give all aliases of one computer the same `HostKeyAlias` in your SSH configuration:

```
Host Mac-ethernet Mac-wifi Mac-ts
  HostKeyAlias my-mac
```

SSH then compares the host key on each route with the one it knows for `my-mac`,
and refuses an alias that leads to another computer. This needs SSH's own check
of host keys: with `StrictHostKeyChecking no` it lets the other computer in.
A join and a transfer also check the exact pane. Flow has no other way to notice
it. Connect once by hand after the change, because SSH keeps the key under the
new name.

KOVAN follows the order you supply. Empty lists, blank aliases and duplicate
routes are invalid. Each route gets a two-second SSH connection timeout,
except the last (four seconds). The desk remembers the last connected route
in memory and checks earlier routes again at most once every 60 seconds.
A fresh process starts at the first alias.

`kovan machines FILE` shows `Mac · online via Mac-wifi`. The rail shows
the alias too. JSON includes `route` (null for a local or offline machine).
An offline entry reports the attempted aliases and short failure reasons.

Only an SSH exit of 255 with empty stdout and a recognized connection or
name-resolution error allows fallback. Authentication refusals, ambiguous
disconnects and remote errors stop the attempt. For multiple routes, Flow,
transfers and interactive joins first run a non-interactive `true` probe
without the payload. The selected route gets the actual request once.
If the connection then drops, check task history before taking further action.

## Propose a task across endpoints

Use the two local example servers above. Read the actual pane IDs from `kovan -L desk-a -t studio list` and `kovan -L desk-b -t studio list`. The following example assumes the source pane is %0. Replace it if different.

```sh
kovan -L desk-a -t studio task %0 "Check checkout rounding"
kovan machines machines.toml
kovan transfer machines.toml FROM TO --id review-01 --note "Compare cart and receipt" --stage verify
```

Replace FROM and TO with **the full first-column targets** printed by machines, for example `east/123.1700000000.0.0.0.456`. Each target binds the chosen host label to server PID, server start time, session, window, pane and process. Re-list after any move or restart. The source must have a task and the destination must be empty. The note travels in the JSON request body. Keep sensitive data out of arguments, notes and titles.

The receipt contains a destination journal ID. On the destination, check the request and decide whether to accept. For the local example use

```sh
kovan -L desk-b -t studio inbox
kovan history ID
kovan -L desk-b -t studio accept ID
```

A pending receipt means the proposal was stored. Acknowledgement does not run an agent. Acceptance writes a title only. To decline, use `cancel ID` in the same destination context. A repeated request with identical content and the same origin and request ID returns the recorded state. Reusing that identity with different content fails. Use a new ID for each new task. If acknowledgement is lost, inspect destination history before retrying. Machine names describe operator configuration and do not authenticate a sender.

## Optional roster

With an existing local `mesh-list` CLI on PATH, run `kovan roster --json` or `kovan desk --machines machines.toml --mesh`. The adapter reads only the roster command's JSON output. It retains name, role, terminal backend, liveness and readiness. A roster row is read-only. Ready does not imply idle, and a label cannot be used as an attachment or transfer target. No controller, private bridge or tunnel code ships with KOVAN.

## Failure semantics

- `machines --json` with a file argument reports one result per configured name. Check `complete` and each `online` flag. A partial result exits nonzero.
- Inventory reads have a time budget. A failed route can mean network loss, unsupported protocol, missing binary or absent server. Treat it as unavailable, not as a dead agent.
- `fleet` combines saved inbox files. It never updates them. The live command is `machines FILE`.
- Existing attached clients can see window selection changes on a shared source session. Review [data handling](architecture.md) before sharing a workstation or exporting results.

## Remote installation paths

When the SSH login does not have the user prefix on PATH, set `program = "/opt/tools/bin/kovan"` in that machine's trusted configuration. This optional field is restricted to an absolute path ending in `/kovan`, with ASCII letters, digits, underscores, hyphens, periods and slashes. Dot path components are refused. Keep the matching tmux binary under the same prefix. User task content is carried on standard input.

[Network validation](network-test.md) · [Remote project coordination](flow.md#one-coordinator-from-another-desktop)
