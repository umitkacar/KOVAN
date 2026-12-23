#!/usr/bin/env bash
# kovan timeline: the changes of state of one agent, told by its own hooks. A stand-in agent on a private server.
set -euo pipefail
source "$(dirname "$0")/stand-in.sh"
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-time.XXXXXX")
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=work" 2>/dev/null || true; fi' EXIT

mkdir -p "$dir/bin" "$dir/in"
cat > "$dir/agent.sh" <<'EOF'
kovan=$1 in=$2
[ -p "$in/pause" ] || mkfifo "$in/pause"
exec 9<>"$in/pause"
while [ ! -e "$in/stop" ]; do
    for job in "$in"/*.job; do
        [ -e "$job" ] || continue
        mv "$job" "$job.now"
        . "$job.now"
        mv "$job.now" "$job.done"
    done
    read -r -t 0.02 -u 9 _
done
EOF
stand_in "$dir/bin/claude"
# A shell with job control stays in the pane when the agent ends.
tmux -S "$socket" -f /dev/null new-session -d -s work -x 100 -y 30 /bin/bash --norc --noprofile -i
start_agent() {
    tmux -S "$socket" send-keys -t '=work:' "$dir/bin/claude $dir/agent.sh '$bin' $dir/in" Enter
}
count=0
run() {
    count=$((count + 1))
    printf '%s\n' "$1" > "$dir/in/$count.tmp"
    mv "$dir/in/$count.tmp" "$dir/in/$count.job"
    for _ in {1..200}; do [[ -e $dir/in/$count.job.done ]] && return 0; sleep 0.02; done
    fail "the agent did not run: $1"
}
# hook EVENT [MORE JSON MEMBERS]
hook() {
    printf '{"hook_event_name":"%s"%s}' "$1" "${2:+,$2}" > "$dir/doc"
    run "\"\$kovan\" hook claude < $dir/doc"
}
pin() { tmux -S "$socket" display-message -p -t '=work:' '#{pid}.#{start_time}.#{s/^.//:session_id}.#{s/^.//:window_id}.#{s/^.//:pane_id}.#{pane_pid}'; }
timeline() { "$bin" -S "$socket" timeline "$(pin)" --json; }
words() { jq -r '[.segments[]|.primary+(if .cause then ":"+.cause else "" end)+(if .open then "+" else "" end)]|join(" ")' <<<"$1"; }

start_agent
run ':'
# Nothing is told yet: one segment, and no guess.
[[ $(words "$(timeline)") == "unknown:not_recorded+" ]] || fail "$(timeline)"

call='"tool_name":"Bash","tool_input":{"command":"PLANTED"}'
hook SessionStart '"source":"startup"'
hook UserPromptSubmit '"prompt":"PLANTED"'
hook PreToolUse '"tool_use_id":"a",'"$call"
hook PermissionRequest "$call"
sleep 0.3
hook PostToolUse '"tool_use_id":"a",'"$call"
hook Stop '"background_tasks":[{"type":"shell","command":"PLANTED"}]'
before=$(tmux -S "$socket" show-options -p -t '=work:')
now=$(timeline)
[[ $(tmux -S "$socket" show-options -p -t '=work:') == "$before" ]] || fail "reading changed the pane"
[[ $(words "$now") == "unknown:not_recorded idle working approval working background+" ]] || fail "$now"
if grep -q PLANTED <<<"$now$before"; then fail "private text"; fi
jq -e --arg pin "$(pin)" '.version==1 and ([.pin.server,.pin.started,.pin.session,.pin.window,.pin.pane,.pin.pid]|map(tostring)|join("."))==$pin
    and (.segments as $s | all(range(1;$s|length); $s[.].first_ms==$s[.-1].last_ms))
    and .segments[-1].last_ms==.captured_ms and .captured_ms<=now*1000+1000 and .captured_ms>now*1000-20000
    and all(.segments[]; .last_ms>=.first_ms)
    and (.segments[3]|.ended_by=="tool_ended" and .last_ms-.first_ms>=300 and .source=="hook" and .confidence=="direct")' <<<"$now" >/dev/null || fail "$now"

# Ten hooks at once: the log has the change once, and the record and the log agree.
run "for i in 1 2 3 4 5 6 7 8 9 10; do echo '{\"hook_event_name\":\"UserPromptSubmit\"}' | \"\$kovan\" hook claude & done; wait"
[[ $(words "$(timeline)") == "unknown:not_recorded idle working approval working background working+" ]] || fail "$(timeline)"

# Foreign text in the option is no log, and does not stop the next event from starting one.
tmux -S "$socket" set-option -p -t '=work:' @kovan-timeline $'1/2 x\n#{pid}'
[[ $(words "$(timeline)") == "unknown:not_recorded+" ]] || fail "$(timeline)"
hook Stop '"background_tasks":[]'
[[ $(words "$(timeline)") == "unknown:not_recorded done+" ]] || fail "$(timeline)"

# So does a time that still lies ahead, in either of the two.
for option in @kovan-hook @kovan-timeline; do
    ahead=$(tmux -S "$socket" show-options -pqv -t '=work:' $option | sed -E 's/[0-9]{5,}/99999999999999/g; s/\/[0-9]+\.99999999999999\//\/1.1\//')
    tmux -S "$socket" set-option -p -t '=work:' $option "$ahead"
    hook UserPromptSubmit
    [[ $(words "$(timeline)") == *"working+" ]] || fail "$option: $(timeline)"
    if tmux -S "$socket" show-options -p -t '=work:' | grep -q 99999999999999; then fail "a time ahead stays"; fi
    hook Stop '"background_tasks":[]'
done

# And a sleep that the computer never had. It would hide each real one.
honest=$(tmux -S "$socket" show-options -pqv -t '=work:' @kovan-timeline)
tmux -S "$socket" set-option -p -t '=work:' @kovan-timeline "$(sed -E 's|^(1/[0-9.]+/[01]/[0-9]+)/[0-9]+/|\1/99999999999999/|' <<<"$honest")"
[[ $(words "$(timeline)") == "unknown:not_recorded+" ]] || fail "$(timeline)"
hook UserPromptSubmit
[[ $(words "$(timeline)") == "unknown:not_recorded working+" ]] || fail "$(timeline)"
[[ $(tmux -S "$socket" show-options -pqv -t '=work:' @kovan-timeline | cut -d/ -f5) -lt 9999999999999 ]] || fail "a sleep ahead stays"

# And a first change from before the agent began. The next event shows at once.
honest=$(tmux -S "$socket" show-options -pqv -t '=work:' @kovan-timeline)
tmux -S "$socket" set-option -p -t '=work:' @kovan-timeline "$(sed -E 's|/[a-z][0-9]+[a-z]?([^/]*)$|/w5\1|' <<<"$honest")"
[[ $(words "$(timeline)") == "unknown:not_recorded+" ]] || fail "$(timeline)"
hook Stop '"background_tasks":[]'
[[ $(words "$(timeline)") == "unknown:not_recorded done+" ]] || fail "$(timeline)"

# A second agent in the same pane has nothing of the first one.
old=$(jq .process.pid <<<"$(timeline)")
: > "$dir/in/stop"
for _ in {1..100}; do [[ $(tmux -S "$socket" display-message -p -t '=work:' '#{pane_current_command}') == bash ]] && break; sleep 0.05; done
mv "$dir/in/stop" "$dir/in/stopped"
start_agent
run ':'
now=$(timeline)
[[ $(words "$now") == "unknown:not_recorded+" && $(jq .process.pid <<<"$now") != "$old" ]] || fail "$now"
hook UserPromptSubmit
[[ $(words "$(timeline)") == "unknown:not_recorded working+" ]] || fail "$(timeline)"

# Another pane process, a missing pane or a wrong argument: exit 1 and no document.
good=$(pin)
for bad in "${good%.*}.1" "${good%.*.*}.99.1" 1.2.3 "" "--json"; do
    if "$bin" -S "$socket" timeline "$bad" > "$dir/out" 2> "$dir/err"; then fail "accepted: $bad"; fi
    [[ ! -s $dir/out && -s $dir/err ]] || fail "$bad: $(cat "$dir/out")"
done
echo 'PASS  segments without a hole, privacy, parallel hooks, foreign text, a second agent and no write'
