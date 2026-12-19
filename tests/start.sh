#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
# Keep the full socket path below macOS's 104-byte limit. Count bytes,
# since an inherited TMPDIR may contain multibyte characters.
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
dir=$(mktemp -d "$base/kv-start.XXXXXX")
socket="$dir/test.sock"
bin=${KOVAN_BIN:-./target/debug/kovan}
export HOME="$dir" SHELL=/bin/sh
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=garden" 2>/dev/null || true; tmux -S "$socket" kill-session -t "=neighbor"; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s neighbor /bin/cat
tmux -S "$socket" set-option -g mouse off
if "$bin" -S "$socket" start --detach neighbor 2>/dev/null; then exit 1; fi
"$bin" -S "$socket" start --detach garden &
starter=$!
"$bin" -S "$socket" start --detach garden
wait "$starter"
if "$bin" -S "$socket" -t garden start --detach other 2>/dev/null; then exit 1; fi
"$bin" -S "$socket" -t garden list | jq -e 'length==1' >/dev/null
before=$(tmux -S "$socket" list-panes -s -t garden: -F '#{pane_id} #{pane_pid}')
"$bin" -S "$socket" start --detach garden
[[ $(tmux -S "$socket" list-panes -s -t garden: -F '#{pane_id} #{pane_pid}') == "$before" ]] || fail "start.sh:24"
[[ $(tmux -S "$socket" show-options -v -t garden mouse) == on ]] || fail "start.sh:25"
[[ $(tmux -S "$socket" show-options -gv mouse) == off ]] || fail "start.sh:26"
if "$bin" -S "$socket" start --detach 'no:bad' 2>/dev/null; then exit 1; fi
if "$bin" -S "$socket" start --detach '-invalid' 2>/dev/null; then exit 1; fi
[[ $(tmux -S "$socket" list-sessions -F '#{session_name}' | wc -l) -eq 2 ]] || fail "start.sh:29"
[[ $(tmux -S "$socket" list-panes -t neighbor: -F '#{pane_id}' | wc -l) -eq 1 ]] || fail "start.sh:30"
"$bin" -S "$socket" -t neighbor open &
first=$!
"$bin" -S "$socket" -t neighbor open &
second=$!
wait "$first"
wait "$second"
[[ $(tmux -S "$socket" list-panes -t neighbor: -F '#{@kovan-sidebar}' | grep -c '^1$') -eq 1 ]] || fail "start.sh:37"
echo "PASS  dedicated shell, idempotent resume, session-local mouse, invalid names"
