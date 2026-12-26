[Türkçe](tr/settings.md)

# Settings

KOVAN has one small file of yours, for [what it may do](#what-kovan-may-do). For everything else it reads the variables below when a command begins, and keeps its marks in tmux. The [documentation graph](wiki/README.md) checks the names on this page against the program: a setting that is missing here fails the tests. What is said about them was read by the people who built it.

## For every day

| Variable | Values | What it changes |
| --- | --- | --- |
| `KOVAN_LANGUAGE` | `en`, `tr` | The language of the screens. Without it the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is set decides: Turkish when it names Turkish, otherwise English. JSON is the same in both |
| `KOVAN_CHECKPOINTS` | `off` | A sidebar opened with it does not [save the layout](wiki/checkpoint.md) by itself. Saving by hand still works |
| `KOVAN_HANDOFF_EXPIRE_HOURS` | `1` to `8760`, else 72 | After so many hours an open [handoff](wiki/handoff.md) cannot be accepted any more. It stays in the history |
| `NO_COLOR` | anything but empty | Every screen without colours |

## What KOVAN may do

`kovan settings` shows two switches, `worktrees` and `links`, and who decides about each. Both start at `forbidden`, and this version does neither yet. They stand in `~/.config/kovan/settings.toml`; [the command](cli.md#settings) says how the file is read and how the owner of a computer locks them.

| Variable | Values | What it changes |
| --- | --- | --- |
| `KOVAN_WORKTREES`, `KOVAN_LINKS` | `forbidden` | Forbids it for whatever runs with this variable. It can never allow: any other word forbids as well, and `kovan settings` says so |

## For a desk and other machines

| Variable | Values | What it changes |
| --- | --- | --- |
| `KOVAN_DESK_TITLE` | text, at most 40 characters | The first part of the window title of a [desk](desk.md), for a launcher that looks for its window by title |
| `KOVAN_SSH_CONFIG` | absolute path | The SSH configuration that KOVAN gives to `ssh -F` for the computers of a [machines file](machines.md). `kovan remote` does not read it. Never one that somebody else has sent you, and not one inside the repository or the folder in which you stand: KOVAN refuses it. A home that is a repository counts when you stand right in it |
| `KOVAN_ACTIVITY_FILE` | absolute path | A file in which a program of yours reports [background work](cli.md#the-activity-feed). With it every server counts as managed: `kovan desk --interactive` is refused, and an agent at rest that is not in the file reads UNKNOWN. [More](troubleshooting.md) |
| `KOVAN_ASK_BY_PROGRAM` | anything | KOVAN asks a tmux server by itself, over its socket. With this it starts a tmux client for each question, as versions before 0.9.0-alpha.10 did. For a comparison, or when something stands between KOVAN and its core |

## Where files go

| Variable | Without it | What lies there |
| --- | --- | --- |
| `XDG_STATE_HOME` | `~/.local/state` | `kovan/`: the handoff journal, the checkpoints, the steps and claims of Flow, the list of open views. An absolute path, or it is ignored |
| `XDG_RUNTIME_DIR` | `~/.cache` | `kovan/`: empty folders that serve as locks, so that two starts do not run into each other. An absolute path, or it is ignored |
| `TMUX_TMPDIR` | `/tmp` | A setting of tmux: the folder of its sockets, `tmux-UID/NAME`. KOVAN looks there for a [server](wiki/server.md) that is given with `-L NAME` |

## When you install or build

| Variable | Read by | What it changes |
| --- | --- | --- |
| `KOVAN_PREFIX` | the installers | Where KOVAN is [installed](install.md). Absolute, `~/.local` without it |
| `KOVAN_ARCHIVE_DIR` | the installer of a release | A folder with the downloaded files, for a computer without a network |
| `KOVAN_BUILD_REVISION`, `KOVAN_BUILD_ID` | the compiler | What `kovan --version` prints after the number |

## Files beside the program

Three files in `lib/kovan` belong to the owner of an installation, not to everyday use, and none of them is there at first: `activity.toml` ([background work](cli.md#the-activity-feed)), `operator.toml` ([a keyboard for one managed server](desk.md#local-operator-keyboard)) and `machine-operator.toml` ([the same across two hosts](machines.md#an-operator-desk-across-two-hosts)).

## Pane options

Marks that KOVAN keeps in tmux. Look at one with `tmux -L kovan show-options -p -t %0`.

**Yours to set**, from a wrapper script for example:

| Option | What it says |
| --- | --- |
| `@kovan-agent` | Which agent runs here: `claude`, `codex` and so on. It wins over what KOVAN sees by itself, and `kovan launch` writes it, too |
| `@kovan-name` | The name that the lists show for this pane |
| `@kovan-window-sidebar` | For a session: `off`, and a new window gets no sidebar by itself. `tmux -L kovan set-option -t SESSION @kovan-window-sidebar off`. The session remembers the KOVAN that made it: when that folder is gone after an update, new windows are bare until the session is made anew |
| `@kovan-sidebar-width` | Set a session’s preferred width in columns with `tmux -L kovan set-option -t SESSION @kovan-sidebar-width 30`. Use a whole number from 12 to 65535. Missing or invalid values use the usual 26-column limit. The sidebar fits within 40% of the window where space permits. KOVAN uses the preference on opening and when resizing a standard two-pane window. Reset with `tmux -L kovan set-option -u -t SESSION @kovan-sidebar-width` |

**Written by KOVAN.** Read them if you like; change them with the command beside them, not by hand:

| Option | What it holds | Command |
| --- | --- | --- |
| `@kovan-task`, `@kovan-lane` | Title and lane of the [board](wiki/board.md) | `kovan task`, `kovan lane` |
| `@kovan-report`, `@kovan-report-owner` | A state that a program has reported, and which program | `kovan report` |
| `@kovan-hook`, `@kovan-timeline` | What the [agent's own hooks](live-events.md) have said | `kovan hook` |
| `@kovan-sidebar`, `@kovan-session` | This pane is a sidebar, this session belongs to KOVAN | `kovan open`, `kovan start` |
| `@kovan-unsaved` | Why the layout of this session is not saved | `kovan checkpoints` |
| `@kovan-sample`, `@kovan-ending` | A pane of the demo, a demo that is closing | `kovan demo` |
| `@kovan-title` | The window title of a desk, on the desk's own server | `kovan desk` |
