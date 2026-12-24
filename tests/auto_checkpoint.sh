#!/usr/bin/env bash
# Requires bash, tmux and a built Kovan binary. Run from the project root.
# #12: a running sidebar keeps a private layout checkpoint under its own server's name; after
# the server dies, a new server of the same socket never writes that file, `kovan start` names
# the command, and the checkpoint rebuilds the layout. A second crash keeps every earlier
# checkpoint. An interactive start names the commands once, when its client returns.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-auto.XXXXXX")
root=$(cd "$root" && pwd -P)
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
sock="$root/s"
outer="$root/o"
state="$root/state/kovan"
trap 'for s in "$sock" "$outer"; do if [[ -S $s ]]; then tmux -S "$s" kill-server 2>/dev/null || true; fi; done' EXIT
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
# A server on a socket that never left a checkpoint prints no hint. Its session is not named
# studio: its sidebar may write a checkpoint before the server is killed, and every studio
# checkpoint below must belong to $sock.
quiet=$("$bin" -S "$root/fresh" start --detach lonely 2>&1)
tmux -S "$root/fresh" kill-server
[[ $quiet != *"saved automatically"* ]] || fail "a hint without any checkpoint: $quiet"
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
mode=$(stat -c %a "$saved" 2>/dev/null || stat -f %Lp "$saved")
[[ $mode == 600 ]] || fail "checkpoint mode is $mode"
grep -q 'Review two panels' "$saved" || fail "task label missing from the checkpoint"
before=$(cksum <"$saved")
fixture="$root/fixture.json"
cp "$saved" "$fixture"

for _ in $(seq 100); do
    if find "$state" -maxdepth 1 -name 'workspace-v1-auto-*-front*_*.json' | grep -q .; then break; fi
    sleep 0.1
done

# The server dies and a new one starts at once.
tmux -S "$sock" kill-server
started=$("$bin" -S "$sock" start --detach studio 2>&1)
[[ $started == *"recover-workspace $first NEW-NAME"* ]] || fail "no command for $first in: $started"
other=$(grep -o 'recover-workspace auto-[^ ]*-front[^ ]* ' <<<"$started" | wc -l | tr -d ' ')
[[ $other == 1 ]] || fail "the second session of the stopped server is not named once: $started"
# A second session on the live server prints no hint.
again=$("$bin" -S "$sock" start --detach other 2>&1)
[[ $again != *"saved automatically"* ]] || fail "a hint on a second session: $again"

# The new server writes its own checkpoint and leaves the first one alone.
second=$(wait_new "$first")
[[ $(cksum <"$saved") == "$before" ]] || fail "the first checkpoint changed"

# Recovery rebuilds the layout and retires the recovered checkpoint.
"$bin" -S "$sock" recover-workspace "$first" back >/dev/null
panes=$(tmux -S "$sock" list-panes -s -t '=back:' -F '#{pane_current_path}|#{@kovan-task}|#{@kovan-lane}')
[[ $panes == *"$root/work dir|Review two panels|review"* ]] || fail "layout not rebuilt: $panes"
[[ ! -e $saved ]] || fail "the recovered checkpoint was not retired"

# A second crash: every kept earlier server is named, the retired checkpoint is not.
tmux -S "$sock" kill-server
started=$("$bin" -S "$sock" start --detach studio 2>&1)
[[ $started == *"recover-workspace $second NEW-NAME"* ]] || fail "no command for $second in: $started"
[[ $started == *"-front"* ]] || fail "the first server's other session is no longer named: $started"
[[ $started != *"$first "* ]] || fail "the retired checkpoint is named: $started"
third=$(wait_new "$second")

# Checkpoints of servers older than the three most recent, and stale partial files of this
# socket, are removed by the next start; another socket's files are left alone.
hash=${first#auto-}
hash=${hash%%-*}
for start in 100 101 102; do
    cp "$fixture" "$state/workspace-v1-auto-$hash-$start-1-studio.json"
    touch -t 202001010000 "$state/workspace-v1-auto-$hash-$start-1-studio.json"
done
# beyond the three newest servers but younger than a week: kept
cp "$fixture" "$state/workspace-v1-auto-$hash-103-1-studio.json"
cp "$fixture" "$state/workspace-v1-auto-00000000-100-1-studio.json"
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
for name in "$second" "$third"; do
    [[ -e $state/workspace-v1-$name.json ]] || fail "a recent server's checkpoint $name removed"
done
if "$bin" -S "$sock" -t studio save-workspace auto-manual 2>/dev/null; then fail "a manual auto- name was accepted"; fi

# An interactive start: anything printed before the attach is covered by the attached screen,
# so the hint is printed once, after the client returns, and read again at that moment (a
# checkpoint recovered while attached is not named). The outer tmux server only provides the
# terminal an interactive start requires; standard error goes to a file.
tmux -S "$sock" kill-server
export AC_BIN="$bin" AC_SOCK="$sock" AC_ERR="$root/attach.err"
tmux -S "$outer" -f /dev/null new-session -d -x 120 -y 30 'exec "$AC_BIN" -S "$AC_SOCK" start studio 2>"$AC_ERR"'
# The kept layout of studio is offered first (tests/last_layout.py). This is about what comes after a no.
for _ in $(seq 100); do
    if [[ $(tmux -S "$outer" capture-pane -p 2>/dev/null) == *"Its layout was kept"* ]]; then break; fi
    sleep 0.1
done
sleep 0.5   # a key counts when the question has stood there for a moment
tmux -S "$outer" send-keys n
client=
for _ in $(seq 100); do
    client=$(tmux -S "$sock" list-clients -t '=studio' -F '#{client_name}' 2>/dev/null || true)
    if [[ -n $client ]]; then break; fi
    sleep 0.1
done
[[ -n $client ]] || fail "the interactive start did not attach: $(cat "$root/attach.err" 2>/dev/null || true)"
if grep -q 'saved automatically' "$root/attach.err"; then fail "the hint was printed before the attach"; fi
"$bin" -S "$sock" recover-workspace "$third" again >/dev/null
tmux -S "$sock" detach-client -s '=studio'
for _ in $(seq 100); do
    tmux -S "$outer" has-session 2>/dev/null || break
    sleep 0.1
done
if tmux -S "$outer" has-session 2>/dev/null; then fail "the interactive start did not return"; fi
after=$(cat "$root/attach.err")
shown=$(grep -c 'saved automatically' <<<"$after" || true)
[[ $shown == 1 ]] || fail "the hint was printed $shown times after an interactive attach: $after"
[[ $after == *"recover-workspace $second NEW-NAME"* ]] || fail "no command for $second after the attach: $after"
[[ $after != *"$third "* ]] || fail "a checkpoint retired while attached is named: $after"
echo 'PASS  automatic checkpoint per server and session, crash, restart, hint only on a new server, rebuild and retire, second crash, pruning, interactive start'
