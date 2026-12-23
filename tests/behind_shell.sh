#!/usr/bin/env bash
# An agent whose window was opened with a shell command is an agent, on Linux and on macOS. Stand-ins on a private server.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-shell.XXXXXX")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=behind" 2>/dev/null || true; fi' EXIT

mkdir "$dir/bin"
for name in claude codex helper; do cp /bin/bash "$dir/bin/$name"; done
# macOS ends a copy of its own bash at once. Signed again, here, it runs.
if [[ $(uname) == Darwin ]]; then codesign -s - -f "$dir/bin/claude" "$dir/bin/codex" "$dir/bin/helper" 2>/dev/null; fi
# It says that it is there, and waits.
cat > "$dir/wait.sh" <<'E2'
: > "$1"
while IFS= read -r _; do :; done
E2
tmux -S "$socket" -f /dev/null new-session -d -s behind -n first -x 100 -y 30 /bin/sh
open() { # WINDOW SHELL PROGRAM: more commands follow, so the shell stays and the program is its child
    tmux -S "$socket" new-window -d -t behind: -n "$1" "$2" -c "'$dir/bin/$3' '$dir/wait.sh' '$dir/$1.up'; sleep 60"
    for _ in {1..200}; do [[ -e $dir/$1.up ]] && return 0; sleep 0.02; done
    fail "$1 did not start"
}
agent() { "$bin" -S "$socket" snapshot --names | jq -r --arg w "$1" '.panes[] | select(.window | endswith(" " + $w)) | .agent'; }
is() { # WINDOW AGENT
    local seen=""
    for _ in {1..40}; do seen=$(agent "$1"); [[ $seen == "$2" ]] && return 0; sleep 0.05; done
    fail "$1: '$seen' and not '$2'"
}
for shell in sh bash zsh dash; do
    path=$(PATH=/bin:/usr/bin command -v "$shell") || continue
    open "$shell-claude" "$path" claude
    is "$shell-claude" claude
done
open codex /bin/sh codex
is codex codex
# Another program at the same place is none.
open other /bin/sh helper
is other null
# Two at once in one job: nobody can tell which one is meant.
tmux -S "$socket" new-window -d -t behind: -n two /bin/sh -c "'$dir/bin/claude' '$dir/wait.sh' '$dir/a.up' < /dev/tty & '$dir/bin/codex' '$dir/wait.sh' '$dir/two.up'; sleep 60"
for _ in {1..200}; do [[ -e $dir/two.up && -e $dir/a.up ]] && break; sleep 0.02; done
is two null
echo "PASS  an agent behind a shell, and no other program"
