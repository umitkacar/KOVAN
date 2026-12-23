#!/usr/bin/env bash
# Requires bash, jq, tmux and a built Kovan binary. Run from the project root.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-./target/debug/kovan}
source "$(dirname "$0")/test-root.sh"
test_root kv-smoke
# The sidebar saves the layout: into this folder, not into that of the person who runs the test.
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh
name="kovan-smoke-$$-${RANDOM}-${RANDOM}"
session="smoke-$$"
trap 'echo "Smoke test failed at line $LINENO" >&2' ERR

printf 'Ready\n' | "$bin" classify --agent codex --title 'Action Required' |
    jq -e '.state == "blocked"' >/dev/null

# Give the original pane a visible sentinel. Any stray typed text will echo.
pane=$(tmux -L "$name" -f /dev/null new-session -d -P -F '#{pane_id}' \
    -s "$session" -x 140 -y 35 'printf "original-pane\n"; exec /bin/cat')
trap 'tmux -L "$name" kill-session -t "=$session"' EXIT

contents() {
    tmux -L "$name" capture-pane -p -t "$1"
}

wait_for_text() {
    local attempt
    for ((attempt = 0; attempt < 100; attempt++)); do
        if [[ $(contents "$1") == *"$2"* ]]; then
            return 0
        fi
        sleep 0.05
    done
    echo "Missing '$2' in test pane $1" >&2
    contents "$1" >&2
    return 1
}

wait_for_text "$pane" original-pane
pid=$(tmux -L "$name" display-message -p -t "$pane" '#{pane_pid}')
"$bin" -L "$name" list | jq -e --arg id "$pane" \
    'length == 1 and .[0].id == $id and .[0].state == "unknown" and .[0].agent == null
        and .[0].kind == "terminal" and .[0].detail == "terminal process"' >/dev/null

tmux -L "$name" set-option -p -t "$pane" @kovan-agent codex
tmux -L "$name" set-option -p -t "$pane" @kovan-name 'Test agent'
tmux -L "$name" select-pane -t "$pane" -T 'Action Required'
assert_agent() {
    "$bin" -L "$name" list | jq -e --arg id "$pane" '
        length == 1 and (.[0] |
            .id == $id and .name == "Test agent" and .agent == "codex" and .kind == "agent"
            and .state == "blocked" and .active == true)
    ' >/dev/null
}
assert_agent

sidebar_id() {
    tmux -L "$name" list-panes -t "$session" -F '#{pane_id} #{@kovan-sidebar} #{pane_left}' |
        awk '$2 == "1" && $3 == "0" { print $1 }'
}
tmux -L "$name" set-option -w -t "$session" remain-on-exit on
"$bin" -L "$name" open
side=$(sidebar_id)
[[ -n $side && $side != "$pane" ]] || fail
wait_for_text "$side" 'Test agent'
"$bin" -L "$name" open
[[ $(sidebar_id) == "$side" ]] || fail
[[ $(tmux -L "$name" display-message -p -t "$pane" \
    '#{window_panes} #{pane_active} #{pane_pid}') == "2 1 $pid" ]] || fail
assert_agent
[[ $(contents "$pane") == original-pane ]] || fail
wait_for_text "$side" 'NEEDS YOU'
[[ $(tmux -L "$name" show-options -p -v -t "$side" remain-on-exit) == off ]] || fail
[[ $(tmux -L "$name" show-options -w -v -t "$session" remain-on-exit) == on ]] || fail
start=${EPOCHREALTIME:-}
tmux -L "$name" select-pane -t "$pane" -T '⠋ running'
wait_for_text "$side" WORKING
if [[ -n $start ]]; then
    awk -v start="$start" -v end="$EPOCHREALTIME" 'BEGIN {printf "Title to visible row (includes polling): %.1f ms\n", (end-start)*1000}'
fi
tmux -L "$name" select-pane -t "$pane" -T 'ambiguous'
wait_for_text "$side" UNKNOWN
[[ $(contents "$pane") == original-pane ]] || fail
# NO_COLOR of whoever opens the sidebar counts, also on a server that began without it. The words and marks stay.
coloured() { tmux -L "$name" capture-pane -e -p -t "$side" | grep -E $'\x1b\\[([0-9]+;)*(3[0-8]|4[0-8]|9[0-7])[;m]' >/dev/null; }
coloured || fail "the sidebar has no colour to lose"
reopen() {
    tmux -L "$name" send-keys -t "$side" q
    for ((attempt = 0; attempt < 100; attempt++)); do [[ -z $(sidebar_id) ]] && break; sleep 0.05; done
    NO_COLOR=$1 "$bin" -L "$name" open
    side=$(sidebar_id)
    wait_for_text "$side" 'Test agent'
    wait_for_text "$side" UNKNOWN
}
reopen 1
if coloured; then fail "NO_COLOR did not reach the sidebar"; fi
# And the other way: a server that has NO_COLOR, opened by somebody who wants colours.
tmux -L "$name" set-environment -g NO_COLOR 1
reopen ''
coloured || fail "the colours did not come back"
echo 'PASS  whoever opens a sidebar decides about its colours'
echo 'PASS  classification, isolated tmux, sidebar transitions, idempotence, focus and original pane'
