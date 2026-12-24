# Reporting a KOVAN vulnerability

If the repository’s Security tab offers **Report a vulnerability**, use it to send a private report. Otherwise, use a private contact method published by a project maintainer. If you cannot find one, ask how to reach a maintainer privately without describing the vulnerability. Keep sensitive details out of public issues, pull requests and discussions.

Include the affected KOVAN version or commit, the component involved, what access is needed and what another user or process could see or change. A minimal example using a disposable tmux session is preferable to a recording of a live workspace. Replace real pane contents, session names and local paths with sample values before sharing logs or screenshots.

Coordinate with the maintainer privately before publishing details that could put other users at risk.

## The session of an agent

Claude Code and Codex give names of their own session to the programs that they start. A new agent has a session of its own.

KOVAN takes these names away when it starts, and out of the global environment of a tmux server right before it opens a pane there. The list stands in one place, [`src/of_a_session.rs`](src/of_a_session.rs). It goes by name: settings such as `CLAUDE_CONFIG_DIR`, `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_OAUTH_TOKEN` and `CODEX_HOME` stay.

- A pane that is open already keeps what it has. Close it and open a new one.
- KOVAN looks after a server when it opens a pane there. Has an agent begun the server by itself, open a sidebar there once before you open windows with a key of tmux or as tabs of the iTerm2 integration.
- `CODEX_SANDBOX` and the names that begin with `CLAUDE_CODE_STARTER_` stay: they say what holds for whoever is started from there.
- A newer agent can bring a new name. `kovan doctor` names each one that begins with `CLAUDE` or `CODEX`, ends like a key, a socket or a session, and is not known. It never shows a value.
- Claude Code also gives `GIT_EDITOR=true` to what it starts, and Codex `NO_COLOR=1` and `PAGER=cat`. They are no secret and can be your own setting, so they stay: on a server that an agent has begun, `git commit` without `-m` then ends with an empty message. Begin your server from a terminal of your own.

## Where programs come from

KOVAN starts git, gh, ssh, python3 and mesh-list for you. It looks for them in `PATH` and passes over each folder that leads into the one in which you stand, into a repository around it, or into another worktree of the same store, and each one that is reached by a name in there, such as a link of the repository. What it starts gets the same `PATH`. When no other program is there, KOVAN says so. The rule stands in one place, [`src/tools.rs`](src/tools.rs). The iTerm2 front end asks KOVAN which ssh it takes. It has to find `kovan` itself first: the one that was recorded at the installation, else one from `PATH` by the same rule.

- An SSH configuration can start programs, too. `KOVAN_SSH_CONFIG` may not name a file that lies in there. `SSH_ASKPASS`, `SSH_SK_HELPER` and `SSH_PKCS11_HELPER` each name a program, and are left out when it does.
- `kovan review` looks at what is there: it lets git fetch nothing, and starts no git in a submodule.
- Your home can be a repository itself. It counts only when you stand in it and in no other repository below it.
- `kovan launch` takes Claude Code or Codex out of your `PATH` as it is. The whole path of the program is the first thing that it says.
- A shim of a tool manager lies outside and may still start what a file of the project names.

This keeps out what a project brings along by itself. It is no wall against somebody who can set every variable of your shell: such a person runs programs before KOVAN begins.

## Checkpoint privacy

Layout checkpoints contain plaintext directory paths, window names and task
labels. A small file beside each one says which panes ran Claude Code or Codex. Keep the state directory private to your account and local to one
machine. A server on another machine or in a different PID namespace can
appear stopped to the local cleanup command. Do not apply it to shared state.
Set `KOVAN_CHECKPOINTS=off` before starting a sidebar to disable automatic
saving. Manual saves still work. This switch does not disable the existing
retention rules for the current socket.

`kovan checkpoints` reports aggregate age, count and size without revealing
paths. `kovan checkpoints --clean` previews cleanup across sockets. Only
`kovan checkpoints --clean --apply` runs that cross-socket cleanup.
The command skips links, directories and files owned by others. It identifies
automatic saves by their reserved filename format, including any identically
named manual files from older versions. Preview before applying, since the
last saved layout of a socket can be removed. Cleanup requires a stopped
server and an age over seven days for a
completed layout or over one hour for a partial write. See the
[recovery guide](docs/workspace-recovery.md#inspect-and-clean-automatic-checkpoints).
