#!/usr/bin/env bash
# Requires bash, tmux and a built Kovan binary. Run from the project root.
# #39: the launch preview names a live agent pane that already works in the chosen folder,
# and stays quiet for another folder, a shell launch and a dead agent pane.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-share.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state"
display="$root/view"
mkdir -p "$root/project files" "$root/other" "$root/bin"
# A stand-in agent: launch only needs an executable named claude on PATH.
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

# The personal server already has a codex pane in the project folder.
busy=$(tmux -L kovan -f /dev/null new-session -d -P -F '#{pane_id}' -s busy -c "$root/project files" 'exec sleep 600')
tmux -L kovan set-option -p -t "$busy" @kovan-agent codex

# Show the launch preview for AGENT in FOLDER and print it; cancel with q.
preview() {
    local frame _
    tmux -S "$display" kill-server 2>/dev/null || true
    tmux -S "$display" -f /dev/null new-session -d -s view -x 150 -y 30 \
        /usr/bin/env -u TMUX -u TMUX_PANE PATH="$PATH" "$bin" launch "$1" "$2" "Check the draft"
    for _ in $(seq 100); do
        frame=$(tmux -S "$display" capture-pane -p -J -t '=view:')
        if [[ $frame == *'Press Enter to launch'* ]]; then break; fi
        sleep 0.04
    done
    [[ $frame == *'Press Enter to launch'* ]] || fail "no preview: $frame"
    tmux -S "$display" send-keys -t '=view:' q Enter
    printf '%s\n' "$frame"
}

frame=$(preview claude "$root/project files")
[[ $frame == *"Warning: an agent already works in this folder: codex in busy $busy."* ]] ||
    fail "no warning for the shared folder: $frame"
[[ $frame == *"overwrite each other's files"* ]] || fail "no reason in: $frame"

frame=$(preview claude "$root/other")
[[ $frame != *Warning* ]] || fail "warning for another folder: $frame"

frame=$(preview shell "$root/project files")
[[ $frame != *Warning* ]] || fail "warning for a shell launch: $frame"

tmux -L kovan set-option -w -t "$busy" remain-on-exit on
tmux -L kovan respawn-pane -k -t "$busy" 'exit 0'
for _ in $(seq 50); do
    if [[ $(tmux -L kovan display-message -p -t "$busy" '#{pane_dead}') == 1 ]]; then break; fi
    sleep 0.05
done
frame=$(preview claude "$root/project files")
[[ $frame != *Warning* ]] || fail "warning for a dead agent pane: $frame"

# Cancelling never created a session.
[[ $(tmux -L kovan list-sessions -F '#{session_name}') == busy ]] || fail "a preview created a session"
echo 'PASS  shared-folder warning for a live agent; none for another folder, a shell or a dead pane'
