#!/usr/bin/env bash
# kovan hook on a private server: a stand-in agent calls it the way Claude Code and Codex do.
set -euo pipefail
source "$(dirname "$0")/stand-in.sh"
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-hook.XXXXXX")
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
"$bin" --version > /dev/null   # macOS looks at a program that it has never run for a second, and a hook has less
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=hook" 2>/dev/null || true; fi' EXIT

# The agent is a bash under the name "claude". It runs each file that appears in its folder as one hook.
mkdir -p "$dir/bin" "$dir/in"
stand_in "$dir/bin/claude"
cat > "$dir/agent.sh" <<'EOF'
kovan=$1 in=$2 n=0
echo READY
while :; do
    for job in "$in"/*.job; do
        [ -e "$job" ] || continue
        mv "$job" "$job.now"
        . "$job.now"
        mv "$job.now" "$job.done"
    done
    sleep 0.02
done
EOF
tmux -S "$socket" -f /dev/null new-session -d -s hook -n work -x 100 -y 30 /bin/sh
tmux -S "$socket" send-keys -t hook "$dir/bin/claude $dir/agent.sh '$bin' $dir/in" Enter
record() { tmux -S "$socket" show-options -pqv -t %0 @kovan-hook; }
count=0
# do_in_agent TEXT: run it inside the agent, wait for its end, leave its exit code and output in files.
do_in_agent() {
    count=$((count + 1))
    local job="$dir/in/$count"
    printf '%s\n' "$1" > "$job.tmp"
    mv "$job.tmp" "$job.job"
    for _ in {1..1500}; do [[ -e $job.job.done ]] && return 0; sleep 0.02; done
    fail "the agent did not run: $1"
}
# send PROVIDER JSON
send() {
    printf '%s' "$2" > "$dir/doc"
    do_in_agent "\"\$kovan\" hook $1 < $dir/doc > $dir/out 2>&1; echo \$? > $dir/rc"
    [[ $(cat "$dir/rc") == 0 ]] || fail "exit $(cat "$dir/rc") for $2"
    [[ ! -s $dir/out ]] || fail "output for $2: $(cat "$dir/out")"
}
field() { record | cut -d/ -f"$1"; }

send claude '{"hook_event_name":"UserPromptSubmit","prompt":"PLANTED"}'
[[ $(field 3) == claude && $(field 4) == working ]] || fail "$(record)"
agent=$(tmux -S "$socket" display-message -p -t %0 '#{pane_pid}')
[[ $(field 8) != "$agent".* ]] || fail "the record names the shell and not the agent"
"$bin" -S "$socket" snapshot > "$dir/snap.json"
[[ $(field 8) == "$(jq -r '.panes[0].process|"\(.pid).\(.started)"' "$dir/snap.json")" ]] || fail "another process than snapshot"

send claude '{"hook_event_name":"PreToolUse","tool_name":"PLANTED","tool_use_id":"PLANTED","tool_input":{"command":"PLANTED"}}'
[[ $(field 4) == executing && $(field 13) != - ]] || fail "$(record)"
send claude '{"hook_event_name":"PermissionRequest","tool_name":"PLANTED","tool_input":{"command":"PLANTED","description":"PLANTED"}}'
[[ $(field 12) == a.m.* ]] || fail "$(record)"
send claude '{"hook_event_name":"PostToolUse","tool_name":"PLANTED","tool_input":{"command":"PLANTED"},"tool_use_id":"PLANTED","tool_response":"PLANTED"}'
[[ $(field 12) == - && $(field 13) == - ]] || fail "$(record)"
send claude '{"hook_event_name":"Stop","last_assistant_message":"PLANTED","background_tasks":[{"type":"shell","command":"PLANTED"}]}'
[[ $(field 4)/$(field 5) == done/1 ]] || fail "$(record)"
tmux -S "$socket" show-options -p -t %0 | grep PLANTED && fail "private text on the pane"

# A sub-agent asks beside the main turn.
send claude '{"hook_event_name":"PermissionRequest","agent_id":"PLANTED","tool_name":"X","tool_input":{"path":"PLANTED"}}'
send claude '{"hook_event_name":"UserPromptSubmit"}'
[[ $(field 12) == a.[0-9a-f]* && $(field 12) != a.m.* ]] || fail "$(record)"
send claude '{"hook_event_name":"PostToolUse","agent_id":"PLANTED","tool_name":"X","tool_input":{"path":"PLANTED"},"tool_use_id":"PLANTED"}'
[[ $(field 12) == - ]] || fail "$(record)"

# What is not understood changes nothing, says nothing and exits 0.
before=$(record)
for bad in '' '{' '[]' 'null' '{"hook_event_name":"Elsewhere"}' '{"hook_event_name":"SubagentStop","agent_id":"x"}'; do
    send claude "$bad"
    [[ $(record) == "$before" ]] || fail "changed by: $bad"
done
head -c 5000000 /dev/zero | tr '\0' ' ' > "$dir/doc"
printf '{"hook_event_name":"Interrupt"}' >> "$dir/doc"
do_in_agent "\"\$kovan\" hook claude < $dir/doc > $dir/out 2>&1; echo \$? > $dir/rc"
[[ $(cat "$dir/rc") == 0 && ! -s $dir/out && $(record) == "$before" ]] || fail "a document that is too large"
# Its writer can finish, too.
do_in_agent "set -o pipefail; cat $dir/doc | \"\$kovan\" hook claude; echo \$? > $dir/rc; set +o pipefail"
[[ $(cat "$dir/rc") == 0 ]] || fail "the writer of a large document met a closed pipe"

# An input that never ends: the agent waits for a moment, not for ever.
do_in_agent "mkfifo $dir/never; exec 9<>$dir/never; s=\$($now_ms); \"\$kovan\" hook claude <&9; echo \$? > $dir/rc; echo \$((\$($now_ms) - s)) > $dir/ms"
[[ $(cat "$dir/rc") == 0 && $(cat "$dir/ms") -lt 1500 ]] || fail "rc $(cat "$dir/rc") after $(cat "$dir/ms") ms"

# Many hooks at once: each tool that ended is closed, whatever the order. A hook gives up after 200 ms, so that no agent waits
# for it. On a computer under a heavy load one of them can run out of that time, and its update is missing by design. So each
# says how long it took: an update that is missing although all were in time is lost, and that is red at once.
at_once() { # EVENT COUNT: so many hooks at the same time; the longest took at most $longest ms
    local i took
    # Each is a child of the agent itself, not of a shell between them: that one would have the name of an agent, too.
    do_in_agent "$now_ms > $dir/began; for i in $(seq -s ' ' "$2"); do echo '{\"hook_event_name\":\"$1\",\"tool_use_id\":\"t'\$i'\"}' | \"\$kovan\" hook claude | { cat > /dev/null; $now_ms > $dir/ended.\$i; } & done; wait"
    longest=0
    for i in $(seq "$2"); do
        took=$(($(cat "$dir/ended.$i") - $(cat "$dir/began")))
        if ((took > longest)); then longest=$took; fi
    done
}
open_tools() { field 13 | tr '+' '\n' | wc -l | tr -d ' '; }
shown=
for _ in {1..5}; do
    send claude '{"hook_event_name":"UserPromptSubmit"}'
    at_once PreToolUse 6
    slow=$longest open=$(open_tools)
    [[ $open == 6 || $longest -ge 200 ]] || fail "lost an update, the longest took $longest ms: $(record)"
    [[ $open == 6 ]] || continue
    at_once PostToolUse 5
    left=$(open_tools)
    [[ $left == 1 || $longest -ge 200 ]] || fail "lost an update, the longest took $longest ms: $(record)"
    if [[ $left == 1 ]]; then shown=yes; break; fi
done
if [[ -z $shown ]]; then
    if ((longest > slow)); then slow=$longest; fi
    send claude '{"hook_event_name":"UserPromptSubmit"}'
    at_once PreToolUse 1
    # Where one alone is quick, the computer is not to blame.
    [[ $longest -ge 100 ]] || fail "six at once never end within 200 ms (up to $slow), one alone takes $longest"
    echo "NOT SHOWN  six hooks at once: this computer is too busy, one alone takes $longest ms"
fi

# A call from outside the agent, or without a pane, records nothing.
before=$(record)
echo '{"hook_event_name":"Interrupt"}' > "$dir/doc"
TMUX="$socket,1,0" TMUX_PANE=%0 "$bin" hook claude < "$dir/doc" || fail "exit code outside"
"$bin" hook claude < "$dir/doc" || fail "exit code without a pane"
[[ $(record) == "$before" ]] || fail "a stranger wrote the record: $(record)"

# An agent that this agent runs as a tool speaks for itself, with a terminal or without one.
stand_in "$dir/bin/codex"
send claude '{"hook_event_name":"PreToolUse","tool_use_id":"outer"}'
send claude '{"hook_event_name":"PermissionRequest"}'
before=$(record)
for inner in claude codex; do
    for event in Stop SessionEnd UserPromptSubmit; do
        echo "{\"hook_event_name\":\"$event\"}" > "$dir/doc"
        printf '%s\n' "\"$bin\" hook $inner < $dir/doc" 'exit 0' > "$dir/inner.sh"
        do_in_agent "$dir/bin/$inner $dir/inner.sh; $apart $dir/bin/$inner $dir/inner.sh"
        [[ $(record) == "$before" ]] || fail "an inner $inner wrote $event: $(record)"
    done
done
# The times count from the start of the computer, so setting the clock changes nothing.
up=$(up_s)
[[ $(($(field 2) / 1000)) -le $((up + 1)) && $(($(field 2) / 1000)) -ge $((up - 60)) ]] || fail "time $(field 2) at $up s"

# Text of somebody else in the option is replaced, not run.
tmux -S "$socket" set-option -pt %0 @kovan-hook "}#(touch $dir/ran)';x"
send claude '{"hook_event_name":"Interrupt"}'
[[ $(field 4) == interrupted && ! -e $dir/ran ]] || fail "$(record)"

# Another agent in the same shell starts with an empty record.
send claude '{"hook_event_name":"PermissionRequest"}'
old=$(field 8)
do_in_agent "exit 0" 2>/dev/null & sleep 0.5
tmux -S "$socket" send-keys -t hook "$dir/bin/claude $dir/agent.sh '$bin' $dir/in" Enter
wait || true
count=100
send claude '{"hook_event_name":"UserPromptSubmit"}'
[[ $(field 8) != "$old" && $(field 12) == - ]] || fail "$(record)"

# The settings are printed, and nothing else happens.
for provider in claude codex; do
    "$bin" hook --print $provider | jq -e --arg p "hook $provider" '
        (.hooks|keys|index("Interrupt")) and (.hooks|has("SubagentStop")) and
        all(.hooks[]; .[0].hooks[0].command|endswith($p))' >/dev/null || fail "settings of $provider"
done
if "$bin" hook gemini < /dev/null 2>/dev/null; then fail "an unknown provider was accepted"; fi
echo 'PASS  hook record, privacy, time limit, parallel hooks, foreign callers, an agent inside an agent and a new agent'
