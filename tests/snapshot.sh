#!/usr/bin/env bash
# kovan snapshot on two private servers: identity, reason and read time from one pass.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-snap.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$dir" SHELL=/bin/sh
one="$dir/one.sock" two="$dir/two.sock"
trap 'for s in "$one" "$two"; do if [[ -S $s ]]; then tmux -S "$s" kill-session -t "=snap" 2>/dev/null || true; fi; done' EXIT
start() { tmux -S "$1" -f /dev/null new-session -d -s snap -n work -x 100 -y 30 /bin/cat; }
start "$one"
start "$two"
marker=planted-prompt-text
tmux -S "$one" set-option -pt %0 @kovan-task "$marker"
tmux -S "$one" set-option -pt %0 @kovan-report "$(date +%s)000/claude/working"

before=$(date +%s)000
"$bin" -S "$one" snapshot > "$dir/one.json"
"$bin" -S "$two" snapshot --json > "$dir/two.json"
jq -e --argjson before "$before" '
    .version==1 and .captured_ms>=$before and .finished_ms>=.captured_ms and .skipped==0 and (.panes|length)==1 and
    (.panes[0] | .state=="working" and .agent=="claude" and .state_source=="report" and .state_reason=="pane_report"
     and .session=="snap" and .captured_ms>=$before)
' "$dir/one.json" >/dev/null || fail "first server"

# Both servers call their pane %0. Only the pin tells them apart, and it equals the pin of the machine inventory.
[[ $(jq -r '.panes[0].pin.pane' "$dir/one.json") == 0 && $(jq -r '.panes[0].pin.pane' "$dir/two.json") == 0 ]] || fail "pane ids"
[[ $(jq -cS '.panes[0].pin' "$dir/one.json") != $(jq -cS '.panes[0].pin' "$dir/two.json") ]] || fail "one pin for two servers"
jq -e '.panes[0].state=="unknown"' "$dir/two.json" >/dev/null || fail "a state crossed to the other server"
[[ $(jq -cS '.panes[0].pin' "$dir/one.json") == $("$bin" -S "$one" machine-inventory | jq -cS '.panes[0].pin') ]] || fail "pin differs from the inventory"

# No task title and no report text in the document.
if grep -q -e "$marker" -e '/claude/working' "$dir/one.json"; then fail "free text"; fi

# Another process in the same pane is another subject.
old=$(jq -cS '.panes[0].pin' "$dir/two.json")
tmux -S "$two" respawn-pane -k -t %0 /bin/cat
[[ $("$bin" -S "$two" snapshot | jq -cS '.panes[0].pin') != "$old" ]] || fail "a new process kept the old pin"

# A failure is exit 1 with nothing on stdout.
rc=0
"$bin" -S "$dir/none.sock" snapshot > "$dir/none.json" 2>/dev/null || rc=$?
[[ $rc == 1 && ! -s $dir/none.json ]] || fail "failure printed something (rc $rc)"
rc=0
"$bin" -S "$one" -t snap snapshot > "$dir/none.json" 2>/dev/null || rc=$?
[[ $rc == 1 && ! -s $dir/none.json ]] || fail "-t was accepted (rc $rc)"
echo "PASS  identity, state, reason and read time come from one pass"
