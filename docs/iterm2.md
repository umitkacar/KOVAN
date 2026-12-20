[Master guide](MASTER-GUIDE.md) / [CLI](cli.md) / [Keyboard](keyboard.md) / [Desk](desk.md) / [Machines](machines.md)

# iTerm2 front end · preview (not released)

`kovan-iterm2` is a planned front end that shows a KOVAN workspace with native iTerm2 tabs, splits, badges and notifications on macOS. KOVAN's own code and its bundled tmux are not modified by it; like any tmux client, it can change the focused pane and window sizes. This page describes the **target** behaviour. Nothing here is released yet: until a part ships, use the [existing launcher](machines.md#open-the-rail-in-iterm2) and the terminal screens.

## Rules the front end keeps

- It reads only KOVAN's JSON: `list`, `home --groups FILE --json`, `inbox --json`, `wait --json`, `machines FILE --json`, `history --json` and the flow reports. See [JSON interfaces](json-api.md).
- It never sends keys to a pane on your behalf.
- A `tmux -CC` attach is a normal, writable client: every native split it opens accepts typing. So the front end uses `tmux -CC` **only** where KOVAN allows typing: your personal server, as with `kovan desk --interactive`, and personal machines with `input = true` (see [Machines](machines.md)). A socket managed by an activity feed is monitor only, unless its owner grants keyboard access in the operator file; KOVAN never attaches a typing client to it.
- Everything else stays read-only and is **never attached with `tmux -CC`**: a monitor, a shared server, a managed socket, or a machine without `input = true`. Those are shown only through KOVAN's own monitor (`kovan desk`) or from JSON. A read-only tmux client is not used for this, because such a client can switch its own read-only flag off and type.

## Install with one command

From a source checkout on a Mac with iTerm2, `bash Install.command` builds KOVAN and then installs this front end for that `kovan` (`integrations/iterm2/install.sh --prefix PREFIX/share/kovan-iterm2 --kovan PREFIX/bin/kovan`). It writes an iTerm2 AutoLaunch entry, so after you restart iTerm2 the KOVAN views are in View > Show Toolbelt and notifications start, without a separate command. The installed `kovan` is recorded in `PREFIX/share/kovan-iterm2/kovan.path`, because iTerm2 started from the Dock does not see `~/.local/bin` on its PATH.

- `KOVAN_ITERM2=0 bash Install.command` skips the front end; `KOVAN_ITERM2=1` installs it even where iTerm2 is not in `/Applications` or `~/Applications`.
- Native release archives do not carry `integrations/`; with one, run `integrations/iterm2/install.sh --kovan "$HOME/.local/bin/kovan"` from a checkout.
- The Python API stays your choice: `kovan-iterm2 doctor` tells you when it is off; the installer never turns it on.

## Requirements

- macOS with iTerm2 and its Python API enabled (Settings > General > Magic > Enable Python API). The Python API lets scripts read and control your terminal: enable it only if you trust the scripts you run, and keep iTerm2's script approval prompts on.
- The `iterm2` Python package (2.13 or later) and Python 3.11 or later.
- The same KOVAN version on every machine you open. Check each with `kovan doctor`. Planned: `kovan-iterm2 doctor` adds three checks (Python API enabled, `iterm2` package importable, a `tmux -CC` attach to the KOVAN core succeeds).

## Planned mapping

| KOVAN | iTerm2 (planned) |
| --- | --- |
| Sessions, windows, panes | Native tabs and splits through iTerm2's tmux integration (`tmux -CC`) on the KOVAN core socket, only where typing is allowed (see Rules). The tab title is the tmux window name; a pane's label (`@kovan-name`) is shown on its split |
| States: working, idle, done, blocked, unknown, shell, down | Session badge, tab color and a status bar component |
| Attention: blocked, done, down | A notification in `inbox` order (mechanism still being checked, see Open questions) |
| Unread rows | An unread mark on the tab until the pane is focused |
| Task (`@kovan-task`) and lane (`@kovan-lane`) | Badge second line; lane on the Board view |
| Home, sidebar, desk rail, task board, flow desk, inbox | Toolbelt web views; their keys work once the view has keyboard focus (see Open questions). The terminal sidebar and rail panes are not started, so nothing is shown twice |
| `kovan next` | Focuses the next blocked, otherwise done, pane. Also offered as a key binding |
| `kovan desk --interactive` | A native split you can type in, on a personal server only (as in KOVAN) |
| Terminal zoom (Ctrl+ / Ctrl- / Fit in GNOME Terminal) | `kovan-iterm2 zoom larger\|smaller\|reset\|fit`: the font is set once for that session and the window frame is kept, so the grid changes and the desk refits its divider as in GNOME Terminal. iTerm2's own Cmd+ / Cmd- keep the grid and resize the window instead. Open the desk in its own window for zoom and Fit: as a tab of a `tmux -CC` window its grid follows that window, not the font |
| `kovan desk --machines FILE` | A machine rail. Typing only for personal machines with `input = true`; managed sockets are monitor only unless their owner grants keyboard access; all others read-only |
| `kovan remote HOST` | A new tab running `ssh -t -- HOST kovan start main` (or the session name you give) |
| `kovan review`, `kovan browse` | The review screen in a session, or a Toolbelt web view; `browse` gains a macOS view |
| Text size keys | iTerm2 font size: Cmd +, Cmd -, Cmd 0 |
| Other verbs (`list`, `classify`, `wait`, `task`, `lane`, `handoff`, `accept`, `cancel`, `restore`, `history`, `transfer`, `roster`, `flow`, `--version`) | Unchanged CLI; the front end shows their results where noted above |

Global options `-L SERVER`, `-S SOCKET` and `-t SESSION` pass through unchanged.

## tmux -CC: detach, close, new tab

Under `tmux -CC` the tmux prefix key is not active: `Ctrl-b` reaches the program in the pane. iTerm2's own tmux menu replaces the prefix keys:

- **Detach** (the same as `tmux detach-client`) leaves every pane and its programs running. Use it to step away.
- **Closing a tab or window is not a detach.** iTerm2 asks whether to hide or kill it; **kill ends the tmux window and the programs running in it.** Detach instead if the work must keep running.
- `Ctrl-b c` corresponds to the menu's **New Tab**; `Ctrl-b z` to maximizing the split.

Planned: after an iTerm2 restart, starting `kovan-iterm2` again attaches and rebuilds the badges from `list`. After a KOVAN server restart, pane IDs are new, so old tabs are marked stale and never reused for a different pane.

## Open questions in the preview

These depend on iTerm2 capabilities that are still being checked; the rows above that rely on them may change:

- Giving keyboard focus to a Toolbelt view from a key binding (desk rail **F9**/**F10**, demo **Tab**, the views' keys).
- The notification mechanism, and focusing the pane from a notification click.
- The exact menu actions that replace `Ctrl-b d`, `Ctrl-b c` and `Ctrl-b z`.
- Home's preview (**p**) needs a JSON source in KOVAN; until then it stays on the terminal Home screen.

## Related

- [Keyboard reference](keyboard.md)
- [Desk](desk.md) and [Machines](machines.md)
- [JSON interfaces](json-api.md)
