#!/usr/bin/env bash
# Requires bash, tmux and a built Kovan binary. Run from the project root.
# A layout that cannot be saved is said: one word in the sidebar, and the reason in `kovan -S SOCKET checkpoints`.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-uns.XXXXXX")
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
sock="$root/s"
names="small many bare"
trap 'if [[ -S $sock ]]; then for s in $names; do tmux -S "$sock" kill-session -t "=$s" 2>/dev/null || true; done; fi' EXIT
fail() {
    echo "unsaved: $*" >&2
    exit 1
}
# In a session the first sidebar writes, and a person may look at the last one.
side() { tmux -S "$sock" list-panes -s -t "=$1:" -F '#{?@kovan-sidebar,#{pane_id},}' | grep . | tail -1; }
sees() { # SESSION TEXT SECONDS: the last sidebar of the session shows the text
    local _
    for _ in $(seq $(($3 * 10))); do
        if tmux -S "$sock" capture-pane -p -t "$(side "$1")" | grep -qF -- "$2"; then return 0; fi
        sleep 0.1
    done
    fail "no '$2' in the sidebar of $1: $(tmux -S "$sock" capture-pane -p -t "$(side "$1")" | tail -3)"
}
told() { "$bin" -S "$sock" checkpoints | grep "^$1:"; }

tmux -S "$sock" -f /dev/null new-session -d -s small -x 120 -y 30 /bin/cat
tmux -S "$sock" new-session -d -s bare /bin/cat
tmux -S "$sock" new-session -d -s many -x 120 -y 30 /bin/cat
for _ in $(seq 64); do tmux -S "$sock" new-window -d -t '=many:' /bin/cat; done
"$bin" -S "$sock" -t small open
"$bin" -S "$sock" -t many open

# A layout with one window more than a checkpoint can hold.
sees many 'Not saved' 10
[[ $(told many) == 'many: NOT SAVED: more than 64 windows' ]] || fail "$(told many)"
tmux -S "$sock" select-window -t '=many:3'
"$bin" -S "$sock" -t many open
[[ $(tmux -S "$sock" list-panes -s -t '=many:' -F '#{?@kovan-sidebar,x,}' | grep -c x) == 2 ]] || fail 'expected two sidebars'
sees many 'Not saved' 10
[[ $(told bare) == 'bare: NOT SAVED: no sidebar is open in it' ]] || fail "$(told bare)"
for _ in $(seq 100); do
    [[ $(told small) != 'small: saved, last change written just now' ]] || break
    sleep 0.1
done
[[ $(told small) == 'small: saved, last change written just now' ]] || fail "$(told small)"
sees small '/ Find' 5
if "$bin" -S "$sock" checkpoints --clean 2>/dev/null; then fail 'a cleanup of one server was accepted'; fi
echo 'PASS  a layout that cannot be saved is said at once, with its reason, and the others read saved'

# It saves again, and the word goes. In the same half minute the other one loses its folder: one missed save is not said yet, two are.
tmux -S "$sock" kill-window -t '=many:64'
sees many '/ Find' 70
[[ $(told many) == 'many: saved, last change written just now' ]] || fail "$(told many)"
chmod 0755 "$root/state/kovan"
sees many 'Not saved' 100
# The folder itself is the fault, and every session is still in the list.
[[ $(told many) == 'many: NOT SAVED: expected private state directory' ]] || fail "$(told many)"
[[ $(told small) == 'small: NOT SAVED: expected private state directory' ]] || fail "$(told small)"
[[ $(told bare) == 'bare: NOT SAVED: no sidebar is open in it' ]] || fail "$(told bare)"
chmod 0700 "$root/state/kovan"
sees many '/ Find' 70
[[ $(told many) == 'many: saved, '* ]] || fail "$(told many)"
sees small '/ Find' 70
echo 'PASS  the word goes with the next good save and comes back when saves fail again'

# Switched off by the person: the list says so, the sidebar does not complain, and only the first sidebar decides for a session.
tmux -S "$sock" new-session -d -s off -x 120 -y 30 /bin/cat
names+=" off"
KOVAN_CHECKPOINTS=off "$bin" -S "$sock" -t off open
for _ in $(seq 100); do
    [[ $(told off) != 'off: NOT SAVED: switched off by KOVAN_CHECKPOINTS=off' ]] || break
    sleep 0.1
done
[[ $(told off) == 'off: NOT SAVED: switched off by KOVAN_CHECKPOINTS=off' ]] || fail "$(told off)"
sees off '/ Find' 5
tmux -S "$sock" new-window -t '=small:' /bin/cat
KOVAN_CHECKPOINTS=off "$bin" -S "$sock" -t small open
for _ in $(seq 100); do
    [[ $(tmux -S "$sock" show-options -pqv -t "$(side small)" @kovan-unsaved) != switched* ]] || break
    sleep 0.1
done
[[ $(tmux -S "$sock" show-options -pqv -t "$(side small)" @kovan-unsaved) == switched* ]] || fail 'the second sidebar is not off'
[[ $(told small) == 'small: saved, '* ]] || fail "$(told small)"
echo 'PASS  a switched-off sidebar is named, and a second one does not speak for the first'
