#!/usr/bin/env bash
# Private display and disposable cat only. Never select an operator's server.
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-read.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state"
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source_socket="$root/source.sock"
screen_socket="$root/view.sock"
source_tmux() { tmux -S "$source_socket" "$@"; }
display_tmux() { tmux -S "$screen_socket" "$@"; }
cleanup_readonly() {
  if [[ -S "$screen_socket" ]]; then display_tmux kill-session -t '=view' || true; fi
  if [[ -S "$root/owner" ]]; then tmux -S "$root/owner" kill-session -t "=primary" || true; fi
  if [[ -S "$source_socket" ]]; then source_tmux kill-session -t '=lab' || true; fi
}
trap cleanup_readonly EXIT
source_tmux -f /dev/null new-session -d -s lab -x 166 -y 54 -n Alpha /bin/cat -u
source_tmux new-window -d -t lab: -n Beta /bin/cat -u
before=$(source_tmux list-windows -t lab -F '#{window_id} #{window_width}x#{window_height}')
display_tmux -f /dev/null new-session -d -s view -x 100 -y 28 /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$source_socket" -t lab desk
wait_view() {
  for i in {1..100}; do
    if display_tmux capture-pane -p -t '=view:' |grep -qF "$1"; then return; fi
    sleep .05
  done
  display_tmux capture-pane -p -t '=view:'
  return 1
}
wait_view Beta
# A detached server must keep its original size and have no attachment.
[[ -z $(source_tmux list-clients -F '#{client_pid}') ]] || fail "readonly.sh:32"
[[ "$(source_tmux list-windows -t lab -F '#{window_id} #{window_width}x#{window_height}')" == "$before" ]] || fail "readonly.sh:33"
display_tmux send-keys -t '=view:' q
for i in {1..100}; do
  if ! display_tmux has-session -t '=view' 2>/dev/null; then break; fi
  sleep .05
done
echo 'PASS  detached session remains detached'
tmux -S "$root/owner" -f /dev/null new-session -d -s primary -x 166 -y 55 /usr/bin/env -u TMUX -u TMUX_PANE "$(command -v tmux)" -S "$source_socket" attach-session -t lab
for i in {1..100}; do
  if [[ -n $(source_tmux list-clients -F '#{client_pid}') ]]; then break; fi
  sleep .05
done
owner=$(source_tmux list-clients -F '#{client_pid}')
[[ "$owner" =~ ^[0-9]+$ ]] || fail "readonly.sh:46"
before=$(source_tmux list-windows -t lab -F '#{window_id} #{window_width}x#{window_height}')
display_tmux -f /dev/null new-session -d -s view -x 100 -y 28 /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$source_socket" -t lab desk
wait_view Beta
assert_safe() {
  [[ $(source_tmux list-clients -F '#{client_pid}') == "$owner" ]] || fail "readonly.sh:51"
  [[ $(source_tmux display-message -p -t lab '#{window_name}') == Alpha ]] || fail "readonly.sh:52"
  [[ "$(source_tmux list-windows -t lab -F '#{window_id} #{window_width}x#{window_height}')" == "$before" ]] || fail "readonly.sh:53"
}
assert_safe
display_tmux send-keys -t '=view:' -l 'private-control'
display_tmux send-keys -t '=view:' F9
sleep .2
display_tmux send-keys -t '=view:' / Beta
wait_view '/ Beta'
display_tmux send-keys -t '=view:' Enter
assert_safe
display_tmux send-keys -t '=view:' -l 'private-control-two'
display_tmux new-window -d -t view: -n duplicate /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$source_socket" -t lab desk
sleep .6
assert_safe
[[ $(display_tmux list-windows -t view -F '#{window_name}'|wc -l) == 1 ]] || fail "readonly.sh:67"
for win in Alpha Beta; do
  [[ -z $(source_tmux capture-pane -p -t "lab:$win") ]] || fail "readonly.sh:69"
done
source_tmux send-keys -t lab:Alpha.0 -l x
source_tmux send-keys -t lab:Alpha.0 Enter
for i in {1..50}; do
  if source_tmux capture-pane -p -t lab:Alpha.0 | grep -qx x; then break; fi
  sleep .05
done
source_tmux capture-pane -p -t lab:Alpha.0 | grep -qx x
assert_safe
display_tmux send-keys -t '=view:' q
for i in {1..50}; do
  if ! display_tmux has-session -t '=view' 2>/dev/null; then break; fi
  sleep .05
done
if display_tmux has-session -t '=view' 2>/dev/null; then
    echo 'Monitor stayed in search after Enter' >&2
    exit 1
fi
echo 'PASS  zero observer clients, external input, exit after search, focus and original geometry preserved'
