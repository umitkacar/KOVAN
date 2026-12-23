#!/usr/bin/env bash
# kovan snapshot joins the screen with the record of the agent's hooks. Stand-in agents whose screen says nothing.
set -euo pipefail
source "$(dirname "$0")/stand-in.sh"
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-join.XXXXXX")
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
trap 'if [[ -S $socket ]]; then for s in claude codex; do tmux -S "$socket" kill-session -t "=$s" 2>/dev/null || true; done; fi' EXIT

mkdir -p "$dir/bin"
cat > "$dir/agent.sh" <<'EOF'
kovan=$1 in=$2
mkfifo "$in/pause"
exec 9<>"$in/pause"   # a pause without a process below the agent
while :; do
    for job in "$in"/*.job; do
        [ -e "$job" ] || continue
        mv "$job" "$job.now"
        . "$job.now"
        mv "$job.now" "$job.done"
    done
    read -r -t 0.02 -u 9 _
done
EOF
for agent in claude codex; do
    stand_in "$dir/bin/$agent"
    mkdir -p "$dir/$agent"
    tmux -S "$socket" -f /dev/null new-session -d -s $agent -n work -x 100 -y 30 "$dir/bin/$agent" "$dir/agent.sh" "$bin" "$dir/$agent"
done
count=0
# run AGENT TEXT: inside the agent
run() {
    count=$((count + 1))
    printf '%s\n' "$2" > "$dir/$1/$count.tmp"
    mv "$dir/$1/$count.tmp" "$dir/$1/$count.job"
    for _ in {1..200}; do [[ -e $dir/$1/$count.job.done ]] && return 0; sleep 0.02; done
    fail "the agent did not run: $2"
}
# hook AGENT EVENT [MORE JSON MEMBERS]
hook() {
    printf '{"hook_event_name":"%s"%s}' "$2" "${3:+,$3}" > "$dir/doc"
    run "$1" "\"\$kovan\" hook $1 < $dir/doc"
}
row() { "$bin" -S "$socket" snapshot --names | jq -c --arg s "$1" '.panes[]|select(.session==$s)'; }
# expect AGENT STATE SOURCE REASON
expect() {
    local got
    got=$(row "$1" | jq -r '"\(.state)\(if .work_mode then "+"+.work_mode else "" end) \(.state_source) \(.state_reason)"')
    [[ $got == "$2 $3 $4" ]] || fail "lines ${BASH_LINENO[*]}: $1 is '$got', expected '$2 $3 $4'"
}
options() { tmux -S "$socket" show-options -p -t "=claude:"; tmux -S "$socket" show-options -g; }

# Without a record nothing is new.
row claude | jq -e 'has("signals")|not' >/dev/null || fail "signals without a record"
for agent in claude codex; do
    screen=$(row $agent | jq -r '"\(.state) \(.state_source) \(.state_reason)"')
    [[ $screen == "unknown pane "* ]] || fail "the stand-in shows something: $screen"
    echo "${screen#unknown pane }" > "$dir/$agent.reason"
done
# by_screen AGENT: what the screen alone says
by_screen() { expect "$1" unknown pane "$(cat "$dir/$1.reason")"; }

call='"tool_name":"Bash","tool_input":{"command":"one"}'
for agent in claude codex; do
    hook $agent UserPromptSubmit
    expect $agent working hook hook_turn_open
    hook $agent PreToolUse '"tool_use_id":"a"'
    expect $agent working hook hook_turn_open
    hook $agent PermissionRequest "$call"
    expect $agent blocked hook hook_question_open
    # A second look does not end a question, and reading writes nothing.
    before=$(options)
    expect $agent blocked hook hook_question_open
    [[ $(options) == "$before" ]] || fail "snapshot wrote to the pane"
    # The end of another tool is no answer.
    hook $agent PostToolUse '"tool_use_id":"b","tool_name":"Bash","tool_input":{"command":"other"}'
    expect $agent blocked hook hook_question_open
    hook $agent PostToolUse '"tool_use_id":"a",'"$call"
    expect $agent working hook hook_turn_open
    hook $agent Interrupt
    by_screen $agent
done

# The facts stay beside the state, and none of them holds a text.
hook claude UserPromptSubmit '"prompt":"PLANTED"'
hook claude PermissionRequest '"agent_id":"PLANTED",'"$call"
row claude > "$dir/row.json"
jq -e '.state=="blocked" and ([.signals[]|"\(.signal)/\(.source)/\(.confidence)"]==["working/hook/direct","approval/hook/direct","unknown/screen/none"])
    and (.signals|all(.at_ms<=now*1000+1000 and .at_ms>now*1000-60000))' "$dir/row.json" >/dev/null || fail "$(cat "$dir/row.json")"
if grep -q PLANTED "$dir/row.json"; then fail "private text"; fi

# An old question keeps its own time, and the answer of another sub-agent does not close it.
sleep 1.2
hook claude PostToolUse '"agent_id":"other",'"$call"
tmux -S "$socket" set-option -wt "=claude:" synchronize-panes on
row claude | jq -e '.state=="blocked" and .synchronized==true and (.captured_ms-.evidence_ms)>=1200
    and .evidence_ms==(.signals[]|select(.signal=="approval").at_ms) and all(.signals[]; .at_ms<=now*1000)' >/dev/null || fail "$(row claude)"
tmux -S "$socket" set-option -wt "=claude:" synchronize-panes off
row claude | jq -e '.synchronized==false and (.signals|length)==3' >/dev/null || fail "$(row claude)"

# A sub-agent that is still there can still ask. A shell in the background cannot.
hook claude Stop '"background_tasks":[{"type":"subagent"}]'
expect claude blocked hook hook_question_open
hook claude SubagentStop '"agent_id":"PLANTED"'
expect claude working+background hook hook_background_work

# An open tool says since when, and what runs for it. Two readings show whether it works.
hook claude UserPromptSubmit
run claude 'sleep 60 & server=$!'
sleep 0.3
hook claude PreToolUse '"tool_use_id":"t",'"$call"
tool() { row claude | jq -c '[.signals[]|select(.signal=="tool")]'; }
jq -e 'length==1 and .[0].source=="hook" and .[0].processes==0 and .[0].cpu_ms==0' <<<"$(tool)" >/dev/null || fail "$(tool)"
since=$(jq '.[0].at_ms' <<<"$(tool)")
run claude 'sleep 60 & child=$!'
jq -e '.[0].processes==1 and .[0].cpu_ms<=20' <<<"$(tool)" >/dev/null || fail "asleep: $(tool)"
run claude 'kill $child; wait $child 2>/dev/null; (while :; do :; done) & child=$!'
sleep 0.4
one=$(jq '.[0].cpu_ms' <<<"$(tool)")
sleep 0.4
two=$(jq '.[0].cpu_ms' <<<"$(tool)")
[[ $one -gt 0 && $two -gt $one ]] || fail "at work: $one, then $two"
[[ $(jq '.[0].at_ms' <<<"$(tool)") -ge $((since - 5)) && $(jq '.[0].at_ms' <<<"$(tool)") -le $((since + 5)) ]] || fail "the start moved"
run claude 'kill $child $server; wait $child $server 2>/dev/null; :'
hook claude PostToolUse '"tool_use_id":"t",'"$call"
[[ $(tool) == "[]" ]] || fail "$(tool)"

# Claude counts its tasks. The count holds while something runs below the agent.
run claude 'sleep 60 & child=$!'
hook claude Stop '"background_tasks":[{"type":"shell"}]'
expect claude working+background hook hook_background_work
run claude 'kill $child; wait $child 2>/dev/null; :'
by_screen claude

# Codex leaves a command running and never says when it ends.
hook codex UserPromptSubmit
run codex 'sleep 61 & server=$!'
sleep 0.3
hook codex PreToolUse '"tool_use_id":"b"'
run codex 'sleep 60 & child=$!'
hook codex Stop
expect codex working+background hook hook_background_work
run codex 'kill $child; wait $child 2>/dev/null; :'
by_screen codex   # the older server is not the command
sleep 0.3
run codex 'sleep 60 & child=$!'
expect codex unknown hook hook_background_not_certain

# A record from a time that still lies ahead says nothing.
real=$(tmux -S "$socket" show-options -pqv -t "=codex:" @kovan-hook)
tmux -S "$socket" set-option -p -t "=codex:" @kovan-hook "$(echo "$real" | sed 's|^2/[0-9]*/|2/99999999999999/|')"
by_screen codex
tmux -S "$socket" set-option -p -t "=codex:" @kovan-hook "$real"
expect codex unknown hook hook_background_not_certain

# Text of somebody else in the option neither breaks the reading nor says anything.
tmux -S "$socket" set-option -p -t "=claude:" @kovan-hook $'2/2/claude\x1f\n%0 done'
by_screen claude
row claude | jq -e 'has("signals")|not' >/dev/null || fail "a foreign record was used"
[[ $("$bin" -S "$socket" snapshot | jq '.panes|length') -eq 2 ]] || fail "a row is lost"
echo 'PASS  joined states, open questions, background work, times, privacy, no write and foreign records'
