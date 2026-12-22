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
    if [[ -n ${held:-} ]]; then kill -CONT "$held" 2>/dev/null || true; fi
    if [[ -n ${typing:-} ]]; then kill "$typing" 2>/dev/null || true; fi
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
# tmux resumes its own stopped children. Put the view below an inert waiter
# so it stays suspended until we explicitly resume this one test process.
tmux -S "$v" new-session -d -s private /usr/bin/env -u TMUX -u TMUX_PANE /bin/bash -c \
    '"$1" -S "$2" machine-join "$3" --interactive --own-window --view "$4" </dev/tty & echo $! > "$5"; wait "$!"' \
    view "$bin" "$s" "$(pin %1)" "$second" "$dir/viewpid"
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
private_pid=$(cat "$dir/viewpid")
parent=$(tmux -S "$v" display-message -pt '=private:' '#{pane_pid}')
[[ $(ps -o ppid= -p "$private_pid" | tr -d ' ') == "$parent" ]] || fail "wrong private view"
held=$private_pid
kill -STOP "$held"
expect 'length==1 and .[0].word_hash==$a'
kill -CONT "$held"
held=
expect 'length==2'
# For each key the private view starts tmux and waits for it for a moment (state D). It has to stay in the list: a window
# that finds its view missing locks the keyboard.
while sleep .01; do tmux -S "$v" send-keys -t '=private:' x; done &
typing=$!
looks=()
for n in 1 2 3 4; do
    for _ in {1..60}; do
        "$bin" -S "$s" snapshot --views | jq --arg b "$b" 'any(.views[]?; .word_hash==$b)'
    done > "$dir/looks$n" &
    looks+=($!)
done
wait "${looks[@]}"
kill "$typing"
wait "$typing" 2>/dev/null || true
typing=
[[ $(cat "$dir"/looks[1-4] | wc -l) -eq 240 ]] || fail "a snapshot failed while somebody typed"
! grep -q false "$dir"/looks[1-4] || fail "the view was missing in $(cat "$dir"/looks[1-4] | grep -c false) of 240 snapshots while somebody typed"
for name in private shared; do
    if [[ $name == private ]]; then
        pid=$private_pid
    else
        pid=$(tmux -S "$v" display-message -pt "=$name:" '#{pane_pid}')
    fi
    kill -KILL "$pid"
    if [[ $name == private ]]; then expect 'length==1 and .[0].word_hash==$a'; else expect 'length==0'; fi
done
if command -v python3 >/dev/null; then
    python3 -I "$(dirname "$0")/suspended_view.py" "$bin" "$s" "$(pin %1)" 11223344556677889900aabbccddeeff || [[ $? == 77 ]] ||
        fail "a suspended view"
fi
ledger="$XDG_STATE_HOME/kovan/views-v1.json"
[[ -s "$ledger" && -r "$ledger" ]] || fail "view ledger missing"
if grep -F -e "$first" -e "$second" "$ledger" >/dev/null; then fail "raw view word persisted"; fi
no_binding() {
    "$bin" -S "$s" snapshot --views | jq -e '(.panes|length)==2 and (has("views")|not)' >/dev/null ||
        fail "missing fallback to panes without bindings"
    if "$bin" -S "$s" machine-join "$(pin %0)" --interactive --view "$first" 2>"$dir/err"; then
        fail "registered a view against invalid storage"
    fi
    grep -F 'kovan:' "$dir/err" >/dev/null || fail "missing registration error"
}
chmod 644 "$ledger"
no_binding
chmod 600 "$ledger"
printf '%s' '{' > "$ledger"
no_binding
echo 'PASS  shared and private bindings, duplicate refusal, server isolation, switch and abrupt exit'
