# Notes for agents

Two parts: installing KOVAN for a person, and working on this repository. The person's own page is [From zero](docs/from-zero.md); it has a text they can paste to you. This part is the same way, written for you.

## Install KOVAN

You are helping a person install KOVAN on macOS (Apple Silicon) or Ubuntu 24.04 (x86-64). Other systems are not tested: say so before you go on. Every step below runs without questions, except the ones marked **person**. Ask the person for those; never type a password yourself. Run all steps in **one shell session**: a `PATH` you set is lost in a new shell.

Four rules hold for every step:
- **Show each command, and what it changes, before you run it.**
- **Switch no protection off:** no permission mode, no firewall, no keychain, no check of the installer. If a step seems to need that, stop and tell the person.
- **When a step fails, stop** and show the person the message.
- **Leave what is there:** an existing KOVAN, the person's tmux servers and their shell files.

**macOS**

| Step | Who | Done when |
| --- | --- | --- |
| `xcode-select -p` | agent | it prints a folder. If it fails: the **person** runs `xcode-select --install`, clicks Install and waits for "The software was installed"; then check again |
| `command -v brew \|\| ls /opt/homebrew/bin/brew` | agent | one of them prints a path. If neither: the **person** installs [Homebrew](https://brew.sh) (it asks for the password of an administrator account) |
| `eval "$(/opt/homebrew/bin/brew shellenv)"` | agent | `brew --version` answers. A fresh Homebrew is not on PATH yet |
| `rustc --version; ~/.cargo/bin/rustc --version` | agent | One says 1.89 or later: Rust is there, leave it out below. If it came from `~/.cargo/bin`, run `export PATH="$HOME/.cargo/bin:$PATH"`. Older than 1.89: ask the **person**; `rustup update` changes the Rust of all their projects, and `brew upgrade rust` also upgrades what Rust depends on. No Rust at all: install it with rustup as in the Ubuntu table (`--no-modify-path`); that leaves Homebrew alone |
| `brew list --versions pkgconf libevent` | agent | a line for each one that is installed |
| `brew install NAME ...` for the missing ones only | agent | no `Error:` line. Tell the person first which packages you add. Do not name an installed package: `brew install` would upgrade it and all that depends on it (on one Mac rust pulled llvm, sqlite and 16 more). `bison`: macOS has its own, and it is enough |

**Ubuntu 24.04**

| Step | Who | Done when |
| --- | --- | --- |
| `. /etc/os-release && echo "$VERSION_ID"` | agent | `24.04` |
| `sudo apt update && sudo apt install git curl build-essential pkg-config bison libevent-dev libncurses-dev` | **person** | no line starting with `E:` |
| `rustc --version` | agent | 1.89 or later; then skip the next two lines. Ubuntu's own Rust is older |
| `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh -s -- -y --no-modify-path` | agent, after the person said yes | "Rust is installed now". `-y` answers rustup's own question in the person's place: ask them first. `--no-modify-path` leaves their shell files alone |
| `export PATH="$HOME/.cargo/bin:$PATH"` | agent | `rustc --version` says 1.89 or later, in the shell that runs the installer. `--no-modify-path` means the person's own shells do not find `cargo`: tell them |

**Both: install and check**

1. **Download and read.** `d=$(mktemp -d /tmp/kovan-dl.XXXXXX) && curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh -o "$d/install.sh"`. Read it: it names the revision it builds and checks its SHA-256.
2. **Install.** `TMPDIR=/tmp sh "$d/install.sh" > "$d/install.log" 2>&1`. It needs no input and builds for a few minutes; run it in the background if your shell has a time limit, and wait for it to end. A short `TMPDIR` keeps the tmux socket path short. The installer does not mind tmux: its check uses a private tmux server.
3. **Read the end.** `tail -n 6 "$d/install.log"`.
   - `Verified installation: PATH`: done. Set `KOVAN=PATH`. If an older KOVAN was there, PATH is in a new folder, `~/.local/kovan-REVISION/bin/kovan`; the old one stays.
   - `Missing TOOL` or `Rust 1.89 or newer is required`: nothing was installed. Go back to the table, then run step 2 again.
   - Anything else: find the folder it installs to, the line `Keeping the existing installation. Installing alongside it in FOLDER`, or `~/.local` without that line. If neither `FOLDER/bin/kovan` nor `FOLDER/lib/kovan/tmux` exists, nothing was installed: fix the cause the log names and run step 2 again. If it exists, set `KOVAN=FOLDER/bin/kovan` and run `"$KOVAN" doctor --smoke`. A copy that was cut off is finished by `KOVAN_PREFIX=FOLDER TMPDIR=/tmp sh "$d/install.sh"`. Without `KOVAN_PREFIX`, a second run sees the first and installs again into `~/.local/kovan-REVISION`. The messages are in [Build and install problems](docs/troubleshooting.md#build-and-install-problems).
4. **Check.** `"$KOVAN" doctor --json` prints one JSON object. It must have `"ready":true`. Each entry of `checks` has a `status`: `pass`, `info`, `optional` or `fail`. A `fail` entry says in `fix` what to do; a fix that needs `sudo` or a change to a shell file goes to the person. `info` for `path` means `kovan` is not on PATH yet, for `terminal` that you ran it without a terminal.
5. **Hand over.** Tell the person the path and the line for the shell file that their `$SHELL` reads (`~/.zshrc` for zsh, `~/.bashrc` for bash): `export PATH="FOLDER:$PATH"`, where FOLDER is the folder of `$KOVAN`. On Ubuntu a new login adds `~/.local/bin` by itself. Change their shell files only if they ask. `kovan demo` needs a real terminal outside tmux: let them run it. After **Ctrl-b d** the demo keeps running; **q** in each example closes it, or `FOLDER/../lib/kovan/tmux -L kovan-demo kill-server`.

Do not run `sudo` yourself, do not delete an older installation, and do not start KOVAN inside the person's running tmux sessions. To remove KOVAN later, follow [Remove KOVAN](docs/install.md#remove-kovan).

The iPhone app has its own guide: [Hive-Z / Kovan-Z](https://github.com/umitkacar/kovan-z-app/blob/main/docs/start.md).

## Working on this repository

On 2026-12-16, the owner of [umitkacar/kovan-z](https://github.com/umitkacar/kovan-z)
designated **kovan-master** as the sole maintainer responsible for KOVAN.
This covers both the local repository and its GitHub remote. The maintainer
owns triage, implementation, review, tests, documentation, commits, branch
pushes, pull request merges and verification on `main`.

### How to contribute

- Work on a topic branch. Keep unrelated changes intact. Stage only reviewed files.
- Use pull requests for integration. Never force-push or push directly to `main`.
  Check the base and exact head before merging. Verify the resulting tree on GitHub
  and in the local checkout.
- Use the owner's public Git identity for maintainer commits. Keep private host
  information, agent trailers, credentials, transcripts and internal services
  out of public history and examples.
- Run `make check` with the pinned tmux archive and cached Cargo dependencies.
  Run `make check-docs` for documentation changes. A new command, setting, module or test needs a place in `docs/wiki/concepts.json`. Record any
  checks that could not run and the reason.
- Exercise input only on isolated test servers. Default observation must leave
  existing clients, window sizes and input routing alone. Input requires explicit
  opt-in. Treat ambiguous agent state as unavailable for automatic dispatch.
- Keep upstream notices and the tmux patch series reproducible. Separate measured
  results from comparisons based on project documentation.

The maintainer coordinates releases with the owner. Merging source does not
activate a deployment, change access settings or authorize destructive operations
on an operator's machine. This delegation applies only to KOVAN.
