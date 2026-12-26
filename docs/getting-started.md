[KOVAN](../README.md) / [Documentation](../README.md#documentation)

# Getting started

This guide takes you from a fresh checkout to a working agent desk in about ten minutes. You build KOVAN, try the offline demo, open your first agent pane and pass your first task to another pane.

These instructions build 0.9.0-alpha.10 from the checkout. The [one-command installer](install.md#install-from-source) builds a fixed revision of 0.9.0-alpha.9. On Apple Silicon, the alpha.3 disk image passed an isolated installation, terminal smoke check and demo. The optional browser requires Linux. You need no agent account, model API key or hosted service for anything on this page.

| Step | Time | You end with |
| --- | --- | --- |
| [1. Build](#build-a-matching-pair) | 3–5 min | `kovan` and its bundled tmux on your PATH |
| [2. Demo](#2-try-the-offline-demo) | 1 min | A feel for states, the sidebar and the inbox |
| [3. First agent pane](#3-open-your-first-agent-pane) | 2 min | A real agent in a managed session with a sidebar |
| [4. First handoff](#4-make-your-first-handoff) | 2 min | A task proposed, accepted and recorded |
| [5. The desk](#5-keep-everything-in-one-rail) | 1 min | One rail across all your sessions |

Try the [31-second video](media/kovan-tour.mp4) or [three examples](examples.md) before building.

## Build a matching pair

For a user install, run `bash Install.command` from the checkout after installing the prerequisites. See [installation options](install.md) for Ubuntu, macOS and prebuilt artifacts. The steps below build a pair you can run directly from the checkout.

KOVAN ships two executables that must stay together: the Rust client `kovan` and a tmux 3.8a core built from the source snapshot in this repository. The client never uses a different tmux from your PATH, because older tmux releases speak a different protocol. It can still read the agents of a server that your system's tmux started, and [says so](troubleshooting.md) when one cannot be opened.

### Prerequisites

| Need | Ubuntu package or tool |
| --- | --- |
| Rust 1.89 or later and Cargo | [rustup](https://rustup.rs) |
| C compiler and Make | `build-essential` |
| pkg-config, bison | `pkg-config`, `bison` |
| libevent and ncurses headers | `libevent-dev`, `libncurses-dev` |
| Git | `git` |

### Build

Run these in a regular terminal outside tmux:

```sh
git clone https://github.com/umitkacar/kovan-z.git
cd kovan-z
cargo fetch --locked
make
export PATH="$PWD/target/release:$PATH"
kovan --version
./target/core/tmux -V
```

- `cargo fetch --locked`: the only step that uses the network
- `make`: builds target/core/tmux, then target/release/kovan
- `kovan --version`: says `kovan 0.9.0-alpha.10`
- `./target/core/tmux -V`: the bundled tmux core

`make` builds offline from cached crates and the bundled tmux source. If you set `CARGO_TARGET_DIR`, replace `target` with that directory. When you copy a build elsewhere, keep this layout:

```text
target/
  core/tmux
  release/kovan
```

### Install into a prefix (optional)

```sh
make install
export PATH="$HOME/.local/bin:$PATH"
make install PREFIX="$HOME/.local/kovan-09"
```

- `make install`: installs into `~/.local`
- `make install PREFIX="$HOME/.local/kovan-09"`: in its place, if you want a separate prefix for each version

The installed layout is `PREFIX/bin/kovan` plus `PREFIX/lib/kovan/tmux`, with the license files and notices under `PREFIX/share/doc/kovan/VERSION/`. The installer first checks that the built `kovan --version` matches `Cargo.toml` and that every destination directory is a real directory, not a link. It accepts identical existing files and can complete one that an interrupted copy left behind. It refuses any other different file, so choose a fresh prefix for a new version. It never edits your shell startup files.

If anything fails here, see [Build and install problems](troubleshooting.md#build-and-install-problems).

## 2. Try the offline demo

The demo starts three example "agents" on a dedicated tmux server named `kovan-demo`. Nothing in it talks to a model.

```sh
kovan demo
```

1. You land in an example pane with a sidebar on the left. The examples run in their own session on their own server. Do not put real work in it. Each example shows a different state: **BLOCKED**, **WORKING** and **DONE**.
2. Press **Enter** in the example to cycle its state. Watch the sidebar badge change.
3. Press **Tab** to jump into the sidebar. Type **/tests** and press **Enter** to focus the matching example.
4. In the sidebar, press **Tab** to return to the previous pane.
5. From a second terminal, read the same inbox without touching focus:

   ```sh
   kovan -L kovan-demo -t demo inbox
   ```

6. Press **q** inside an example to close the demonstration. In the sidebar, **q** closes only that sidebar.

All keys are listed in [Keyboard reference](keyboard.md).

## 3. Open your first agent pane

Start a managed workspace. It lives on its own tmux server named `kovan`, so it cannot disturb any tmux you already run.

```sh
kovan start studio
```

You get a session named `studio` with a sidebar on the left and a shell on the right. The status bar reminds you that **Ctrl-b d** detaches. If the sidebar is closed, it also names `kovan open`, the command that brings it back. Run `kovan start studio` again at any time to come back.

The short way: type `kovan` in a terminal and press **N**. It asks for the agent, the folder and the task, and shows you a preview before anything starts.

Or start your agent CLI in the shell, exactly as you normally would:

```sh
claude
```

- `claude`: or `codex`, `gemini`, `opencode` and others

Within a few seconds the sidebar row changes from **SHELL** to the agent's state, for example **IDLE** or **WORKING**. KOVAN recognizes 22 agent CLIs from their process and screen. If yours sits behind a wrapper and stays **SHELL**, label the pane yourself before launching it:

```sh
tmux set-option -p @kovan-agent codex
tmux set-option -p @kovan-name reviewer
```

In a session of `kovan start`, `tmux` can answer `server exited unexpectedly`: the tmux of your system is older there, as on Ubuntu 24.04. Write `~/.local/lib/kovan/tmux` in its place. [Session and target errors](troubleshooting.md#session-and-target-errors)

Add a second agent window with **Ctrl-b c**, then run `kovan open` in it to give that window its own sidebar. Check what KOVAN sees from inside the session:

```sh
kovan list
kovan next
```

- `kovan list`: JSON: id, name, window, agent, state, detail, active, task, lane
- `kovan next`: focus the next BLOCKED pane, then a DONE one

## 4. Make your first handoff

A handoff proposes that one pane's task moves to another pane. Nothing is typed into either pane. The destination receives only a task title, and only after you accept.

Use the pane IDs from `kovan list`. Below, `%1` is the source and `%2` is an idle destination with no task.

```sh
kovan task %1 "Fix checkout rounding"
kovan handoff %1 %2 --note "Compare the cart and receipt totals" --stage verify
kovan inbox
kovan accept ID
kovan board --print
kovan history ID
```

- `kovan inbox`: shows a PENDING row with the handoff ID
- `kovan accept ID`: replace ID with the printed handoff ID
- `kovan board --print`: %2 now carries the task title
- `kovan history ID`: the record survives a tmux restart

After acceptance, go to the destination pane and give the agent its instructions yourself. Acceptance does not send a message and does not certify that work is done. The full cycle, including waiting, review and recovery, is in [Workflows](workflows.md).

## 5. Keep everything in one rail

> [!IMPORTANT]
> **Shared tmux server?** Use `kovan desk` to monitor without attaching a client. Older builds affected by [#17](https://github.com/umitkacar/kovan-z/issues/17) need `kovan -S /absolute/socket desk --groups teams.toml --monitor` with your own paths.

When you have several sessions, the desk keeps one navigation rail on the left and a live view of the selected pane on the right. Run it from a regular terminal outside tmux, at least 60 columns wide:

```sh
kovan -L kovan desk
kovan -L kovan desk --interactive
```

- `kovan -L kovan desk`: monitor without attaching
- `kovan -L kovan desk --interactive`: your own server: type on the right

Press **F9** to focus the rail, select any pane and press **Enter**. Press **F10** to return to the terminal. Press **q** in the rail to close the desk. Your sessions keep running.

The default desk lists panes without adding a tmux client. Use `--interactive` only when you want a terminal alongside the list on your personal server.

### Pick a real workspace

| You want | Command | What owns your input |
| --- | --- | --- |
| Inspect before opening | `kovan home`, then **p** | Read-only preview |
| Open an existing pane | Select a pane in Home, then **Enter** | Home opens a monitor for shared servers at any width. The `kovan` and `kovan-demo` servers open directly for typing unless an activity feed manages their socket. |
| Keep a list beside an existing workspace | `kovan -L default -t studio desk` | Read-only by default. Use `desk --interactive` for a personal server. **F9** selects the rail and **F10** returns |
| Start a managed shell | `kovan start studio` | A session named studio on the kovan socket |
| Add a sidebar to the current window | `kovan open` inside that tmux window | Your existing pane keeps focus |

The interactive desk requires at least 60 columns. Give it a wider window if the list disappears. In GNOME Terminal, **Ctrl + plus**, **Ctrl + minus** and **Ctrl + 0** resize or reset the text. **Ctrl-b z** is tmux pane zoom. When attached through the default tmux binding, **Ctrl-b d** detaches without stopping the source session.

## Where to go next

| I want to… | Read |
| --- | --- |
| Run several agents and pass work between them | [Workflows](workflows.md) |
| Learn the desk, groups and states | [The desk](desk.md) |
| See every key on every screen | [Keyboard reference](keyboard.md) |
| Route tasks to eligible workers with receipts | [Flow](flow.md) |
| Connect other machines over SSH | [Machine desk](machines.md) |
| Script status checks | [CLI and JSON reference](cli.md) |
| Fix a problem | [Troubleshooting](troubleshooting.md) |
