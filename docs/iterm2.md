[Master guide](MASTER-GUIDE.md) / [CLI](cli.md) / [Keyboard](keyboard.md) / [Desk](desk.md) / [Machines](machines.md) · [Türkçe](tr/iterm2.md)

# iTerm2 front end · preview (not released)

The optional Python front end opens personal workspaces as native tabs and splits
with tmux control mode. It includes Toolbelt views, badges, inbox notifications
and session font controls. Use the [terminal desk](machines.md#open-the-rail-in-iterm2)
for the persistent two-pane layout. The native preview does not yet match every
terminal shortcut, Flow action or focus behavior. See [what works differently](#keys-that-work-differently-here).

## Rules the front end keeps

- It reads only KOVAN's JSON: `list`, `home --groups FILE --json`, `inbox --json`, `wait --json`, `machines FILE --json`, `machines FILE --config --json`, `history --json` and the flow reports. See [JSON interfaces](json-api.md).
- It never sends keys to a pane on your behalf.
- A `tmux -CC` attach is a normal, writable client: every native split it opens accepts typing. So the front end uses `tmux -CC` **only** where KOVAN allows typing: your personal server, as with `kovan desk --interactive`, and personal machines with `input = true` (see [Machines](machines.md)). A socket managed by an activity feed is monitor only, unless its owner grants keyboard access in the operator file; KOVAN never attaches a typing client to it.
- Everything else stays read-only and is **never attached with `tmux -CC`**: a monitor, a shared server, a managed socket, or a machine without `input = true`. Those are shown only through KOVAN's own monitor (`kovan desk`) or from JSON. A read-only tmux client is not used for this, because such a client can switch its own read-only flag off and type.

## Live state

With the AutoLaunch entry installed, iTerm2 starts the state loop with the Toolbelt: every 2 seconds it reads `kovan list --json` for KOVAN's default server and sets each attached pane's badge (pane name and state) and tab color. Only sessions of a `tmux -CC` window attached by this KOVAN core to that server are touched; other iTerm2 windows, including other tmux windows, are left alone. Until a KOVAN server exists, it writes one line to the Script Console and waits. The **KOVAN state** status bar component is registered too: add it once in Settings > Profiles > Session > Configure Status Bar to see the state in each session.

## Install with one command

On macOS, run the following from a source checkout with the build prerequisites installed.
This explicitly opts into the Python integration and its iTerm2 AutoLaunch entry.

```sh
KOVAN_ITERM2=1 bash Install.command
"$HOME/.local/share/kovan-iterm2/bin/kovan-iterm2" doctor
```

A plain `bash Install.command` installs only the core and terminal client. Choose a fresh
absolute prefix if a different version is already installed. The preview stores
the KOVAN path in `PREFIX/share/kovan-iterm2/kovan.path` for launches from the Dock.
After a normal iTerm2 restart, check the Script Console and View > Show Toolbelt.
An existing unrelated AutoLaunch script at the same path is preserved.

- Native release archives do not carry `integrations/`; with one, run `integrations/iterm2/install.sh --kovan "$HOME/.local/bin/kovan"` from a checkout.
- The Python API stays your choice: `kovan-iterm2 doctor` tells you when it is off; the installer never turns it on.
- `integrations/iterm2/install.sh --uninstall [--prefix DIR]` moves the AutoLaunch entry and the front end's files to the Trash (nothing is deleted; an AutoLaunch file the installer did not write is left alone). The whole prefix moves only if the installer created it; in a shared prefix such as `~/.local` only `venv/`, `bin/kovan-iterm2` and `kovan.path` move. Restart iTerm2 afterwards.

## Requirements

- macOS with iTerm2 and its Python API enabled (Settings > General > Magic > Enable Python API). The Python API lets scripts read and control your terminal: enable it only if you trust the scripts you run, and keep iTerm2's script approval prompts on.
- The `iterm2` Python package (2.13 or later) and Python 3.11 or later.
- Matching KOVAN installations on both hosts. Check each with `kovan doctor`.
  The separate `kovan-iterm2 doctor` checks the Python package, core executable,
  API preference and AutoLaunch file. Run the window test separately.

## Verify a development checkout

In `integrations/iterm2`, use `python3 -B -m unittest discover -s tests -t .`
with an installed KOVAN on PATH. Check the skip reasons in verbose mode.
On a Mac with the Python API enabled, `python3 -B tests/e2e_iterm2.py` opens
temporary windows on a private server and checks reuse, monitor isolation and cleanup.
This test does not exercise every Toolbelt view.

## Feature map and targets

| KOVAN | iTerm2 (planned) |
| --- | --- |
| Sessions, windows, panes | Native tabs and splits through iTerm2's tmux integration (`tmux -CC`) on the KOVAN core socket, only where typing is allowed (see Rules). The tab title is the tmux window name; a pane's label (`@kovan-name`) is shown on its split |
| States: working, idle, done, blocked, unknown, shell, down | Session badge, tab color and a status bar component |
| Attention: blocked, done, down | A notification in `inbox` order |
| Unread rows | An unread mark on the tab until the pane is focused |
| Task (`@kovan-task`) and lane (`@kovan-lane`) | Badge second line; lane on the Board view |
| Home, sidebar, desk rail, task board, flow desk, inbox | Toolbelt web views; their keys work once you have clicked into the view. `kovan-iterm2 start` opens the terminal sidebar as a split of its own, too: it keeps the saved layout up to date. `kovan-iterm2 home` and `kovan-iterm2 sidebar` (no arguments) show the registered Home or Sidebar view of a running Toolbelt of yours, found through its private record (0600, removed on exit, checked against the live process); without a running Toolbelt they say how to start it and exit 2. `kovan-iterm2 home ARGS` is KOVAN's own `home`, unchanged. `kovan-iterm2 open` stays the native-tabs attach and never starts KOVAN's sidebar pane |
| `kovan next` | Focuses the next blocked, otherwise done, pane. Also offered as a key binding |
| `kovan browse URL` | `kovan-iterm2 browse URL`: macOS opens it in your default browser (`/usr/bin/open`, never a shell); KOVAN's own browser companion is Linux-only. Same URL rule as KOVAN: HTTPS, or HTTP to a loopback host, without credentials, spaces or control characters; anything else, or no URL, exits 2. Third-party pages never load inside an iTerm2 Toolbelt view |
| `kovan fleet HOST=FILE... --html` | `kovan-iterm2 toolbelt --fleet HOST=FILE` (repeat per host): the Toolbelt **KOVAN Fleet** view serves KOVAN's own offline page over the saved `inbox --json` files, unchanged, only when it carries KOVAN's strict Content-Security-Policy and no script. Without `--fleet` the view does not exist |
| `kovan desk` (also `-L`, `-S`, `-t`) | `kovan-iterm2 desk`: the Toolbelt **KOVAN Desk** view, one read-only rail across the sessions of one server from `machines FILE --json` (tmux's default server unless `-L` or `-S`, as in KOVAN; `-t` lists that session first). The view has no form and no input path: nothing it receives reaches a pane |
| `kovan desk --groups FILE`, `kovan -S SOCKET desk --groups FILE --monitor` | The Home view's desk rail, from KOVAN's own `home --groups FILE --json`; read only. `--monitor` needs `-S` and `--groups`, as in KOVAN |
| `kovan desk --machines FILE` | The Desk view across the file's machines, grouped `machine · session`: a monitor-only machine is marked **RO** and its rows end with `%`; an unreachable one stays listed as **OFFLINE** |
| `kovan desk --interactive` | A native split you can type in (`tmux -CC`), on a personal server only; on a socket managed by an activity feed it is refused with KOVAN's own message |
| Terminal zoom (Ctrl+ / Ctrl- / Fit in GNOME Terminal) | `kovan-iterm2 zoom larger\|smaller\|reset\|fit`: the font is set once for that session and the window frame is kept, so the grid changes and the desk refits its divider as in GNOME Terminal. iTerm2's own Cmd+ / Cmd- keep the grid and resize the window instead. Open the desk in its own window for zoom and Fit: as a tab of a `tmux -CC` window its grid follows that window, not the font |
| `kovan desk --machines FILE` | A machine rail. Typing only for personal machines with `input = true`; managed sockets are monitor only unless their owner grants keyboard access; all others read-only |
| `kovan remote HOST` | `kovan-iterm2 remote [--print] HOST [NAME]`: a new window running KOVAN's own `ssh -t -- HOST kovan start NAME` (default `main`), with KOVAN's host and name rules; `--print` only prints it |
| `kovan machines FILE` | `kovan-iterm2 machines FILE` opens one window per machine (see Rules). `--json` and `--list` print KOVAN's live inventory instead, checked against its schema and the file; no window opens and a partial result exits 1, as in KOVAN. KOVAN alone reads the file (`machines FILE --config --json`), so both accept and refuse the same files; a kovan that is too old for this is named. `ssh` may list aliases in priority order: the first one that answers a payload-free probe carries the window, and only a recognised dial error moves on (as KOVAN does). `colony` only labels the window |
| `kovan roster`, `kovan transfer` | `kovan-iterm2 roster [--local] [--json]` and `kovan-iterm2 transfer ...` run the KOVAN verb unchanged and check its JSON: roster rows stay read only and are never a target; a transfer prints its one receipt for the same request ID, and a refusal prints nothing on stdout |
| `kovan doctor`, `kovan check-up` | `kovan-iterm2 doctor` checks the front end; `kovan-iterm2 check-up [--json] [--smoke]` runs KOVAN's own check-up first, then those checks, and is ready only when both are |
| `kovan launch AGENT DIR TASK` | `kovan-iterm2 launch AGENT DIR TASK [--print]`: KOVAN's own preview in a new iTerm2 window, outside tmux; you press Enter there (the front end types nothing). Then `kovan-iterm2 open -t SESSION` shows the new session as native tabs |
| `save-workspace`, `recover-workspace` | `kovan-iterm2 -L SERVER -t SESSION save-workspace NAME` passes through; `kovan-iterm2 -L SERVER recover-workspace NAME SESSION` rebuilds with KOVAN, then attaches iTerm2 to exactly that session (`--no-attach` prints the attach command). Without `-L` or `-S` both follow the core's default server, as KOVAN does |
| `kovan review`, `kovan browse` | The review screen in a session, or a Toolbelt web view; `browse` gains a macOS view |
| Text size keys | iTerm2 font size: Cmd +, Cmd -, Cmd 0 |
| Other verbs (`list`, `classify`, `wait`, `task`, `lane`, `handoff`, `accept`, `cancel`, `restore`, `history`, `flow` including `--via`, `--version`) | Unchanged CLI; the front end shows their results where noted above |

Global options `-L SERVER`, `-S SOCKET` and `-t SESSION` pass through unchanged.

## tmux -CC: detach, close, new tab

Under `tmux -CC` the tmux prefix key is not active: `Ctrl-b` reaches the program in the pane. iTerm2's own tmux menu replaces the prefix keys:

- **Detach** (the same as `tmux detach-client`) leaves every pane and its programs running. Use it to step away.
- **Closing a tab or window is not a detach.** iTerm2 asks whether to hide or kill it; **kill ends the tmux window and the programs running in it.** Detach instead if the work must keep running.
- `Ctrl-b c` corresponds to the menu's **New Tab**; `Ctrl-b z` to maximizing the split.
- `kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] keys detach|new-tab|zoom` does `Ctrl-b d`, `Ctrl-b c` and `Ctrl-b z` through the iTerm2 tmux gateway of exactly that client (fixed tmux commands only; nothing is typed into a pane). Bind it to keys in iTerm2 (Settings > Keys > Key Bindings) if you want the chords back. iTerm2's **View > Maximize Active Pane** sets the same tmux zoom.

After a KOVAN server restart the same pane IDs come back for other panes. The front end tells server lifetimes apart by the server's PID and start time (the identity KOVAN's pins use): every tab badged in the old lifetime is marked **Stale: server restarted** and is never used for a pane of the new server. Planned: after an iTerm2 restart, starting `kovan-iterm2` again attaches and rebuilds the badges from `list`.

The Sidebar view says when a layout is not saved, with the session and the reason, as `kovan -L SERVER checkpoints` gives them. It says nothing when you have switched the saves off yourself.

## Keys that work differently here

The Toolbelt views are pages without any script, and the only thing they may ask for is to focus a pane. That is on purpose: a page that shows the names and tasks of your agents can start nothing and change nothing. So some keys of the terminal screens have another way here:

| In the terminal | In iTerm2 |
| --- | --- |
| **Esc** clears a search or a filter, or closes a thread | The links **Clear** and **Back** on the page |
| The refresh by itself, every two or three seconds | The link **Refresh**, or its access key **r**. A page that reloads by itself would throw away a half typed search |
| **?** closes with any key | The help opens and closes in its place, by a click or its access key |
| **w**, **d** and **s** on Home: shell, demo, SSH | `kovan-iterm2 start`, `kovan-iterm2 demo`, `kovan-iterm2 remote HOST` |
| **+**, **-** and **=** | Cmd +, Cmd - and Cmd 0, or `kovan-iterm2 zoom` |
| **1** to **4** and **0** on the task board | `kovan lane` in a terminal. The board shows the new lane after a refresh |
| **Enter** on a card focuses its pane and closes the board | It focuses the pane; the board stays open beside it |
| **h** and **l** in the review pan the lines | Scroll sideways |
| A notification of the terminal brings its own window to the front | A click on the notification may show the window behind it: the one that attached to tmux. The Inbox page opens the pane that waits |
| **n** in the desk: who needs you | The link **Needs You** on the Sidebar page, or its access key **n** |
| **N** on Home and in the desk: a new agent | [`kovan launch`](workspace-recovery.md#preview-a-task) in a terminal, with the same preview before it starts |
| **p** on Home: the preview | It stays on the terminal Home screen |
| **,** on Home: the [settings](keyboard.md#settings) | `kovan settings` in a terminal. No page of the front end changes a setting |
| **F9** and **F10** in the desk, and **Ctrl-b ←**: between the rail and the terminal | A click on the page or in the pane. The front end binds no key of its own for it |
| **Enter**, **Tab** and **q** in the demo | They work in the demo's own terminal, not in a view |
| `kovan flow PROJECT desk`, `jump` and `watch` | The Flow view shows workers, tasks and one thread. `jump` and `watch` stay in a terminal: `kovan-iterm2 flow PROJECT ...` |

## Related

- [Keyboard reference](keyboard.md)
- [Desk](desk.md) and [Machines](machines.md)
- [JSON interfaces](json-api.md)
