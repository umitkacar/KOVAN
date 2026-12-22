#!/usr/bin/env bash
# Run the real CLI from two different panes with no inherited live socket.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-state.XXXXXX")
socket="$dir/session.sock"
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$dir" SHELL=/bin/sh
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=states"; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s states -n first -x 128 -y 35 /bin/cat
pane=$(tmux -S "$socket" new-window -d -n second -P -F '#{pane_id}' /bin/sh -c '
    "$1" report claude blocked || exit 1
    echo READY
    while [ ! -f "$2/continue" ]; do sleep 0.1; done
    "$1" report clear || exit 1
    echo CLEARED
    exec /bin/cat
' kovan-report "$bin" "$dir")
wait_line() {
    for try in {1..80}; do
        if tmux -S "$socket" capture-pane -pt "$pane" | grep -q "^$1$"; then return 0; fi
        sleep 0.05
    done
    echo "Timed out waiting for $1" >&2
    return 1
}
wait_line READY
for lang in en tr; do
    expected='NEEDS YOU'
    if [[ $lang == tr ]]; then expected="SİZİ BEKLİYOR"; fi
    result=$(KOVAN_LANGUAGE="$lang" "$bin" -S "$socket" wait "$pane" --until blocked --timeout-ms 2000)
    [[ $result == "$pane $expected" ]] || fail "wait label: $result"
    rc=0
    result=$(KOVAN_LANGUAGE="$lang" "$bin" -S "$socket" wait "$pane" --until idle --timeout-ms 500 2>&1) || rc=$?
    [[ $rc == 124 && $result == *"last observation: $expected,"* ]] || fail "timeout label: $rc $result"
    KOVAN_LANGUAGE="$lang" "$bin" -S "$socket" wait "$pane" --until blocked --timeout-ms 2000 --json |
        jq -e '.matched and .state=="blocked"' >/dev/null || fail "wait JSON"
done
report=$(tmux -S "$socket" show-options -pqv -t "$pane" @kovan-report)
[[ $report == */claude/blocked ]] || fail
"$bin" -S "$socket" list | jq -e --arg p "$pane" --arg report "$report" '
    any(.[]; .id==$p and .report==$report)
' >/dev/null
tmux -S "$socket" copy-mode -t "$pane"
"$bin" -S "$socket" -t states list | jq -e --arg p "$pane" '
    length==2 and any(.[]; .id==$p and .state=="blocked" and .agent=="claude" and .detail=="pane_report")
' >/dev/null
"$bin" -S "$socket" -t states list | jq -e --arg p "$pane" '
    any(.[]; .id==$p and .attention==true) and
    any(.[]; .id!=$p and .attention==false)
' >/dev/null
"$bin" -S "$socket" -t states next
[[ $(tmux -S "$socket" display-message -pt states: '#{pane_id}') == "$pane" ]] || fail
tmux -S "$socket" send-keys -t "$pane" -X cancel
touch "$dir/continue"
wait_line CLEARED
"$bin" -S "$socket" list | jq -e --arg p "$pane" '
    any(.[]; .id==$p and has("report") and .report==null)
' >/dev/null
"$bin" -S "$socket" list | jq -e --arg p "$pane" 'any(.[]; .id==$p and .state=="unknown")' >/dev/null
tmux -S "$socket" set-option -pt "$pane" @kovan-report '1000/claude/working'
"$bin" -S "$socket" list | jq -e --arg p "$pane" 'any(.[]; .id==$p and .state=="unknown")' >/dev/null
if "$bin" -S "$socket" report codex working 2>/dev/null; then exit 1; fi
# A fresh sidebar marks an explicit completion only while it is unfocused.
tmux -S "$socket" set-option -pt "$pane" @kovan-report "$(date +%s)000/claude/done"
"$bin" -S "$socket" list | jq -e --arg p "$pane" '
    any(.[]; .id==$p and .state=="done" and .attention==false)
' >/dev/null
tmux -S "$socket" select-window -t states:first
"$bin" -S "$socket" list | jq -e --arg p "$pane" '
    any(.[]; .id==$p and .state=="done" and .attention==true)
' >/dev/null

for state in waiting paused; do
    pane=$(tmux -S "$socket" new-window -d -P -F '#{pane_id}' /bin/sh -c '
        "$1" report codex "$2" || exit 1
        echo PUBLISHED
        tmux wait-for "finish-$2"
    ' kovan-report "$bin" "$state")
    wait_line PUBLISHED
    if [[ $state == waiting ]]; then legacy=working; else legacy=blocked; fi
    for want in "$state" "$legacy"; do
        "$bin" -S "$socket" wait "$pane" --until "$want" --timeout-ms 2000 --json |
            jq -e --arg want "$want" '.matched and .state==$want' >/dev/null || fail "wait $want"
    done
    "$bin" -S "$socket" snapshot | jq -e --argjson p "${pane#%}" --arg legacy "$legacy" '
        any(.panes[]; .pin.pane==$p and .state==$legacy and .pane_state==$legacy and .state_source=="report"
        and (if $legacy=="working" then .work_mode=="waiting" else .state_reason=="pane_report_paused" end))
    ' >/dev/null || fail "snapshot $state"
    "$bin" -S "$socket" inbox --all --json > "$dir/export.json"
    "$bin" fleet "local=$dir/export.json" > "$dir/fleet"
    if [[ $state == waiting ]]; then
        jq -e '.working==1' "$dir/export.json" >/dev/null
        grep -Fq '1 working' "$dir/fleet"
    else
        jq -e --arg p "$pane" 'any(.items[]; .id==$p and .state=="blocked")' "$dir/export.json" >/dev/null
        grep -F " $pane " "$dir/fleet" | grep -q blocked
    fi
    tmux -S "$socket" wait-for -S "finish-$state"
done

# A new foreground job must not inherit a recent report from the same shell.
if [[ $(uname) == Linux ]]; then
    pane=$(tmux -S "$socket" new-window -d -P -F '#{pane_id}' /bin/sh -c '
        "$1" report claude blocked || exit 1
        echo REPORTED
        tmux wait-for start-job
        set -m
        sleep 300
        :
    ' kovan-job "$bin")
    wait_line REPORTED
    "$bin" -S "$socket" list | jq -e --arg p "$pane" '
        any(.[]; .id==$p and .state=="blocked" and .detail=="pane_report")' >/dev/null || fail "shell report"
    tmux -S "$socket" wait-for -S start-job
    for _ in {1..100}; do
        [[ $(tmux -S "$socket" display-message -pt "$pane" '#{pane_current_command}') == sleep ]] && break
        sleep .05
    done
    [[ $(tmux -S "$socket" display-message -pt "$pane" '#{pane_current_command}') == sleep ]] || fail "sleep did not start"
    "$bin" -S "$socket" list | jq -e --arg p "$pane" '
        any(.[]; .id==$p and .state=="unknown" and .state_source!="report")' >/dev/null || fail "new job inherited report"
    "$bin" -S "$socket" snapshot | jq -e --argjson p "${pane#%}" '
        any(.panes[]; .pin.pane==$p and .state_source!="report" and .captured_ms==.evidence_ms)' >/dev/null ||
        fail "snapshot retained stale evidence"
fi
# Job control gives each command its own foreground group. A shell builtin
# keeps the returning shell in the foreground while the report is read.
inner='set -m
"$1" report codex done || exit 1
echo NESTED
read -r line'
pane=$(tmux -S "$socket" new-window -d -P -F '#{pane_id}' /bin/sh -c '
    set -m
    /bin/sh -c "$1" inner "$2"
    :
' outer "$inner" "$bin")
wait_line NESTED
lost=0
check_done() {
    "$bin" -S "$socket" list | jq -e --arg p "$pane" '
        any(.[]; .id==$p and .state=="done" and .detail=="pane_report")' >/dev/null ||
        { echo "lost report: $1" >&2; lost=1; }
}
check_done nested
printf '%s\n' '"$1" report codex done' > "$dir/report-last.sh"
pane=$(tmux -S "$socket" new-window -d -P -F '#{pane_id}' /bin/sh -c '
    set -m
    /bin/sh "$1" "$2" || exit 1
    echo RETURNED
    set +m
    tmux wait-for next-job
    set -m
    sleep 300
    :
' outer "$dir/report-last.sh" "$bin")
wait_line RETURNED
check_done script
tmux -S "$socket" wait-for -S next-job
for _ in {1..100}; do
    [[ $(tmux -S "$socket" display-message -pt "$pane" '#{pane_current_command}') == sleep ]] && break
    sleep .05
done
[[ $(tmux -S "$socket" display-message -pt "$pane" '#{pane_current_command}') == sleep ]] || fail "next job did not start"
"$bin" -S "$socket" list | jq -e --arg p "$pane" '
    any(.[]; .id==$p and .state=="unknown" and .state_source!="report")' >/dev/null || fail "next job inherited script report"
[[ $lost == 0 ]] || fail "returning shell lost a successful report"
echo 'PASS  pane report, nested shell, script exit, process binding, waiting, paused, focus, clearing, expiration and caller scope'
