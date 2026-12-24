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
