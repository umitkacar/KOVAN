#!/usr/bin/env bash
# Requires bash, tmux and a built Kovan binary. Run from the project root.
# #39: the launch preview names a live agent pane that is open in the chosen folder (also one
# that `kovan launch` itself started), and stays quiet for another folder, a shell launch and
# a dead agent pane. A cancelled preview creates no session.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-share.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state"
display="$root/view"
mkdir -p "$root/project files" "$root/other" "$root/bin"
# A stand-in agent: launch only needs an executable named claude on PATH. Its process name
# is `sleep`, like a real agent whose process name is not its own (a version string).
printf '#!/bin/sh\nexec sleep 600\n' >"$root/bin/claude"
chmod 700 "$root/bin/claude"
export PATH="$root/bin:$PATH"
cleanup() {
    if [[ -S "$display" ]]; then tmux -S "$display" kill-server 2>/dev/null || true; fi
    tmux -L kovan kill-server 2>/dev/null || true
}
trap cleanup EXIT
# Explicit exits: a failed bare [[ ]] does not stop set -e under bash 3.2.
fail() {
    echo "shared folder: $*" >&2
    exit 1
}
sessions() {
    tmux -N -L kovan list-sessions -F '#{session_name}' 2>/dev/null | sort | tr '\n' ' '
}

# Show the launch preview for AGENT in FOLDER in a fresh display; print the frame.
show() {
    local frame _
    tmux -S "$display" kill-server 2>/dev/null || true
    tmux -S "$display" -f /dev/null new-session -d -s view -x 150 -y 30 \
        /usr/bin/env -u TMUX -u TMUX_PANE PATH="$PATH" "$bin" launch "$1" "$2" "Check the draft"
    for _ in $(seq 100); do
        frame=$(tmux -S "$display" capture-pane -p -J -t '=view:' 2>/dev/null) || fail "the preview exited"
        if [[ $frame == *'Press Enter to launch'* ]]; then break; fi
        sleep 0.04
    done
    [[ $frame == *'Press Enter to launch'* ]] || fail "no preview: $frame"
    printf '%s\n' "$frame"
}
# Cancel the shown preview and wait until it has exited.
cancel() {
    local _
    tmux -S "$display" send-keys -t '=view:' q Enter
    for _ in $(seq 100); do
        if ! tmux -S "$display" has-session -t '=view' 2>/dev/null; then return 0; fi
        sleep 0.04
    done
    fail "the cancelled preview did not exit"
}

# 1. A claude pane that `kovan launch` started is recognised by a second launch.
show claude "$root/project files" >/dev/null
tmux -S "$display" send-keys -t '=view:' Enter
for _ in $(seq 100); do
    task=$(tmux -N -L kovan list-sessions -F '#{session_name}' 2>/dev/null | grep '^task-' || true)
    if [[ -n $task ]]; then break; fi
    sleep 0.04
done
[[ -n $task ]] || fail "launch created no task session"
# launch tags its pane right after creating the session; wait for the tag, not only the session
for _ in $(seq 100); do
    pane=$(tmux -L kovan list-panes -t "=$task:" -F '#{pane_id} #{@kovan-agent}' | awk '$2 == "claude" { print $1 }')
    if [[ -n $pane ]]; then break; fi
    sleep 0.04
done
[[ -n $pane ]] || fail "the launched pane carries no @kovan-agent"
frame=$(show claude "$root/project files")
cancel
[[ $frame == *"Warning: an agent is open in this folder: claude in $task $pane."* ]] ||
    fail "the launched claude pane is not named: $frame"
[[ $frame == *"overwrite each other's files"* ]] || fail "no reason in: $frame"
# The same folder chosen through a symlink is still that folder (review item 5).
ln -s "$root/project files" "$root/link"
frame=$(show claude "$root/link")
cancel
[[ $frame == *"Warning: an agent is open in this folder: claude in $task $pane."* ]] ||
    fail "the folder behind a symlink is not recognised: $frame"
before=$(sessions)

# 2. A codex pane tagged by a wrapper, seen from a subfolder.
mkdir "$root/project files/docs"
busy=$(tmux -L kovan new-session -d -P -F '#{pane_id}' -s busy -c "$root/project files" 'exec sleep 600')
tmux -L kovan set-option -p -t "$busy" @kovan-agent codex
frame=$(show claude "$root/project files/docs")
cancel
[[ $frame == *"codex in busy $busy (in a parent folder)"* ]] || fail "parent folder not named: $frame"
# The reverse: seen from the folder above, both agents are in a subfolder.
frame=$(show claude "$root")
cancel
[[ $frame == *"claude in $task $pane (in a subfolder)"* ]] || fail "launched subfolder pane not named: $frame"
[[ $frame == *"codex in busy $busy (in a subfolder)"* ]] || fail "tagged subfolder pane not named: $frame"

# 3. Quiet cases: another folder, a shell launch, a dead agent pane.
frame=$(show claude "$root/other")
cancel
[[ $frame != *Warning* ]] || fail "warning for another folder: $frame"
[[ $frame != *'Could not'* ]] || fail "the check did not run for another folder: $frame"
frame=$(show shell "$root/project files")
cancel
[[ $frame != *Warning* ]] || fail "warning for a shell launch: $frame"
tmux -L kovan kill-session -t "=$task"
tmux -L kovan set-option -w -t "$busy" remain-on-exit on
tmux -L kovan respawn-pane -k -t "$busy" 'exit 0'
for _ in $(seq 50); do
    if [[ $(tmux -L kovan display-message -p -t "$busy" '#{pane_dead}') == 1 ]]; then break; fi
    sleep 0.05
done
frame=$(show claude "$root/project files")
cancel
[[ $frame != *Warning* ]] || fail "warning for a dead agent pane: $frame"
[[ $frame != *'Could not'* ]] || fail "the check did not run with a dead agent pane: $frame"

# 4. No cancelled preview created a session.
[[ $(sessions) == "busy " ]] || fail "sessions after cancelling: $(sessions) (before: $before)"
echo 'PASS  shared-folder warning for a launched and a tagged agent; none for another folder, a shell, a dead pane; cancel creates nothing'
