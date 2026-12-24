[KOVAN](../README.md) / [Türkçe](tr/from-zero.md)

# From zero

You have a Mac or an Ubuntu computer and have never built a program. In about a quarter of an hour your first agent works in KOVAN. Copy each line into the terminal, press Enter, and compare with what should appear.

Nothing here needs an account or a key, except the agent itself in step 5.

## Let your agent do it

Claude Code or Codex is on the computer already? Paste this:

```text
Install KOVAN on this computer for me. First read
https://raw.githubusercontent.com/umitkacar/kovan-z/main/docs/from-zero.md
and follow it for my system, macOS or Ubuntu.

- Show me each command, and what it changes, before you run it.
- Read install.sh before you run it, and tell me in two sentences
  what it does.
- Look at what is there already and install only what is missing.
- I run everything with sudo and the Homebrew installer myself:
  give me the command, then wait.
- Leave an existing kovan as it is, and stop no tmux server.
- Add the PATH line only when it is not there yet.
- In your own shell call kovan by the full path that the installer
  printed behind "Verified installation".
- Run the installer with a short TMPDIR: curl ... | TMPDIR=/tmp sh
- Switch no protection off: no permission mode, no firewall, no
  keychain, no check of the installer. If a step seems to need that,
  stop and tell me.
- When a step fails, stop and show me the message.
- At the end run "doctor --smoke" with that path, show me the result,
  tell me how I open my first session, and how I take it all off again.
```

The steps below are the same ones, by hand.

## 1. Open a terminal

- **Mac:** press <kbd>Command</kbd> + <kbd>Space</kbd>, type `Terminal`, press <kbd>Enter</kbd>.
- **Ubuntu:** press <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>T</kbd>.

## 2. Install the tools, once

KOVAN is built on your computer. That takes a few tools.

**Mac.** The tools come with [Homebrew](https://brew.sh). `brew --version` says whether you have it. If not, take the line from [brew.sh](https://brew.sh). It asks for your password, installs Apple's command line tools as well, and names two lines under **Next steps**: run those, too. Then:

```sh
brew install rust pkgconf bison libevent
```

Had Homebrew been there for a while? Then `brew install` also upgrades those of the four that you have, and everything that depends on them; that can take long and change other programs. To avoid it, name only the ones that `brew list --versions rust pkgconf bison libevent` does not show.

**Ubuntu 24.04.** The first line asks for your password. When the second asks `Do you want to continue? [Y/n]`, press <kbd>Enter</kbd>. The third is the [Rust installer](https://rustup.rs): press <kbd>Enter</kbd> when it asks. The Rust of Ubuntu itself is too old.

```sh
sudo apt update
sudo apt install curl git build-essential pkg-config bison libevent-dev libncurses-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## 3. Install KOVAN

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
```

You can [read the script](../install.sh) first. It checks the tools, takes one fixed state of the source, compares its checksum, builds for two to five minutes and tests the result. At the end stands:

```text
Verified installation: /Users/you/.local/bin/kovan
```

On Ubuntu the path begins with `/home/`. When a tool is missing, it says which one and installs nothing.

## 4. Tell the terminal where it is

The installer changes no settings of yours, so the terminal does not know the command yet. Once:

**Mac**

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

**Ubuntu**

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
```

Is the path behind **Verified installation** another one? Then write its folder in place of `$HOME/.local/bin`.

Close the terminal and open a new one. Now:

```sh
kovan --version
kovan demo
```

The first line answers `kovan 0.9.0-alpha.8`. The second opens a sample with three terminals, without an account and without the net. Leave it with <kbd>Ctrl</kbd> + <kbd>b</kbd>, then <kbd>d</kbd>.

## 5. Your first agent

Go into the folder of a project and start. The first line makes an empty one, if you have none yet:

```sh
mkdir -p ~/my-project
cd ~/my-project
kovan start
```

KOVAN opens with its sidebar. Type `claude` or `codex` in the large part, as you always do. Do you not have one yet? [Claude Code](https://code.claude.com/docs/en/setup) and [Codex](https://github.com/openai/codex) say how they are installed.

The agent appears in the sidebar: working, done, or needs you.

- **Leave it running:** <kbd>Ctrl</kbd> + <kbd>b</kbd>, then <kbd>d</kbd>. The agent goes on.
- **Come back:** `kovan start` again.
- **One more terminal:** <kbd>Ctrl</kbd> + <kbd>b</kbd>, then <kbd>c</kbd>.

## 6. On your phone

[Hive-Z](https://github.com/umitkacar/kovan-z-app) shows the same agents on an iPhone. Its [start page](https://github.com/umitkacar/kovan-z-app/blob/main/docs/start.md) goes on where this one ends.

## Take it off again

[Remove KOVAN](install.md#remove-kovan) says what to close first and which files belong to it. Then open `~/.zshrc` (Ubuntu: `~/.bashrc`) and take out the line from step 4. Rust and the other tools can stay; KOVAN does not need them to run.

## When something is in the way

| You read | Do this |
| --- | --- |
| `command not found: kovan` | Step 4, then a **new** terminal window. |
| `command not found: brew` | The two lines under **Next steps** of Homebrew are missing. Run its installer again: it prints them at the end. |
| `Missing cargo` or another tool | Step 2, then step 3 again. |
| `Rust 1.89 or newer is required` | Mac: `brew upgrade rust`. Ubuntu: `rustup update`. |
| `Keeping the existing installation` | You had a KOVAN before and it stays. The new one is at the path that stands at the end. |

`kovan doctor` looks at everything else. More: [Troubleshooting](troubleshooting.md) · [A longer first tour](getting-started.md) · [Other ways to install](install.md)
