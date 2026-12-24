# Reporting a KOVAN vulnerability

If the repository’s Security tab offers **Report a vulnerability**, use it to send a private report. Otherwise, use a private contact method published by a project maintainer. If you cannot find one, ask how to reach a maintainer privately without describing the vulnerability. Keep sensitive details out of public issues, pull requests and discussions.

Include the affected KOVAN version or commit, the component involved, what access is needed and what another user or process could see or change. A minimal example using a disposable tmux session is preferable to a recording of a live workspace. Replace real pane contents, session names and local paths with sample values before sharing logs or screenshots.

Coordinate with the maintainer privately before publishing details that could put other users at risk.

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
