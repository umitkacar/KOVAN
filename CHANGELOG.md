# KOVAN changelog

## 0.9.0-alpha.10 · distribution candidate

- **NOTICE says which of Herdr's rule files KOVAN has changed.** It said that all 22 are unchanged, and three are not: those for Claude Code, Antigravity and Kiro. The sentence was wrong since 18 December. Each of the three says it in its first line now, and a check compares all 22 with Herdr's own.
- **After a crash you wait for your shells and not for the clock.** KOVAN waited two seconds to see whether each shell stays open, before it let go of the checkpoint. It sees now when the shells have reached their prompts, and goes on 0.2 seconds later: 12 windows with 30 panes stood after 0.5 seconds instead of 2.3, on one computer with bash; zsh and fish are seen in the same way. A shell that does not edit its line, such as dash, still gets the two seconds, and so does a startup file that asks for a key.
- **You can delete the folder in which you began KOVAN.** Its server stands in `/` for as long as it runs, so new windows, shells and a recovered layout open where they should. [A window opens in the wrong folder](docs/troubleshooting.md#session-and-target-errors)
- **The desk takes the folder of a pane by its whole name.** **N** starts an agent in that very folder, also when its name ends in a blank.
- **A recovery says of each shell that does not stand in its own folder.** The folder can be gone, closed to you, or have a name that ends in `;` or holds a line break; the line names it and the one that was taken, and `--json` has `folder_gone`. [Recovery](docs/workspace-recovery.md#recover-after-losing-a-server)
- **An agent needs no first task, and its session gets the name that you give.** `kovan launch claude "$PWD" --session shop` opens Claude Code in the session `shop`, and it waits for you. Without a name it is `task-` with a number, as before. The agent gets the PATH of the terminal in which you type, also when the server was begun elsewhere. When it ends at once, `--wait` takes its own pane away and no other window of that session. `--json --started` names the pane as soon as it is there, for a program that shows the terminal while the agent comes up. [Launch](docs/wiki/launch.md)
- **A key takes a quarter of the time.** In a view that shows one agent alone, each key started four tmux clients, and to start a program takes longer than the answer: 16 ms from the key to its letter on the computer where we measured, and 4 now. KOVAN asks the server by itself now. The rules for a key are the same, and one that may have gone out is never sent again. `KOVAN_ASK_BY_PROGRAM=1` brings the old way back. [How KOVAN asks tmux](docs/architecture.md)
- **A reader that stays.** `kovan snapshot --follow` answers one line with one object, for a program that shows states all day long. [Snapshot](docs/json-api.md#snapshot)
- **`kovan review` names new files.** An agent had made ten files, and the page said "No changes.", because Git did not know them yet. Their names stand above the changes now, 200 at most, and never what is in them. [Review](docs/cli.md#review)
- **A crash in the middle of a save loses no layout.** KOVAN wrote the layout first and then whose it was. When the server or the computer ended between the two, nobody could say any more whether that layout may come back, and `kovan start` did not ask. It is the other way round now, and the layout before it keeps its own words until the new one stands.
- **After an update, `kovan start NAME` gives new windows their sidebar.** A session that an older KOVAN had made kept opening bare windows, and so did one whose KOVAN had moved, until it was made anew. The next `kovan start NAME` puts that right now, and leaves a hook of your own as it is. [Settings](docs/settings.md#pane-options)

## 0.9.0-alpha.9 · distribution candidate

- **An agent begins in the folder that you name, or not at all.** Whatever the name of that folder is, and also when the folder goes in the moment of the start: then `--wait` answers `ended`. A folder that you cannot enter is refused before anything starts, and a recovered shell opens in the nearest one above and says so. [Launch](docs/workspace-recovery.md#preview-a-task)
- **The list does not wait for the disk.** Every half minute the sidebar saves the layout, and while it did so its list stood still, for seconds on a busy disk. The save goes on beside the list now, and a new sidebar shows its agents before the first save is done. [Automatic checkpoint](docs/workspace-recovery.md#automatic-checkpoint)
- **The same source gives the same tmux.** Which of two files a checkout had written last decided whether the parser of tmux was made anew. The one that is shipped is taken, always.
- **One oldest macOS for the whole Mac release.** `kovan` was built for macOS 11 and the tmux beside it for macOS 26, the one of the computer that built it. Both are built for macOS 14 now, with libevent from its own source, and a release stops when a part of it needs more. Tried on macOS 26 only.
- **Helpers are work, a shell is not.** A Claude Code agent with "2 background agents" in its last line waits for them, and KOVAN says WAITING. So it does with the hooks installed, also when a shell runs beside the helpers. With a shell or a task alone it says BACKGROUND, as before.
- **One letter means one thing.** In the rail of the desk **n** started an agent, while it shows who needs you in Home and in the sidebar. It does that in the rail, too, and the large **N** starts an agent on every screen. [Desk rail](docs/keyboard.md#desk-rail)
- **A new window has its sidebar.** **Ctrl-b c** opened a bare window, and one had to type `kovan open` in it. A session that `kovan start` or `kovan launch` makes does that by itself now; the keys stay in the new shell. `@kovan-window-sidebar off` ends it. [Settings](docs/settings.md)
- **A busy computer gets more time.** `kovan start`, `launch`, `task` and the others that make something gave up after three seconds with "tmux client timed out". They wait ten, and so do `list` and `inbox` for a person at a terminal. Views, and programs that ask, hear after three as before.
- **A place for your settings.** `kovan settings` shows two switches, `worktrees` and `links`, what counts for each and who decides it. Both start at `forbidden`. You change them at a terminal, the owner of a computer can lock them for everybody, and nothing in a repository can turn them on. This version makes neither worktrees nor links: the switches come first. [Settings](docs/cli.md#settings)
- **The settings have a screen.** **,** in Home opens it, in English and Turkish. It shows who decides about each switch. To forbid takes one key, to allow takes a yes. [Its keys](docs/keyboard.md#settings)
- **A program can ask what was kept.** `kovan kept --json` names the sessions of the last server with their agents, and starts no server; `recover-workspace NAME SESSION --json` brings one back and names each pane by its pin. [For a program](docs/workspace-recovery.md#the-same-question-for-a-program)
- **A second crash right after a recovery loses nothing.** The layout that came back was kept under a passing name for up to 30 seconds, so `kovan start` did not ask about it when the server ended again. It is kept under its own name at once now, and the older checkpoint goes only after that.

## 0.9.0-alpha.8 · distribution candidate

- **The settings of ssh come from outside the repository, too.** `KOVAN_SSH_CONFIG` names a file outside, and `SSH_ASKPASS` a program outside. A link in the repository counts as inside, wherever it leads. [Where programs come from](SECURITY.md#where-programs-come-from)
- **The iTerm2 front end takes the same ssh.** It asks KOVAN which one that is, so the rule stands in one place. A kovan that it finds by PATH lies outside of the present folder as well; the one recorded at the installation still comes first.
- **`kovan review` shows a submodule by the commit that is recorded for it**, and starts no git in there. For the changes inside, run it in the submodule. It lets git fetch nothing: when an object is missing, it says so.
- **A resting Codex in a narrow pane is idle.** When it has warnings of its own to show, Codex leaves out the hint for its shortcuts there, for example in a window of 80 columns beside the sidebar. KOVAN read such a pane as unknown, so nothing was said when Codex had finished.
- **A wrong command says what was wrong.** `kovan lunch` answered with 58 lines of help, and the word that was wrong was not among them. Now KOVAN names it, asks whether you meant `launch`, and shows only the lines of a command that was written wrongly.
- **The keys of the desk.** `?` in the rail shows the keys that work there. Among them is one that stood nowhere: **n** starts an agent beside the selected pane. [Desk rail](docs/keyboard.md#desk-rail)
- **The way into the sidebar stands on the screen.** The last line of a session names `Ctrl-b ←`. A session that runs already gets the line with the next `kovan start NAME`.
- **One word for one thing.** A plain shell is SHELL on the task board, too, where it read UNKNOWN, and one pane is no longer "1 panes".
- **Start an agent from the first screen.** `kovan` offered a shell, SSH and a demo, and no agent. **N** asks which agent, in which folder and with which task, and then shows the preview that `kovan launch` has. Nothing starts before Enter there. [Home](docs/keyboard.md#home)
- **A launched agent sits in KOVAN, too.** The session that `kovan launch` and **N** make had the bare green row of tmux. It has the last row and the colours of `kovan start`.
- **iTerm2: a click on a pane works, and so do the notifications.** The panels that start with iTerm2 did not know the window that `kovan-iterm2 start` opens. They find every session of their server now. [iTerm2](docs/iterm2.md)
- **iTerm2: one thing no longer silences the rest.** A failed turn, a draft in a composer or a half-made handoff ended all notifications, and what waited before a window was attached was never announced. A draft is not announced: it is your own typing.
- **iTerm2: no page is a dead end.** Inbox, Flow and Desk have **Refresh**, a page that could not be loaded has a way on, and the panels come back when `kovan-iterm2 desk` ends. `kovan-iterm2 open` a second time shows the workspace.
- **iTerm2: `kovan-iterm2 --kovan PATH doctor` looks at that KOVAN**, and an option that a command cannot use is refused. A KOVAN that is slow gives a sentence and no traceback.

## 0.9.0-alpha.7 · distribution candidate

- **A new agent begins with a session of its own.** Claude Code and Codex give names of their session to the programs that they start. KOVAN takes these out of its own environment, and out of a tmux server right before it opens a pane there. Your settings stay. `kovan doctor` says a name of that kind that it does not know yet. [What is taken away](SECURITY.md#the-session-of-an-agent)
- **A map of KOVAN.** Sixteen ideas in English and Turkish, one short page each, joined with their commands, settings, source files and tests. `make check-docs` holds it against the program. A [page of all settings](docs/settings.md), and `llms.txt` for agents that read. [The map](docs/wiki/README.md)
- **A dialog that KOVAN does not know is never idle.** Claude Code 2.1.356 asks by itself how full a talk may get, and its last row says "esc to close". KOVAN went by the title of the window, which stays that of an agent at rest: somebody was asked and nobody was told. Such a question reads NEEDS YOU now, whatever it calls its Esc key, and `kovan question` prints it. For Claude Code, as for Codex before, a title alone no longer means idle: without an empty prompt on the screen the state is unknown.
- **`kovan launch` from a pane.** An agent or a script that sits in tmux itself got the whole help for an answer, although `--yes --wait` is made for it. It starts now, and without the two you read in one sentence what is missing.
- **After a crash, one command.** `kovan start` offers the layout that was kept, and Enter brings it back under its own name. Before, it opened an empty session and named the kept layout when you left. [After a crash](docs/workspace-recovery.md#after-a-crash)
- **`kovan review` takes git and gh from outside the repository.** Programs of these names that lie inside the repository at which you look are passed over, and KOVAN says so when there is no other.
- **ssh comes from there, too**, for every machine and for `kovan remote`, and so do python3 of `kovan browse` and mesh-list.

## 0.9.0-alpha.6 · distribution candidate

- **Who sat where, after a crash.** `recover-workspace` names each pane where Claude Code or Codex ran, with the line that gets the last conversation of that folder back. It starts nothing and types nothing. [The offer](docs/workspace-recovery.md#get-an-agent-back)
- **A layout that is not saved says so.** When the automatic checkpoint fails (a full disk, more than 64 windows), the last row of the sidebar reads **Not saved**, and `kovan -L SERVER checkpoints` names the reason for each session. Before, it was silent.
- **Your own shell after a recovery.** `recover-workspace` opened `/bin/sh` in every pane. It opens your shell now, as `kovan start` does.
- **Which grant file is missing.** Whoever installed KOVAN beside another copy read "endpoint unavailable or request refused", because `machine-operator.toml` had stayed with the older one. The installer now names the files that stay behind, and `kovan snapshot --operator`, `kovan desk --operator` and the list of `kovan machines` name the one that is missing. A view that is opened from another computer hears no more than before. [Desk messages](docs/troubleshooting.md#the-desk-does-not-start)
- **A busy computer no longer ends your view.** tmux gives an answer 100 ms, leaves the rest of it empty and says nothing. On a computer under a heavy load KOVAN took that for a pane that had gone, or ended a view with "unexpected answer about the pane", also in the middle of a paste. A mark at the end of each answer shows now whether it is whole, and a cut one is read again. When none is whole, KOVAN says so and does not guess. Only questions are repeated, never anything that types or opens. `kovan wait` and `kovan preview` no longer say on such a computer that a pane is not there while it is.
- **Open a pull request from what you have read.** `kovan review --open` shows GitHub's own difference and opens the request after a typed `yes`. [How it asks](docs/cli.md#open-a-pull-request)
- **Comments reach the agent that opened the request.** The agent runs `kovan review --pr N --comments --wait` in the background. That ends when somebody who may write there has written something, and nothing is typed into its pane. [Comments](docs/cli.md#comments-for-the-agent-that-opened-it)
- **Has it begun?** `kovan launch AGENT DIR TASK --wait` says whether the new agent has begun, needs you or has ended, with an exit code for each. `--yes` starts it from a script and stops when another agent works in the folder. [The five answers](docs/workspace-recovery.md#know-whether-the-agent-has-begun)
- **`kovan review` speaks Turkish, too.** Its screen, its page of keys and everything around the question of `--open`. What goes into a file or to another program stays as it was.
- **The first screen speaks Turkish, too.** With `KOVAN_LANGUAGE=tr` or a Turkish system, Home, the preview before an agent starts, the view of a Flow project and the demo show Turkish words. Home finds a state by the word on the screen in both languages (`çalışıyor`, `needs you`), as the sidebar does, and by its code. English screens are as they were.
- **F9 and F10 stay on their side.** In `kovan desk --interactive` a second F9 went from the rail to the terminal, and F10 went from the terminal to the rail, so keys meant for the rail could be typed into an agent. In a trial with random presses that was 10 of 40 letters, and 0 now.
- **One removed folder no longer holds up a workspace.** It stopped the automatic checkpoint of the whole session without a word, and recovery refused everything. Now the others are saved and come back; a pane whose folder is gone opens in the nearest one above, and recovery names it. An odd window name, task or lane set through tmux stops nothing either.
- **The same package twice.** A package holds the time of its commit and not that of the build. Whoever builds the same commit with the same tools can compare one number with that of the published file.
- **Flow: a step whose reply was lost says so.** `seen`, `accept`, `decline`, `started`, `cancel` or `stopped` sent again by the same actor reads "this step is recorded already; look with show", also from another computer. Before, it read like a step that is not allowed. [Lost response](docs/flow.md#see-who-waits-for-whom)
- **What does this agent ask?** `kovan question PIN` prints the question on the screen of Claude Code or Codex: its heading, the command, the choices. It reads only, every row is as it stands there, and it says when something is missing. [Fields](docs/json-api.md#question)
- **A question is not hidden by its own words.** A row inside a dialog of Claude Code that looks like a running turn made KOVAN say WORKING while the dialog waited. It reads NEEDS YOU now.
- **Three questions of Claude Code are no longer overlooked.** A question where several answers can be taken, a new MCP server at the start, and a choice in a pane of 40 columns read NEEDS YOU. Before, KOVAN showed them as unknown or as standby.
- **Hooks work on macOS, too.** `kovan hook` finds its agent there and records its events, `kovan timeline` shows them, and `snapshot` counts the programs of an open tool and their processor time. Before, nothing was recorded on a Mac.
- **An agent behind a shell is seen on macOS, too.** A window opened with `sh -c 'claude; …'` was a plain terminal there. The rules are those of Linux: one agent, in the same foreground job.
- **One agent in one terminal, on macOS, too.** `machine-join PIN --interactive --own-window` opens there with every flag and ends when its agent ends. `kovan snapshot` names the agent process on macOS, and `snapshot --views` lists the open views. `kovan timeline` still needs Linux and says so.
- **The machine desk opens the next terminal after a slow moment.** When the desk's own tmux answered later than three seconds, an opened terminal counted as a failure: the search stayed open, what you typed next was added to it, and further terminals could be refused as "view changed".
- **A list that fits its window again.** When a window changed its size in the moment of a key, the list of a desk or the sidebar kept the old size: rows were cut and the first one could be gone, until the next change of size.
- **A server that does not answer stays in Home.** Its panes keep their rows and read STALE until it answers again. Before, all of them left the list without a word, as if they had ended. Whoever opens Home only then reads that a workspace could not be read. Enter on such a row says that the server does not answer, and Home stays; Enter once more tries all the same, since the server can be only slow; before the first reading is there, Home says that it loads and not that there are no sessions. The panes of a server that has ended leave the list, as before.
- **A desk beside a server that does not answer stays usable.** In `kovan desk --interactive` the rail keeps its rows and reads STALE, and `q` ends the desk. Before, the list gave way to an error, and `q` closed the rail alone: the terminal that did not answer filled the window. When a server does not answer, the rail says so in both languages.
- **A desk opens while another session begins.** Without a session name, `kovan desk` could end at once with "Pane moved or closed", although nothing had moved.
- **Home in a narrow window names each pane.** In 40 columns the list showed the workspace and the program, and the name of the pane was cut away. Now the program makes room, and a long workspace is shortened first.
- **An arrow key stays an arrow key under load.** When the computer came back late, the live view could take an arrow for Escape, which stops an agent, and two letters, although the rest of the key lay there already.
- **Open another machine after one has gone.** When the server behind the open terminal of `kovan desk --machines` ended, Enter on any other row did nothing until the desk was opened anew.
- **Several routes to one computer.** The machine guide shows one line of SSH configuration with which SSH refuses an alias that leads to another computer. [Routes](docs/machines.md#prefer-ethernet-then-wi-fi-then-tailscale)

- **How to update.** After the one command, `kovan` still starts the version that was there before. [The page](docs/install.md#update-from-an-older-version) says how to change over with your sessions open, how to go back, and what to do when the Ubuntu package is there as well.
- **Without colours, and without a mouse.** `NO_COLOR=1 kovan open` reaches a sidebar on a server that is already running. [The keys](docs/keyboard.md#without-a-mouse) now include the way into the sidebar.
- **iTerm2 says when a layout is not saved.** The Sidebar view names the session and the reason. Until now only the sidebar in a terminal did.

## 0.9.0-alpha.5 · desktop candidate (unreleased)

- **A clearer view of each agent.** Claude background shell counts can remain visible through goal, recap, feedback and clear-hint rows. Codex summaries and queued input have separate checks. A question that needs an answer keeps its waiting signal when a permission event follows.
- **Opt-in provider events.** `kovan hook` records bounded facts from Claude Code and Codex. `kovan snapshot` combines them with the screen and returns their sources and times. No hooks are enabled by installation. See [live events](docs/live-events.md).
- **Terminal identity.** [Snapshots](docs/json-api.md#snapshot) report pane and process lifetimes, synchronization and evidence age. Display labels, client bindings, launch correlations and operator scope are explicit options. Linux can provide an application-specific host hint. None of these observations authorizes input.
- **One agent in one terminal, as it really looks.** `machine-join PIN --interactive --own-window` shows colours, attributes and the cursor of the pane, and answers a key at once: on one Linux machine a letter came back after 30 ms (median). It also opens beside KOVAN's own sidebar. Linux only: where KOVAN cannot identify the process, as on macOS, this view refuses input. [Independent keyboard view](docs/cli.md#independent-keyboard-view)
- **The rest of a paste does not run in your shell.** When this view ends in the middle of a large paste, KOVAN throws away what the terminal still sends. If it cannot prove that nothing is on its way, it asks for four digits before it hands the terminal back. Without them it leaves after 30 quiet seconds, and what comes later reaches the shell. Typing quickly, or a letter and Enter in one read, does not count as a paste and does not end the view.
- **Look back without moving anybody.** In a view of its own, Shift+Page Up scrolls back for this view alone. The first key only returns to the present and is not sent; Ctrl-C and a paste are sent. The view stays in the past until you press a key, also when the program clears its screen meanwhile.
- **A view of its own for a shell.** `machine-join PIN --interactive --own-window --follow-pane` stays with the pane while programs come and go. Do not use it for an agent: when the agent ends, the shell behind it would run what was typed for it. A shared join is refused where tmux would move it to another session.
- **A view that fits.** With `--fit` the pane gets the size of your terminal while nobody else looks at it. A narrow view follows the cursor to the side.
- **A view that nobody sees rests.** With `--sight` the program around the view says when it is hidden. Ten views of working agents took 30 percent of one processor core, and 4 percent with nine of them hidden (one Linux machine). A view of a quiet pane rests while you look at it, too, with or without `--fit`: it takes about 1 percent.
- **Know when the picture is the present one.** With `--sight --present` the view says so each time it is shown again, so that a window can hold the keys of a view on another computer until then. A program that waits for this needs a [limit of time](docs/cli.md#independent-keyboard-view).
- **A lighter reading.** `kovan snapshot` asks tmux for all screens in one request. On a server with 31 panes that is 5 programs and 72 ms for one reading (median, one Linux machine), instead of 27 programs with a request for each screen.
- **What did this agent do in the last hour?** `kovan timeline PIN` prints the states of one agent with start and end. It needs the opt-in hooks; what nobody recorded is shown as `unknown`. [Live events](docs/live-events.md#what-the-agent-did-until-now)
- **Is it stuck?** With hooks, `kovan snapshot` reports each open tool, since when it is open, and on Linux how many processes run for it and their processor time. `printed_ms` gives the pane's last output, also without hooks. KOVAN reports the facts and gives no verdict. [What each fact can show](docs/live-events.md#is-it-stuck)
- **APPROVAL means a permission.** Every other open question reads NEEDS YOU (in Turkish SİZİ BEKLİYOR). State codes, filters and exit codes stay the same.
- **A failed turn is no draft.** After a provider error, Claude Code's retry hint is recognized and reported as `last_turn_failed`. The inbox lists it as `turn failed`.
- **Servers of the system's tmux.** KOVAN reads agents on a server that tmux 3.4 or 3.5 started, such as the one in Ubuntu 24.04. To open an agent there you need tmux 3.7 or newer, or KOVAN's own server: `kovan start`. The message says so.
- **Flow: who waits for whom.** `status` and the plain desk list the open steps, the oldest first. [See who waits for whom](docs/flow.md#see-who-waits-for-whom)
- **Flow: a review names its version.** Give `--subject` with a result and with its verification, for example the full commit. A review of another version is refused. A review without a version still counts and reads REVIEWED. [Say for which version](docs/flow.md#say-for-which-version)
- **Replay.** `kovan observe --replay` can say that the work or its base changed after a test or a review. Traces without the new words give the same output as before.
- **Fixed.** Desk and journal locks are released when their owner closes, also when a child process still holds the file. `kovan doctor --smoke` uses a shorter socket path and explains the limit.
- **Task tracking and display.** The Turkish interface distinguishes an idle agent from one waiting for helpers. [Flow](docs/flow.md) alerts the origin once per overdue offer on a scheduler tick. Pane reports distinguish waiting and paused, and waits preserve their deadline across temporary read timeouts.
- **Recovery.** Disable automatic saves with `KOVAN_CHECKPOINTS=off`. Preview old layouts with `kovan checkpoints --clean`. Check [the recovery limits](docs/workspace-recovery.md) before removing any files.
- **Signed releases.** From this release on the owner signs the list of files. The `install.sh` of a release has the public key inside and refuses a missing or wrong signature before it installs anything. An installer made without the key says that the release is not signed. The fingerprint of the key is in the [README](README.md). The source installer below checks the SHA-256 of its pinned source instead. [Check a download](docs/install.md#check-the-signature)
- **Installation.** Build this candidate from the checkout with `bash Install.command`. The network bootstrap verifies the [pinned source archive](https://github.com/umitkacar/kovan-z/commit/92dc609616e687a998999e6f64656521a0976774) before building. [Installation and removal](docs/install.md) cover both the workspace and demo servers.

### Before you update

- Scripts that read the word APPROVAL from the screen should read the state code instead.
- `flow ... verify` needs the same `--subject` when the result had one.
- New JSON members were added. None was renamed or removed.

## 0.9.0-alpha.4 · distribution candidate

- Preview [Agent State v2](docs/agent-state-v2.md) with `kovan observe`. Inspect
  Claude Code and Codex observations as JSON, list supported states with
  `--catalog`, or replay up to 256 events for one attempt with `--replay`.
  These checks work offline. The default JSON output remains v1.
- The Debian package file is now `kovan_0.9.0-alpha.4-1_amd64.deb`. The package version inside stays `0.9.0~alpha.4-1`. GitHub release assets cannot carry a `~`, so the checksum file now names the file that is actually downloaded.

## 0.9.0-alpha.3 · distribution candidate

- Check the bundled runtime and optional tools with `kovan doctor` or `kovan check-up`. Add `--smoke` for an isolated terminal check or `--json` for a path-free report.
- The sidebar selection returns to the active pane when focus goes back from the sidebar to the pane it left (#45).
- Build an Apple Silicon DMG, a Debian package, native archives and a two-platform npm package. Generate a Homebrew formula and pinned bootstrap script. [Availability and release checks](docs/distribution.md).
- Name `kovan open` after a sidebar goes away: a status bar hint in sessions made by `kovan start` and a message when the sidebar is closed. Nothing reopens on its own (#41).
- Link libevent into the private tmux core and include its license. The Mac runtime uses system libraries.
- The interactive desk's window title follows the pane on the right after a stable `KOVAN • Desk` prefix (`KOVAN_DESK_TITLE` overrides it) and is restored on close (#32).
- **Deployment note.** `desk --interactive` and `desk --operator` now replace the window title set by a launcher. A launcher that finds its desk window by title must start the desk with `KOVAN_DESK_TITLE` set to the text it matches, for example `KOVAN_DESK_TITLE='KOVAN • Teams'`. Otherwise it no longer recognises the open desk (#32).

- Install from source or a native archive with `Install.command`. Build Linux and macOS archives with `make package` and an Ubuntu package with `make deb`.
## 0.9.0-alpha.2 · desktop candidate

- Open a single-server desk read-only by default. Keep detached servers detached, check explicit socket ownership and leave interactive access opt-in.
- Combine terminal state and background activity in one observation, with separate evidence for each. Veto idle dispatch on stale evidence.
- Recognize nested foreground wrappers, scrolled views, running goals and separated Codex progress lines. Add explicit unknown waits and handoff age.
- Include license files on user installation, force UTF-8 output for tmux queries and improve first-use guidance. See [CLI details](docs/cli.md#activity-and-the-read-only-desk).

## 0.9.0-alpha.1 · desktop candidate

- Add a [task desk](docs/flow.md) with scoped enrollment, delivery receipts, explicit starts, questions, reminders, result review and linked retries.
- Add a bounded, opt-in inventory worker, UTC quiet hours and a read-only live task view.
- Make search open in one Enter. Tab returns to the previous pane. Clarify zoom reset, focus and keyboard help.
- Support explicit remote executable paths. Exercise a two-computer network scenario and 100 duplicate-delivery races.
- Publish [desktop coverage](docs/competition.md) alongside the historical comparison.

## 0.8.0-alpha.1

- Add a multi-server desk, SSH endpoint commands, an optional read-only roster and operator-approved task transfers.
- Recognize foreground Bash → Node → Codex on Linux and handle the compact Codex composer while preserving explicit completion.
- Add a user-prefix installer and test exact targeting when another client changes the source window.
- Document the product decisions, rollout sequence and open coordination work.

## 0.7.0-alpha.1

- Inspect blocked, exited and finished panes together with pending handoffs in a read-only inbox.
- Wait for named pane states with a bounded timeout and machine-readable results.
- Hand off tasks with a note and stage, accept or cancel explicitly, and restore titles after a server restart.
- Combine saved inboxes into a local text or standalone HTML overview.

## 0.6.0-alpha.1

- A persistent pane switcher keeps a real client on the right. It groups panes and lets you filter them by group, label or state while keeping the selected pane in view.
- The tmux event watcher now honors cancellation when its renewal timer expires at the same moment. Closing the watcher stops it from starting another wait.

- Build tmux 3.8a from the offline source snapshot and use that binary for all KOVAN operations.
- Bind the sidebar to its original session and window, including when the window is linked.
- Read repository-wide diffs, make whitespace visible and expand detector regression coverage.
- Cache unchanged pane classifications and keep input responsive while scanning.

## 0.5.0-alpha.1

- Click a pane in Home or press Enter to attach and type in its terminal. Press `p` for a read-only preview. From the preview, **Open terminal** attaches and Esc returns to the list.
- Home and the sidebar gained text-size controls for compatible GNOME Terminal sessions on X11, including a button to reset the font size.
- Home can group panes by session and window using a local TOML file. Use `home --groups teams.toml --json` to inspect the grouped inventory without attaching or changing the tmux layout.
