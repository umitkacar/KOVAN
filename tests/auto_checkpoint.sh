#!/usr/bin/env bash
# Requires bash, tmux and a built Kovan binary. Run from the project root.
# #12: a running sidebar keeps a private layout checkpoint under its own server's name; after
# the server dies, a new server of the same socket never writes that file, `kovan start` names
# the command, and the checkpoint rebuilds the layout. Restarts within the same second and a
# second crash keep every earlier checkpoint.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-auto.XXXXXX")
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
sock="$root/s"
state="$root/state/kovan"
trap 'if [[ -S $sock ]]; then tmux -S "$sock" kill-server 2>/dev/null || true; fi' EXIT
# Explicit exits: a failed bare [[ ]] does not stop set -e under bash 3.2.
fail() {
    echo "auto checkpoint: $*" >&2
    exit 1
}
# Names of the studio checkpoints, oldest server first (START sorts numerically).
checkpoints() {
    find "$state" -maxdepth 1 -name 'workspace-v1-auto-*-studio.json' 2>/dev/null |
        sed 's|.*/workspace-v1-||; s|\.json$||' | sort -t- -k3,3n -k4,4n
}
# Wait until a studio checkpoint other than the ones given exists; print its name.
wait_new() {
    local _ name
    for _ in $(seq 100); do
        for name in $(checkpoints); do
            if [[ " $* " != *" $name "* ]]; then
                echo "$name"
                return 0
            fi
        done
        sleep 0.1
    done
    fail "no new checkpoint beside: $*"
}

mkdir "$root/work dir"
tmux -S "$sock" -f /dev/null new-session -d -s studio -x 160 -y 40 -c "$root"
tmux -S "$sock" split-window -h -t '=studio:' -c "$root/work dir"
tmux -S "$sock" set-option -pt '=studio:' @kovan-task "Review two panels"
tmux -S "$sock" set-option -pt '=studio:' @kovan-lane review
"$bin" -S "$sock" -t studio open
# A second session whose name needs cleaning gets its own, distinct checkpoint.
tmux -S "$sock" new-session -d -s 'front end-api' -c "$root"
"$bin" -S "$sock" -t 'front end-api' open

first=$(wait_new)
saved="$state/workspace-v1-$first.json"
mode=$(stat -f %Lp "$saved" 2>/dev/null || stat -c %a "$saved")
[[ $mode == 600 ]] || fail "checkpoint mode is $mode"
grep -q 'Review two panels' "$saved" || fail "task label missing from the checkpoint"
before=$(cksum <"$saved")

for _ in $(seq 100); do
    if find "$state" -maxdepth 1 -name 'workspace-v1-auto-*-front*_*.json' | grep -q .; then break; fi
    sleep 0.1
done

# The server dies and a new one starts at once (often within the same second).
tmux -S "$sock" kill-server
started=$("$bin" -S "$sock" start --detach studio)
[[ $started == *"recover-workspace $first NEW-NAME"* ]] || fail "no command for $first in: $started"
other=$(grep -o 'recover-workspace auto-[^ ]*-front[^ ]* ' <<<"$started" | wc -l | tr -d ' ')
[[ $other == 1 ]] || fail "the second session of the stopped server is not named once: $started"

"$bin" -S "$sock" recover-workspace "$first" back >/dev/null
panes=$(tmux -S "$sock" list-panes -s -t '=back:' -F '#{pane_current_path}|#{@kovan-task}|#{@kovan-lane}')
[[ $panes == *"$root/work dir|Review two panels|review"* ]] || fail "layout not rebuilt: $panes"

# The new server writes its own checkpoint and leaves the first one alone.
second=$(wait_new "$first")
[[ $(cksum <"$saved") == "$before" ]] || fail "the first checkpoint changed"

# A second crash: both earlier checkpoints stay; the hint names the newest server's.
tmux -S "$sock" kill-server
started=$("$bin" -S "$sock" start --detach studio)
[[ $started == *"recover-workspace $second NEW-NAME"* ]] || fail "no command for $second in: $started"
[[ $started != *"$first"* ]] || fail "the hint names an older server: $started"
[[ $(cksum <"$saved") == "$before" ]] || fail "the first checkpoint changed after a second crash"
third=$(wait_new "$first" "$second")

# Checkpoints of servers older than the three most recent, and stale partial files of this
# socket, are removed by the next start; another socket's files are left alone.
hash=${first#auto-}
hash=${hash%%-*}
for start in 100 101 102; do
    cp "$saved" "$state/workspace-v1-auto-$hash-$start-1-studio.json"
    touch -t 202001010000 "$state/workspace-v1-auto-$hash-$start-1-studio.json"
done
# beyond the three newest servers but younger than a week: kept
cp "$saved" "$state/workspace-v1-auto-$hash-103-1-studio.json"
cp "$saved" "$state/workspace-v1-auto-00000000-100-1-studio.json"
touch -t 202001010000 "$state/workspace-v1-auto-00000000-100-1-studio.json"
: >"$state/workspace-v1-auto-$hash-100-1-studio.77.tmp"
touch -t 202001010000 "$state/workspace-v1-auto-$hash-100-1-studio.77.tmp"
: >"$state/workspace-v1-auto-$hash-100-1-studio.78.tmp"
tmux -S "$sock" kill-server
"$bin" -S "$sock" start --detach studio >/dev/null
for start in 100 101 102; do
    [[ ! -e $state/workspace-v1-auto-$hash-$start-1-studio.json ]] || fail "old server $start kept"
done
[[ ! -e $state/workspace-v1-auto-$hash-100-1-studio.77.tmp ]] || fail "stale partial file kept"
[[ -e $state/workspace-v1-auto-$hash-100-1-studio.78.tmp ]] || fail "a fresh partial file was removed"
[[ -e $state/workspace-v1-auto-$hash-103-1-studio.json ]] || fail "a checkpoint younger than a week was removed"
[[ -e $state/workspace-v1-auto-00000000-100-1-studio.json ]] || fail "another socket's file removed"
for name in "$first" "$second" "$third"; do
    [[ -e $state/workspace-v1-$name.json ]] || fail "a recent server's checkpoint $name removed"
done
if "$bin" -S "$sock" -t studio save-workspace auto-manual 2>/dev/null; then fail "a manual auto- name was accepted"; fi
echo 'PASS  automatic checkpoint per server and session, crash, same-second restart, second crash, hint, rebuild and pruning'
