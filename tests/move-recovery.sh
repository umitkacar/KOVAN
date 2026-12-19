#!/usr/bin/env bash
# Test recovery without killing a shell or disturbing a live server.
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
root=$(mktemp -d "${TMPDIR:-/tmp}/kovan-resume.XXXXXX")
export HOME="$root" SHELL=/bin/sh
socket="$root/test.sock"
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
cleanup() {
    for session in garden demo parked; do
        if [[ -S "$socket" ]]; then
            tmux -S "$socket" kill-session -t "=$session" 2>/dev/null || true
        fi
    done
}
trap cleanup EXIT
tmux -S "$socket" -f /dev/null new-session -d -s parked -x 160 -y 45 /bin/cat
"$bin" -S "$socket" start --detach garden
shell=$("$bin" -S "$socket" -t garden list | jq -er '.[0].id')
tmux -S "$socket" join-pane -d -s "$shell" -t parked:
"$bin" -S "$socket" -t garden list | jq -e 'length == 0' >/dev/null
"$bin" -S "$socket" start --detach garden
"$bin" -S "$socket" -t garden list | jq -e --arg old "$shell" 'length == 1 and .[0].id != $old' >/dev/null
"$bin" -S "$socket" demo --detach
example=$("$bin" -S "$socket" -t demo list | jq -er '.[]|select(.name=="api-tests")|.id')
tmux -S "$socket" join-pane -d -s "$example" -t parked:
"$bin" -S "$socket" demo --detach
"$bin" -S "$socket" demo --detach
"$bin" -S "$socket" -t demo list | jq -e --arg old "$example" '
  length==3 and all(.[]; .id!=$old) and ([.[].name]|sort)==["api-tests","design-system","release-notes"]' >/dev/null
[[ $(tmux -S "$socket" list-panes -s -t demo: -F '#{pane_id}' | wc -l) -eq 6 ]] || fail "move-recovery.sh:31"
[[ $(tmux -S "$socket" list-panes -s -t parked: -F '#{pane_id}' | wc -l) -eq 3 ]] || fail "move-recovery.sh:32"
echo "PASS  resume replaces only missing work and example panes and preserves parked panes"
