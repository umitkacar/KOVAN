#!/usr/bin/env bash
# Exercise the local workflow on a private server with two real, idle cat panes.
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-workflow.XXXXXX")
[[ $dir == /* ]] || { echo 'TMPDIR must be absolute' >&2; exit 1; }
socket="$dir/workflow.sock"
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$dir" SHELL=/bin/sh XDG_STATE_HOME="$dir/state" XDG_CONFIG_HOME="$dir/config"
mkdir -m 700 "$XDG_STATE_HOME" "$XDG_CONFIG_HOME"
if command -v flock >/dev/null && command -v timeout >/dev/null; then
    mkdir -m 700 "$XDG_STATE_HOME/kovan"
    check_lock() {
        if flock "$XDG_STATE_HOME/kovan" timeout 4 "$bin" "$@" 2>"$dir/locked"; then return 1; fi
        grep -q 'lock timed out' "$dir/locked"
    }
    check_lock cancel h1
    check_lock flow studio mail alice
    echo 'PASS  bounded wait for a contended journal and Flow'
else
    echo 'SKIP  lock contention requires flock and timeout'
fi
trap 'echo "Workflow check failed at line $LINENO" >&2' ERR
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=studio" || tmux -S "$socket" kill-session -t "=renamed"; fi' EXIT

kovan() {
    "$bin" -S "$socket" -t studio "$@"
}

src=$(tmux -S "$socket" -f /dev/null new-session -d -s studio -n design \
    -x 120 -y 32 -P -F '#{pane_id}' /bin/sh -c 'echo SCREEN-ONLY-DESIGN; exec /bin/cat')
dst=$(tmux -S "$socket" new-window -d -t studio: -n tests -P -F '#{pane_id}' \
    /bin/sh -c 'echo SCREEN-ONLY-TESTS; exec /bin/cat')

capture() {
    tmux -S "$socket" capture-pane -p -t "$1"
}

layout() {
    tmux -S "$socket" list-panes -s -t studio: \
        -F '#{window_id} #{window_active} #{pane_id} #{pane_active} #{pane_pid}'
}

check_panes() {
    [[ $(layout) == "$initial_layout" ]] || fail "workflow.sh:45"
    [[ $(capture "$src") == SCREEN-ONLY-DESIGN ]] || fail "workflow.sh:46"
    [[ $(capture "$dst") == SCREEN-ONLY-TESTS ]] || fail "workflow.sh:47"
}

for attempt in {1..80}; do
    if [[ $(capture "$src") == SCREEN-ONLY-DESIGN && $(capture "$dst") == SCREEN-ONLY-TESTS ]]; then
        break
    fi
    sleep 0.05
done
tmux -S "$socket" set-option -pt "$src" @kovan-name Design
tmux -S "$socket" set-option -pt "$dst" @kovan-name Tests
tmux -S "$socket" set-option -pt "$src" @kovan-agent codex
tmux -S "$socket" select-pane -t "$src" -T 'Action Required'
initial_layout=$(layout)
check_panes
task='Check the color contrast'
kovan task "$src" "$task"
before=$(kovan list)
jq -e --arg src "$src" --arg dst "$dst" --arg task "$task" '
    length == 2 and
    any(.[]; .id == $src and .active and .state == "blocked" and .task == $task) and
    any(.[]; .id == $dst and .task == "")
' <<<"$before" >/dev/null

kovan wait "$src" --until blocked --timeout-ms 2000 --json |
    jq -e 'any(.. | objects; .state == "blocked")' >/dev/null
rc=0
kovan wait "$src" --until working --timeout-ms 200 --json >/dev/null 2>&1 || rc=$?
[[ $rc == 124 ]] || fail "workflow.sh:75"
rc=0
kovan wait %999999 --until blocked --timeout-ms 500 --json >/dev/null 2>&1 || rc=$?
[[ $rc != 0 && $rc != 124 ]] || fail "workflow.sh:78"
[[ $(kovan list) == "$before" ]] || fail "workflow.sh:79"
check_panes

inbox() {
    local data
    data=$(kovan inbox --json) || return 1
    [[ $data != *SCREEN-ONLY-* ]] || { echo 'Inbox leaked pane output' >&2; return 1; }
    printf '%s\n' "$data"
}

inbox | jq -e 'any(.items[] | .. | objects; .state == "blocked")' >/dev/null
transfer=$(kovan handoff "$src" "$dst" --note "Verify both themes" --json)
id=$(jq -er '.id | select(type == "string" and length > 0)' <<<"$transfer")
inbox | jq -e --arg id "$id" '[.items[] | select(.id == $id)] | length == 1' >/dev/null
kovan history --json | jq -e --arg id "$id" 'any(.[]; .id == $id)' >/dev/null
[[ $(kovan list) == "$before" ]] || fail "workflow.sh:94"
check_panes

kovan accept "$id" --json | jq -e --arg id "$id" '.id == $id' >/dev/null
after=$(kovan list)
jq -e --arg dst "$dst" --arg task "$task" 'any(.[]; .id == $dst and .task == $task)' \
    <<<"$after" >/dev/null
inbox | jq -e --arg id "$id" 'all(.items[]; .id != $id)' >/dev/null
accepted=$(kovan history --json)
jq -e --arg id "$id" 'any(.[]; .id == $id)' <<<"$accepted" >/dev/null
check_panes
if kovan accept "$id" --json >/dev/null 2>&1; then
    echo 'The same handoff was accepted twice' >&2
    exit 1
fi
[[ $(kovan history --json) == "$accepted" && $(kovan list) == "$after" ]] || fail "workflow.sh:109"
check_panes
echo 'PASS  waits, timeout, missing pane, inbox privacy, handoff, history, one-time acceptance and focus'

reject() {
    if "$@" >/dev/null 2>&1; then
        echo "Unexpected success from $1 $2" >&2
        exit 1
    fi
}
journal="$XDG_STATE_HOME/kovan/handoffs.json"
python3 - "$journal" <<'PY'
import os, stat, sys
file = sys.argv[1]
assert stat.S_IMODE(os.stat(file).st_mode) == 0o600
assert stat.S_IMODE(os.stat(os.path.dirname(file)).st_mode) == 0o700
assert "SCREEN-ONLY" not in open(file).read()
PY
reject kovan restore "$id" "$dst"
reject kovan handoff "$src" "$dst" --note "Occupied"
kovan task --clear "$dst"
reject kovan handoff "$src" "$dst" --note $'two\nlines'
reject kovan handoff "$src" "$dst" --note "Bad stage" --stage publish
new=$(kovan handoff "$src" "$dst" --note "INTERNAL-NOTE" --stage verify --json |
    jq -er 'select(.stage == "verify") | .id')
[[ $(inbox) != *INTERNAL-NOTE* ]] || fail "workflow.sh:134"
"$bin" -S "$socket" inbox --all --json > "$dir/studio.json"
reject kovan handoff "$src" "$dst" --note "Duplicate"
reject kovan inbox --all
"$bin" -S "$socket" -t other history --json | jq -e 'length==0' >/dev/null
tmux -S "$socket" rename-session -t '=studio' renamed
"$bin" -S "$socket" inbox --all --json |
    jq -e --arg id "$new" 'any(.items[]; .session=="renamed" and .id==$id)' >/dev/null
tmux -S "$socket" rename-session -t '=renamed' studio
kovan task "$dst" 'Assigned elsewhere'
reject kovan accept "$new"
kovan list | jq -e --arg dst "$dst" 'any(.[]; .id == $dst and .task == "Assigned elsewhere")' >/dev/null
kovan cancel "$new" --json | jq -e '.state == "cancelled"' >/dev/null
reject kovan accept "$new"
kovan task --clear "$dst"

new=$(kovan handoff "$src" "$dst" --note "Race" --json | jq -er '.id')
kovan accept "$new" >"$dir/first" 2>&1 & a=$!
kovan accept "$new" >"$dir/second" 2>&1 & b=$!
wins=0
if wait "$a"; then wins=$((wins + 1)); fi
if wait "$b"; then wins=$((wins + 1)); fi
[[ $wins == 1 ]] || fail "workflow.sh:156"
kovan history "$new" --json | jq -e 'length == 1 and .[0].state == "accepted"' >/dev/null
check_panes
echo 'PASS  private storage, stages, conflict, cancellation, concurrent acceptance and no note in inbox'

kovan task --clear "$dst"
if [[ $EUID != 0 ]]; then
    chmod 500 "$XDG_STATE_HOME/kovan"
    reject kovan restore "$id" "$dst"
    chmod 700 "$XDG_STATE_HOME/kovan"
    kovan list | jq -e --arg dst "$dst" 'any(.[]; .id==$dst and .task=="")' >/dev/null
fi
stale=$(kovan handoff "$src" "$dst" --note "Survive restart" --json | jq -er '.id')
tmux -S "$socket" kill-session -t "=studio"
kovan history "$stale" --json | jq -e '.[0] | has("note") | not' >/dev/null
kovan history "$stale" --notes --json | jq -e '.[0].note == "Survive restart"' >/dev/null
kovan history "$stale" --json --notes | jq -e '.[0].note == "Survive restart"' >/dev/null
socket="$dir/second.sock"
fresh=$(tmux -S "$socket" -f /dev/null new-session -d -s studio -P -F '#{pane_id}' /bin/cat)
same_id=$(tmux -S "$socket" new-window -d -t studio: -P -F '#{pane_id}' /bin/cat)
[[ $same_id == "$dst" ]] || fail "workflow.sh:176"
reject kovan accept "$stale"
"$bin" cancel "$stale" --json | jq -e '.state=="cancelled"' >/dev/null
"$bin" -S "$socket" inbox --all --json | jq -e '.complete and .items == []' >/dev/null
kovan restore "$id" "$fresh" --json |
    jq -e --arg id "$id" '.state == "restored" and .parent == $id' >/dev/null
kovan list | jq -e --arg task "$task" --arg id "$fresh" 'any(.[]; .id==$id and .task==$task)' >/dev/null
reject kovan restore "$id" "$fresh"
extra=$(tmux -S "$socket" new-window -d -t studio: -P -F '#{pane_id}' /bin/cat)
pending=$(kovan handoff "$fresh" "$extra" --note "Pending restore" --json | jq -er '.id')
reject kovan restore "$pending" "$same_id"
kovan cancel "$pending" --json | jq -e '.state == "cancelled"' >/dev/null
reject kovan restore "$pending" "$same_id"
dup=$(kovan handoff "$fresh" "$extra" --note "Occupied by request" --json | jq -er '.id')
reject kovan restore "$id" "$extra"
kovan cancel "$dup" --json >/dev/null
kovan list | jq -e --arg id "$same_id" 'any(.[]; .id==$id and .task=="")' >/dev/null
kovan task "$same_id" "Check <totals> & receipts"
kovan task --clear "$fresh"
kovan handoff "$same_id" "$fresh" --note "Second snapshot" --stage decide >/dev/null
"$bin" -S "$socket" inbox --all --json > "$dir/lab.json"
"$bin" fleet "studio=$dir/studio.json" "lab=$dir/lab.json" --html > "$dir/overview.html"
grep -q 'Check &lt;totals&gt; &amp; receipts' "$dir/overview.html"
grep -q '<h2>studio</h2>' "$dir/overview.html"
grep -q 'scope=all' "$dir/overview.html"
grep -Eq 'age_ms=[0-9]+ · needs_review=false' "$dir/overview.html"
kovan inbox --json > "$dir/session.json"
"$bin" fleet "local=$dir/session.json" > "$dir/session.txt"
grep -q 'scope=session' "$dir/session.txt"
grep -Eq 'age_ms=[0-9]+ · needs_review=false' "$dir/session.txt"
grep -q 'verify' "$dir/overview.html"
grep -q 'decide' "$dir/overview.html"
grep -q '<h2>lab</h2>' "$dir/overview.html"
if grep -Eq 'INTERNAL-NOTE|SCREEN-ONLY|Second snapshot' "$dir/overview.html"; then exit 1; fi
reject "$bin" fleet "lab=$dir/lab.json" "lab=$dir/studio.json"
echo "PASS  two server exports, unique labels, escaped HTML and no notes"
# A retained exit has a typed state. A vanished pane must not match it.
retained=$(tmux -S "$socket" new-window -d -t studio: -P -F '#{pane_id}' /bin/sh -c 'while [ ! -e "$HOME/release" ]; do sleep .05; done')
tmux -S "$socket" set-option -pt "$retained" remain-on-exit on
touch "$HOME/release"
kovan wait "$retained" --until down --timeout-ms 2000 --json |
    jq -e '.matched and .state=="down"' >/dev/null
reject "$bin" -S "$socket" -t stu wait "$retained" --until down --timeout-ms 1000
echo 'PASS  retained exit and exact session targeting'
printf '{' > "$journal"
reject kovan history --json
reject kovan handoff "$fresh" "$same_id" --note "Preserve history"
[[ $(cat "$journal") == '{' ]] || fail "workflow.sh:223"
echo 'PASS  offline history, stale target on a second server, restore to empty pane and corrupt journal refusal'
