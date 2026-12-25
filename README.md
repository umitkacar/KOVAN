<p align="center">
  <img src="docs/media/logo.png" width="120" alt="The logo: a golden honeycomb cell with the letter K, and a worker bee">
</p>
<h1 align="center">Kovan-Z</h1>
<p align="center">
  <strong>English</strong> · <a href="README.tr.md">Türkçe</a> · <a href="https://github.com/umitkacar/kovan-z-app">iPhone app</a><br>
  <sub>Kovan-Z is the project. The program is KOVAN, and its command is <code>kovan</code>.</sub>
</p>

<p align="center">
  <img src="docs/media/hive-en.gif" width="100%" alt="Kovan-Z: one terminal for your coding agents. A hive with its queen; four worker bees fly between the comb and the flowers, and one of them dances.">
</p>

<p align="center">
  <strong>Keep Claude Code, Codex and your shells in one tmux workspace.</strong><br>
  Find the pane waiting for you, answer it and follow the task through review.
</p>

<p align="center">
  <a href="#quick-start"><picture><source media="(max-width: 650px)" srcset="docs/media/install-compact.svg"><img src="docs/media/install.svg" width="31%" alt="Install KOVAN"></picture></a>
  <a href="docs/media/kovan-tour.mp4"><picture><source media="(max-width: 650px)" srcset="docs/media/watch-compact.svg"><img src="docs/media/watch.svg" width="31%" alt="Watch the 31-second demo"></picture></a>
  <a href="docs/getting-started.md"><picture><source media="(max-width: 650px)" srcset="docs/media/guide-compact.svg"><img src="docs/media/guide.svg" width="31%" alt="Read the getting started guide"></picture></a>
</p>

<p align="center">
  <a href="CHANGELOG.md">0.9 alpha</a> &nbsp;·&nbsp;
  <a href="docs/install.md">Ubuntu &amp; macOS</a> &nbsp;·&nbsp;
  <a href="src/detect/manifests">22 agent profiles</a> &nbsp;·&nbsp;
  <a href="LICENSE">Apache 2.0</a> &nbsp;·&nbsp;
  <a href="#compare-workspaces">Compare</a> &nbsp;·&nbsp;
  <a href="#documentation">Docs</a>
</p>

<p align="center">
  <img src="docs/media/mac-workspace-en.png" width="100%" alt="KOVAN in a Terminal window on macOS. The sidebar lists six agents: one waits for approval, two work, one is unread. Beside it Claude Code asks whether it may commit its change.">
</p>
<p align="center"><sub>A real window on macOS: Claude Code in a sample project, with sample answers.</sub></p>

<p align="center">
  <img src="docs/media/linux-workspace-en.png" width="100%" alt="KOVAN in a GNOME Terminal window on Ubuntu. The sidebar lists seven agents: one waits for approval, one asks a question, two work, three are done and unread. Beside it Claude Code asks whether it may commit its change, and Codex has repaired a test.">
</p>
<p align="center"><sub>A real window on Ubuntu: Claude Code and Codex in a sample project, with sample answers.</sub></p>

<p align="center">
  <img src="docs/media/mac-board-en.png" width="100%" alt="The task board with six tasks in four lanes: to do, doing, review and done">
</p>

[![Offline terminal demo. The design agent pauses for a decision. Search for api, switch to the tests and inspect the board.](docs/media/sidebar.gif)](docs/media/kovan-tour.mp4)

<p align="center">
  <a href="docs/media/cover.png">Still frame</a> ·
  <a href="docs/examples.md">Transcript</a> ·
  <a href="docs/media/kovan-en.vtt">English captions</a> ·
  <a href="docs/media/kovan-tr.vtt">Türkçe altyazı</a>
</p>

## Quick start

**New to this?** [From zero](docs/from-zero.md) takes you there line by line, on a Mac or on Ubuntu. It also has a text that you can give to Claude Code or Codex, and they install it.

On macOS, see the [optional native iTerm2 preview](docs/iterm2.md#install-with-one-command) for tabs, splits and Toolbelt views.

**Try it without an API key.** The offline demo opens three example terminals on a dedicated tmux server. It uses local sample conversations and never contacts a model provider.

### One-command install on Ubuntu and macOS

Install the [build tools](docs/install.md#install-from-source) once, including Rust 1.89+ and Cargo. Run this in a regular terminal outside tmux.

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
```

The [installer](install.sh) checks prerequisites before downloading the pinned
**0.9.0-alpha.9** source, verifies SHA-256, builds KOVAN and tmux, and runs `doctor --smoke`.
Use the **Verified installation** path it prints. If an older installation
occupies the default location, the new build goes alongside it and your
existing command stays unchanged.

It changes no shell settings. Say once where the command is, open a new terminal, and start:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

On Ubuntu write `~/.bashrc` in place of `~/.zshrc`.

```sh
kovan demo
cd ~/my-project && kovan start
```

- `kovan demo`: a sample, without an account
- `cd ~/my-project && kovan start`: your own project; type `claude` or `codex` in it

**Something in the way?** [Build and install problems](docs/troubleshooting.md#build-and-install-problems) · An agent that installs KOVAN for you finds its steps in [AGENTS.md](AGENTS.md#install-kovan).

To build the current checkout instead, use a separate installation directory.

```sh
git clone --depth 1 https://github.com/umitkacar/kovan-z.git
cd kovan-z
prefix="$HOME/.local/kovan-alpha10"
bash Install.command "$prefix"
export PATH="$prefix/bin:$PATH"
kovan --version
kovan doctor
kovan demo
```

**Try this in the demo** · Press <kbd>Tab</kbd>, type `/api` and press <kbd>Enter</kbd>. The terminal switches to the test run. Press <kbd>Enter</kbd> again to see the sample result. Use <kbd>Ctrl</kbd> + <kbd>b</kbd>, then <kbd>d</kbd> to detach.

<details>
<summary><b>Already using tmux? Start with your own sessions</b></summary>

- **Observe a shared server** with `kovan desk` from outside tmux. No client attaches to the source. The monitor leaves its window sizes and keyboard focus alone.
- **Add a sidebar** to your current tmux window with `kovan open`. Other clients sharing the same session can see changes in window selection.
- **Type on your own server** with `kovan desk --interactive`. Press <kbd>F9</kbd> for the list and <kbd>F10</kbd> for the terminal. Managed sockets refuse interactive access.

[Desk setup](docs/desk.md) · [Keyboard reference](docs/keyboard.md) · [Troubleshooting](docs/troubleshooting.md)

</details>

<details>
<summary><b>Install options, package status and the offline tour</b></summary>

**Platform status** · Ubuntu 24.04 x86-64 and Apple Silicon with macOS 26 have passed installation checks. The ready-made Mac package is signed, notarized by Apple and built for macOS 14 or newer; it was tried on 26 only. The Mac source build uses Homebrew. The browser companion requires Linux and WebKitGTK. There is no native Windows package.

<!-- release-key -->
**Release key** · `SHA256:Dbc3BOto8JBui3lET8jj9AwXvwK+PLCUwjLO1ZLzh+o` · [Check a download](docs/install.md#check-the-signature)
<!-- /release-key -->

**Try a check-up** · Run `kovan check-up --smoke` to exercise a private terminal without touching your sessions. Use `kovan doctor --json` to share a report without local paths. [Package channels and availability](docs/distribution.md)

The checkout installer builds the Rust client and its matching tmux 3.8a core together. It leaves shell profiles unchanged. Choose a fresh prefix for each version. See [retry behavior](docs/install.md#install-from-source) if a copy was interrupted.

[Archive and Ubuntu package instructions](docs/install.md) · [Check published releases](https://github.com/umitkacar/kovan-z/releases) · [Build instructions](docs/terminal-guide.md#build-both-components)

Open `docs/index.html` from the checkout for the offline presentation, or [export a single HTML file](docs/examples.md#take-the-tour-offline).

</details>

## Know where to look

<p align="center">
  <img src="docs/media/linux-question-en.png" width="100%" alt="An agent asks its own question: what should the search find? In the sidebar it says NEEDS YOU.">
</p>
<p align="center"><sub>An agent that needs a decision says so in the sidebar: NEEDS YOU.</sub></p>

| What you see | What to do |
| --- | --- |
| **BLOCKED** · Design is waiting for a choice | Press `n` in the sidebar to filter for attention. Preview the question with `p` in Home. |
| **WORKING** · API tests are running | Leave the pane running. Use `kovan wait` with a timeout to watch for a change. |
| **DONE** · Release notes are ready | Open the pane, inspect the result and run `kovan review` in the repository to read the diff. |
| **UNKNOWN** · The screen is ambiguous | Check the terminal before assigning work. Flow excludes uncertain workers from automatic placement. |

KOVAN reads the visible terminal and short-lived status reports. A state is a signal to inspect. A reviewer still checks the work. [How detection works](docs/terminal-guide.md#reading-the-badges)

## Inspect agent state offline (v2 preview)

A Codex turn can finish while a delegated task is still running. To see how
KOVAN distinguishes the two, try the [replay example](docs/agent-state-v2.md#basic-engine-and-replay).
The turn reports `done`, the task displays `delegated`, and `task.verified` stays `false`.

Run `kovan observe --catalog` to see which states the preview supports.
To inspect a saved observation, pipe Claude Code or Codex JSON into
`kovan observe --v2 claude` or `kovan observe --v2 codex`.
The existing commands without `--v2` keep their v1 output.

Replay checks the order of events you supply for one attempt. It cannot
establish whether an agent is available now or authorize a new assignment.
If the state is `unknown`, check the terminal before assigning work.

## Start a task in its own workspace

```sh
kovan launch shell "$PWD" "Review the sidebar"
```

Check the program, folder and task. **Press Enter once** to open a fresh session with the task as a label. When you want to give a real agent the initial prompt, use one of these commands with an authenticated CLI:

```sh
kovan launch codex "$PWD" "Find the regression and show the failing test"
kovan launch claude "$PWD" "Review the changes and flag missing tests"
```

Real agents can use credits and act with their existing permissions. Keep secrets out of task text. [Launch behavior and limits](docs/workspace-recovery.md#preview-a-task)

## Follow a task through review

**Did the worker receive the request? Did it actually start?** Flow keeps separate events for each step. Open a thread to read questions, answers, progress and the final evidence.

![Example Flow events, from a recorded assignment through acceptance, start, result and verification.](docs/media/task-flow.svg)

The diagram shows five milestones. Workers and integrations report progress. A different reviewer label records verification. Flow is designed for one trusted OS account.

| Try it | Command |
| --- | --- |
| See a task change hands in a private demo after building, with Bash and jq | `bash examples/first-tour.sh` |
| Follow workers and tasks in a project | `kovan -L kovan flow studio desk` |
| Inspect work waiting for attention in the demo | `kovan -L kovan-demo -t demo inbox` |

[First task walkthrough](docs/flow.md) · [Handoff examples](docs/examples.md) · [CLI and JSON](docs/json-api.md)

## Move between machines, keep your place

Monitor local and SSH sessions in one list with `kovan desk --machines machines.toml`. Only machines you list are queried. Typing requires explicit `input = true` for each personal endpoint. [Configure two machines](docs/machines.md#start-locally)

**Before a restart**, save a checkpoint. Restore it to a fresh session when needed.

```sh
kovan -L kovan start --detach studio
kovan -L kovan -t studio save-workspace before-review
kovan -L kovan recover-workspace before-review recovered
```

A checkpoint restores the saved layout, folders, labels and manual lanes into new shells. It names the panes where Claude Code or Codex ran, with a line to reopen each one yourself. Running processes, conversations and unsaved edits are outside the checkpoint. [Recovery guide](docs/workspace-recovery.md)

<details>
<summary><b>See Home, the task board and the terminal architecture</b></summary>

![Home with grouped local sessions and a preview](docs/home.png)

![Task board showing work in progress, review and done](docs/board.png)

![The interactive rail, private tmux client, detector and local journal](docs/img/architecture.png)

</details>

## Compare workspaces

The **17 December 2026** snapshot covers 19 desktop capabilities. It counts documented features across first-party clients, including optional integrations. A tied score does not establish equal speed, reliability or usability.

| Desktop workspace | Checks met | What to try |
| --- | ---: | --- |
| **KOVAN 0.9** | **19 / 19** | Switch machines without losing the rail. Follow a [task thread](docs/flow.md) from receipt to a recorded review. |
| Orca | 19 / 19 | Coordinate workers and review changes across remote workspaces. |
| T3 Code | 19 / 19 | Delegate within threads and wait for child work to settle. |
| cmux | 18 / 19 | Navigate unread notifications and linked agents. |
| Ruflo | 18 / 19 | Inspect a run in Mission Control or hand a task to another agent. [Check the prerequisites](docs/comparison.md#ruflo--19). |
| Herdr | 16 / 19 | Manage persistent terminals across saved hosts. |
| tmux | 9 / 19 | Split terminals, monitor activity and reconnect. |

[Current evidence and measurements](docs/competition.md) · [Choose your own checks](docs/compare.html) · [Network test](docs/network-test.md)

<details>
<summary>Mobile, the two-computer trial, the illustrated comparison and the full scorecard</summary>

**With mobile included KOVAN meets all 20 checks, as Orca and T3 Code do; Ruflo and cmux meet 19.** An equal score is no lead: the others have an app in a store or a beta, and [ours](https://github.com/umitkacar/kovan-z-app) is built from its source. KOVAN manages terminal sessions across multiple machines in one list. Ruflo offers a paired phone client. We could verify Ruflo’s federation peer controls, but could not confirm a combined multi-host terminal manager. [See the 20 checks](docs/comparison.md#ruflo--19).

The desktop view excludes mobile interaction for every project. The full comparison adds mobile support as a twentieth check. The historical snapshot remains separate. In a Linux trial on two computers with three identically numbered panes, **5 of 5** test markers reached only the intended pane. A remote application endpoint was temporarily unavailable while SSH stayed connected.

The browser requires Linux and WebKitGTK. Pull request inspection requires an authenticated GitHub CLI. [First-run and launch evidence](docs/competition.md) is listed separately.

![Desktop comparison showing the seven workspaces and interactive check filters](docs/desktop-comparison.png)

On the 20-check scale, which adds a mobile client, the same evidence gives KOVAN 20, tmux 9, Herdr 17, Orca 20, cmux 19, T3 Code 20 and Ruflo 19 ([20-check comparison](docs/comparison.md)).

![Scorecard of the ten categories for KOVAN 0.9, tmux, Herdr, Orca, cmux, T3 Code and Ruflo. Full and desktop scores in order: KOVAN 20 and 19, tmux 9 and 9, Herdr 17 and 16, Orca 20 and 19, cmux 19 and 18, T3 Code 20 and 19, Ruflo 19 and 18.](docs/img/comparison-scorecard.png)

</details>

<details>
<summary>Historical 20-check comparison · 14 December 2026</summary>

| Workflow | KOVAN 0.7 | tmux | Herdr | Orca | cmux | T3 Code |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| Terminal splits and navigation | 2 | 1 | 2 | 2 | 2 | 2 |
| Agent activity and approvals | 2 | — | 2 | 2 | 2 | 2 |
| Completion and attention | 2 | — | 2 | 2 | 2 | 2 |
| Named work and groups | 2 | 2 | 2 | 2 | 2 | 2 |
| Task handoff and saved context | 2 | — | 2 | 2 | 1 | 2 |
| Local diff and pull requests | 2 | — | — | 2 | 1 | 2 |
| Structured status and timed waits | 2 | 1 | 2 | 2 | 2 | 1 |
| Remote access and host management | 1 | 1 | 2 | 2 | 2 | 2 |
| Reconnect and restart recovery | 2 | 1 | 2 | 2 | 2 | 2 |
| Browser and mobile control | 1 | — | 1 | 2 | 2 | 2 |
| **Evidence coverage / 20** | **18** | **6** | **17** | **20** | **18** | **19** |

**How to read it** · 14 December 2026 · Two checks per row. **2** means we found evidence for both, **1** for one, **—** for neither in the cited material. Coverage counts documented capabilities, including opt-in features. It does not rank speed or quality. KOVAN refers to the 0.7 baseline. This snapshot predates the two-computer trial. Other columns use pinned documentation and source, plus the current Herdr product page. The cmux column combines desktop and TUI features. Comparisons are separate from [source credits](#sources-and-credits).

[Read the archived evidence](docs/comparison-archive.md) · [Interactive comparison](docs/compare.html) · [Run the test guide](docs/testing.md)

</details>

## Language / Dil

KOVAN speaks international English and Turkish. Set `KOVAN_LANGUAGE=tr` or `KOVAN_LANGUAGE=en`; without it, KOVAN follows `LC_ALL`, `LC_MESSAGES` or `LANG` (a `tr` locale such as `tr_TR.UTF-8` selects Turkish) and uses English otherwise. Every interactive screen is in both languages and shows the same keys in each. Most of what a command prints is still English.

KOVAN uluslararası İngilizce ve Türkçe konuşur. `KOVAN_LANGUAGE=tr` ile Türkçe, `KOVAN_LANGUAGE=en` ile İngilizce seçilir; ayar yoksa sistem dili (`LC_ALL`, `LC_MESSAGES`, `LANG`, ör. `tr_TR.UTF-8`) Türkçeyse Türkçe, değilse İngilizce açılır. Türkçe hızlı başlangıç: [docs/tr/README.md](docs/tr/README.md).

## Documentation

**[The map of KOVAN](docs/wiki/README.md):** sixteen ideas, a short page for each, joined with their commands, settings, source files and tests. The map is checked against the program, so it cannot quietly grow old.

| Start here | Go deeper |
| --- | --- |
| [Install](docs/install.md) · [First session](docs/getting-started.md) | [Examples](docs/examples.md) · [Troubleshooting](docs/troubleshooting.md) |
| [Terminal guide](docs/terminal-guide.md) · [Keyboard](docs/keyboard.md) | [Desk](docs/desk.md) · [SSH and machines](docs/machines.md) |
| [Flow](docs/flow.md) · [Workflows](docs/workflows.md) | [Launch and recovery](docs/workspace-recovery.md) · [Review changes](docs/terminal-guide.md#review-code-and-pull-requests) |
| [CLI reference](docs/cli.md) · [Settings](docs/settings.md) · [JSON](docs/json-api.md) | [Architecture](docs/architecture.md) · [Data handling](SECURITY.md) |
| [Quality review](docs/quality-audit.md) · [Testing](docs/testing.md) | [Master guide](docs/MASTER-GUIDE.md) · [Roadmap](docs/ROADMAP.md) · [Backlog](docs/BACKLOG.md) |

## Sources and credits

KOVAN is an independent project by **Dr. Ümit Kaçar**. The repository includes the following upstream source code. KOVAN’s sidebar, task board, review tools and browser companion are original implementations.

| Project | What KOVAN uses | Upstream terms |
| --- | --- | --- |
| [tmux / tmux](https://github.com/tmux/tmux/tree/f07aba2f99e150d262f28844c2ccd6a8a34fb809) | **Included source.** The 3.8a release snapshot under [vendor/tmux](vendor/tmux) supplies the terminal core. | [ISC and file-level notices](vendor/tmux/COPYING) |
| [herdrdev / herdr](https://github.com/herdrdev/herdr/tree/2ecf19a92fc3a7fff75b6ce3655ef04f4625ec01) | **Adapted source.** Rust detection and manifest evaluation from v0.9.5, plus 22 TOML files, of which KOVAN has changed three. No separate Herdr server is required. | [Apache 2.0](https://github.com/herdrdev/herdr/blob/v0.9.5/LICENSE) |

[NOTICE](NOTICE) records the source revisions and modifications. [Third-party inventory](THIRD_PARTY.md) covers the bundled C files, build helpers and their terms. The repository contains source snapshots without either upstream project's commit history.

<details>
<summary>Rust dependencies and supporting projects</summary>

| Repository | Role |
| --- | --- |
| [crossterm-rs/crossterm](https://github.com/crossterm-rs/crossterm) | Terminal rendering, keyboard, mouse and resize events |
| [unicode-rs/unicode-width](https://github.com/unicode-rs/unicode-width) | Display cell widths |
| [rust-lang/regex](https://github.com/rust-lang/regex) | Detection patterns |
| [serde-rs/serde](https://github.com/serde-rs/serde) · [serde-rs/json](https://github.com/serde-rs/json) | Structured data and JSON |
| [toml-rs/toml](https://github.com/toml-rs/toml) | Manifest parsing |
| [alexcrichton/wait-timeout](https://github.com/alexcrichton/wait-timeout) | Bounded child-process waits |
| [git/git](https://github.com/git/git) · [cli/cli](https://github.com/cli/cli) | Local changes and GitHub pull requests |
| [WebKit/WebKit](https://github.com/WebKit/WebKit) · [GTK](https://gitlab.gnome.org/GNOME/gtk) · [PyGObject](https://gitlab.gnome.org/GNOME/pygobject) | Optional Linux browser window |
| [openssh/openssh-portable](https://github.com/openssh/openssh-portable) | User-initiated remote sessions |

See [Cargo.toml](Cargo.toml) and [Cargo.lock](Cargo.lock) for the direct and transitive dependency versions. Each dependency retains its own license.

</details>

## Contributing

[Open an issue](https://github.com/umitkacar/kovan-z/issues) with the KOVAN version, tmux version, operating system, terminal dimensions and a minimal reproduction. Remove credentials, private paths and conversation content from screenshots. For a change, include a focused test or describe the interactive check you performed.

KOVAN’s original code is distributed under [Apache 2.0](LICENSE). Upstream notices continue to apply to included code. The project is independent of the upstream maintainers.
