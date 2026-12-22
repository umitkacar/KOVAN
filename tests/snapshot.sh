#!/usr/bin/env bash
# kovan snapshot on two private servers: identity, reason and read time from one pass.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-snap.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$dir" SHELL=/bin/sh
one="$dir/one.sock" two="$dir/two.sock"
trap 'for s in "$one" "$two"; do if [[ -S $s ]]; then tmux -S "$s" kill-session -t "=snap" 2>/dev/null || true; fi; done' EXIT
tmux -S "$one" -f /dev/null new-session -d -s snap -n work -x 100 -y 30 /bin/cat
tmux -S "$two" -f /dev/null new-session -d -s snap -n work -x 100 -y 30 /bin/cat

# Everything that can hold a text of a person or a program carries the marker.
marker=planted-prompt-text
stamp=$(($(date +%s) - 10))000
tmux -S "$one" set-option -pt %0 @kovan-task "$marker"
tmux -S "$one" set-option -pt %0 @kovan-name "$marker"
tmux -S "$one" set-option -pt %0 @kovan-report "$stamp/claude/working"
tmux -S "$one" select-pane -t %0 -T "$marker"
tmux -S "$one" rename-window -t snap:work "$marker"
before=$(date +%s)000
"$bin" -S "$one" snapshot > "$dir/one.json"
"$bin" -S "$two" snapshot --json > "$dir/two.json"
# The report is ten seconds old, and the row says so.
jq -e --argjson before "$before" --argjson stamp "$stamp" '
    .version==1 and .captured_ms>=$before and .finished_ms>=.captured_ms and .skipped==0 and (.panes|length)==1 and
    (.panes[0] | .state=="working" and .agent=="claude" and .state_source=="report" and .state_reason=="pane_report"
     and .captured_ms>=$before and .evidence_ms==$stamp)
' "$dir/one.json" >/dev/null || fail "first server"
jq -e '.panes[0] | .evidence_ms==.captured_ms' "$dir/two.json" >/dev/null || fail "evidence without a report"
if grep -q -e "$marker" -e '/claude/working' -e '"cat' "$dir/one.json" "$dir/two.json"; then fail "free text"; fi
jq -e 'has("clients") | not' "$dir/one.json" >/dev/null || fail "unexpected client list"
"$bin" -S "$one" snapshot --clients --json | jq -e '.clients == []' >/dev/null || fail "detached clients"
# Names only on request, and never the running command.
jq -e '.panes[0].synchronized == false' "$dir/one.json" >/dev/null || fail "sync default"
# The last output of the window, also without hooks. Silence does not move it, output does.
jq -e '.panes[0] | .printed_ms > 0 and .printed_ms <= .captured_ms and .printed_ms > .captured_ms - 60000' "$dir/one.json" >/dev/null || fail "last output"
printed() { "$bin" -S "$two" snapshot | jq '.panes[0].printed_ms'; }
silent=$(printed)
sleep 1.2
[[ $(printed) -eq $silent ]] || fail "silence moved the last output"
printf 'x\n' > "$(tmux -S "$two" display-message -p -t '=snap:' '#{pane_tty}')"
sleep 0.2
[[ $(printed) -gt $silent ]] || fail "output did not move the last output"
tmux -S "$one" set-option -wt snap synchronize-panes on
"$bin" -S "$one" snapshot --clients | jq -e '.panes[0].synchronized == true' >/dev/null || fail "window sync"
tmux -S "$one" set-option -pt %0 synchronize-panes off
"$bin" -S "$one" snapshot | jq -e '.panes[0].synchronized == false' >/dev/null || fail "local sync override"
tmux -S "$one" set-option -put %0 synchronize-panes
tmux -S "$one" set-option -wt snap synchronize-panes off
"$bin" -S "$one" snapshot --names | jq -e --arg m "$marker" '.panes[0] | .name==$m and .session=="snap" and .window=="0 \($m)"' >/dev/null || fail "names"
"$bin" -S "$two" snapshot --names | jq -e '.panes[0].name=="pane %0"' >/dev/null || fail "a command as a name"

# Both servers call their pane %0. Only the pin tells them apart, and it equals the pin of the machine inventory.
[[ $(jq -r '.panes[0].pin.pane' "$dir/one.json") == 0 && $(jq -r '.panes[0].pin.pane' "$dir/two.json") == 0 ]] || fail "pane ids"
[[ $(jq -cS '.panes[0].pin' "$dir/one.json") != $(jq -cS '.panes[0].pin' "$dir/two.json") ]] || fail "one pin for two servers"
jq -e '.panes[0].state=="unknown"' "$dir/two.json" >/dev/null || fail "a state crossed to the other server"
[[ $(jq -cS '.panes[0].pin' "$dir/one.json") == $("$bin" -S "$one" machine-inventory | jq -cS '.panes[0].pin') ]] || fail "pin differs from the inventory"

# Another process in the same pane is another subject.
old=$(jq -cS '.panes[0].pin' "$dir/two.json")
tmux -S "$two" respawn-pane -k -t %0 "/bin/sh -i"
[[ $("$bin" -S "$two" snapshot | jq -cS '.panes[0].pin') != "$old" ]] || fail "a new process kept the old pin"

# Two programs started one after the other from one shell: the pin stays, the process does not.
if [[ $(uname) == Linux ]]; then
    running() {
        for _ in {1..100}; do
            [[ $(tmux -S "$two" display-message -pt %0 '#{pane_current_command}') == "$1" ]] && return 0
            sleep 0.05
        done
        fail "$1 did not start"
    }
    running sh
    tmux -S "$two" send-keys -t %0 'sleep 300' Enter
    running sleep
    "$bin" -S "$two" snapshot > "$dir/first.json"
    tmux -S "$two" send-keys -t %0 C-c
    running sh
    tmux -S "$two" send-keys -t %0 'sleep 300' Enter
    running sleep
    "$bin" -S "$two" snapshot > "$dir/second.json"
    [[ $(jq -cS '.panes[0].pin' "$dir/first.json") == $(jq -cS '.panes[0].pin' "$dir/second.json") ]] || fail "the shell changed"
    jq -e '.panes[0].process | .pid>0 and .started>0' "$dir/first.json" >/dev/null || fail "no process"
    [[ $(jq -cS '.panes[0].process' "$dir/first.json") != $(jq -cS '.panes[0].process' "$dir/second.json") ]] || fail "two programs, one subject"
fi

# A pane whose process ended and that was kept open is down. It does not hide the others.
tmux -S "$two" set-option -g remain-on-exit on
tmux -S "$two" new-window -d -t snap: -n ended /bin/true
for _ in {1..100}; do
    [[ $(tmux -S "$two" display-message -pt snap:ended '#{pane_dead}') == 1 ]] && break
    sleep 0.05
done
"$bin" -S "$two" snapshot | jq -e '(.panes|length)==2 and any(.panes[]; .state=="down" and .process==null) and any(.panes[]; .state!="down")' >/dev/null || fail "an ended pane"

# A failure is exit 1 with nothing on stdout.
rc=0
"$bin" -S "$dir/none.sock" snapshot > "$dir/none.json" 2>/dev/null || rc=$?
[[ $rc == 1 && ! -s $dir/none.json ]] || fail "a missing server (rc $rc)"
rc=0
"$bin" -S "$one" -t snap snapshot > "$dir/none.json" 2>/dev/null || rc=$?
[[ $rc == 1 && ! -s $dir/none.json ]] || fail "-t was accepted (rc $rc)"
rc=0
"$bin" -S "$one" snapshot --all > "$dir/none.json" 2>/dev/null || rc=$?
[[ $rc == 1 && ! -s $dir/none.json ]] || fail "an unknown flag was accepted (rc $rc)"
echo "PASS  identity, state, reason and read time come from one pass"

# Compare only the app-specific value, never log the system identifier.
app=04d65a48851b49bc8ed90017ef1858a4
if [[ $(uname -s) == Linux ]] && expected=$(/usr/bin/systemd-id128 --app-specific="$app" machine-id 2>/dev/null); then
    jq -es --arg expected "$expected" '
        all(.[]; .version == 1 and .host == $expected and (.host | test("^[0-9a-f]{32}$")))
    ' "$dir/one.json" "$dir/two.json" >/dev/null || fail "missing or wrong application-specific host"
    tmux -S "$two" kill-session -t '=snap'
    tmux -S "$two" -f /dev/null new-session -d -s snap /bin/cat
    "$bin" -S "$two" snapshot --names --clients > "$dir/restarted.json"
    jq -es '.[0].host == .[1].host and .[0].panes[0].pin.server != .[1].panes[0].pin.server' \
        "$dir/two.json" "$dir/restarted.json" >/dev/null || fail "host changed with the server"
    echo "PASS  host stays stable across servers and restart"
else
    jq -e 'has("host") | not' "$dir/one.json" >/dev/null || fail "unexpected host"
fi

# In a private mount namespace use a known test value, then an empty ID.
if [[ $(uname -s) == Linux && -x /usr/bin/systemd-id128 ]] && command -v bwrap >/dev/null &&
    bwrap --ro-bind / / --dev /dev --proc /proc --ro-bind /dev/null /etc/machine-id /bin/true 2>/dev/null; then
    marker_id=1234567890abcdef1234567890abcdef
    printf '%s\n' "$marker_id" > "$dir/id"
    private_snapshot() {
        bwrap --ro-bind / / --dev /dev --proc /proc --ro-bind "$dir/id" /etc/machine-id \
            "$bin" -S "$one" snapshot > "$dir/private.json" 2>"$dir/private.err"
        if grep -Fqi "$marker_id" "$dir/private.json" "$dir/private.err"; then fail "system ID exposed"; fi
    }
    private_snapshot
    jq -e '.host | test("^[0-9a-f]{32}$")' "$dir/private.json" >/dev/null || fail "no derived host"
    : > "$dir/id"
    private_snapshot
    jq -e '.version==1 and (has("host")|not)' "$dir/private.json" >/dev/null || fail "empty ID"
    [[ ! -s $dir/private.err ]] || fail "host lookup leaked diagnostics"
    echo "PASS  private machine ID stays private, empty ID omits host"
else
    echo "SKIP  private machine ID checks need systemd-id128 and a private mount namespace"
fi
