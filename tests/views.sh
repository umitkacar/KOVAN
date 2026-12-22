#!/usr/bin/env bash
# Two private servers. Only the outer one owns terminals for the test.
set -euo pipefail
fail() { echo "FAIL  views: $*" >&2; exit 1; }
[[ $(uname) == Linux ]] || { echo 'SKIP  Linux process lifetime required'; exit 0; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:?}
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-view.XXXXXX")
export HOME="$dir" XDG_STATE_HOME="$dir/state" TERM=xterm-256color SHELL=/bin/sh
s="$dir/source" v="$dir/terminal"
cleanup() {
    for name in shared private refused; do
        tmux -S "$v" kill-session -t "=$name" 2>/dev/null || true
    done
    tmux -S "$s" kill-session -t '=studio' 2>/dev/null || true
}
trap cleanup EXIT
pin() {
    tmux -S "$s" display-message -pt "$1" '#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}' | tr -d '@$%'
}
start() {
    tmux -S "$v" -f /dev/null new-session -d -s "$1" /usr/bin/env -u TMUX -u TMUX_PANE \
        "$bin" -S "$s" machine-join "$2" --interactive "${@:4}" --view "$3"
}
expect() {
    local got
    for _ in {1..60}; do
        got=$("$bin" -S "$s" snapshot --views)
        if jq -e --arg a "$a" --arg b "$b" "(.clients == null) and (.views | $1)" <<<"$got" >/dev/null; then
            [[ $got != *"$first"* && $got != *"$second"* ]] || fail "raw view word in snapshot"
            return
        fi
        sleep .05
    done
    echo "FAIL  view predicate $1" >&2
    exit 1
}
first=0123456789abcdef0123456789abcdef
second=aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011
a=$(printf %s "$first" | sha256sum | cut -d' ' -f1)
b=$(printf %s "$second" | sha256sum | cut -d' ' -f1)
tmux -S "$s" -f /dev/null new-session -d -s studio /bin/cat
tmux -S "$s" new-window -d -t studio:1 /bin/cat
"$bin" -S "$s" snapshot | jq -e 'has("views") | not' >/dev/null
expect 'length==0'
[[ ! -e "$XDG_STATE_HOME" ]] || fail "observation wrote to the state folder"
start shared "$(pin %0)" "$first"
expect 'length==1 and .[0].word_hash==$a and .[0].pin.pane==0'
start private "$(pin %1)" "$second" --own-window
expect 'length==2 and any(.[]; .word_hash==$b and .pin.pane==1)'
"$bin" -S "$v" snapshot --views --clients | jq -e '.views==[]' >/dev/null
for bad in "$first" 1234 ABCDEF0123456789abcdef0123456789 "${second}0"; do
    start refused "$(pin %1)" "$bad"
    for _ in {1..60}; do
        tmux -S "$v" has-session -t '=refused' 2>/dev/null || break
        sleep .05
    done
    if tmux -S "$v" has-session -t '=refused' 2>/dev/null; then echo 'unexpected attachment'; exit 1; fi
done
expect 'length==2 and any(.[]; .word_hash==$a and .pin.pane==0)'
tmux -S "$s" select-window -t studio:1
expect 'length==2 and all(.[]; .pin.pane==1)'
for name in private shared; do
    pid=$(tmux -S "$v" display-message -pt "=$name:" '#{pane_pid}')
    kill -KILL "$pid"
    if [[ $name == private ]]; then expect 'length==1 and .[0].word_hash==$a'; else expect 'length==0'; fi
done
ledger="$XDG_STATE_HOME/kovan/views-v1.json"
[[ -s "$ledger" && -r "$ledger" ]] || fail "view ledger missing"
if grep -F -e "$first" -e "$second" "$ledger" >/dev/null; then fail "raw view word persisted"; fi
chmod 644 "$ledger"
if "$bin" -S "$s" snapshot --views > "$dir/out" 2>"$dir/err"; then fail "read a public ledger"; fi
[[ ! -s "$dir/out" ]] || fail "partial JSON on error"
echo 'PASS  shared and private bindings, duplicate refusal, server isolation, switch and abrupt exit'
