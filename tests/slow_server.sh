#!/usr/bin/env bash
# A server that stands still for five seconds, as on a computer under a heavy load: a command that makes something waits for it.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
test_root kv-slow
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state"
one="$root/s"
core=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
[[ -x $core ]] || core=$(command -v tmux)
server=
over() {
    if [[ -n $server ]]; then kill -CONT "$server" 2>/dev/null || true; fi
    "$core" -S "$one" kill-session -t =slow 2>/dev/null || true
}
trap over EXIT
"$core" -S "$one" -f /dev/null new-session -d -s slow -n plain -x 100 -y 30 /bin/cat
server=$("$core" -S "$one" display-message -p '#{pid}')
stand_still() {
    kill -STOP "$server"
    ( sleep 5; kill -CONT "$server" ) &
    began=$SECONDS
}
stand_still
"$bin" -S "$one" -t slow task %0 'Water the garden' 2> "$root/err" || fail "gave up after $((SECONDS - began)) s: $(cat "$root/err")"
(( SECONDS - began >= 4 )) || fail "the server did not stand still"
wait
[[ $("$core" -S "$one" show-options -pv -t %0 @kovan-task) == 'Water the garden' ]] || fail "no task"
# A program that reads hears early that nobody answers: it has a limit of its own, and something to say to its person.
stand_still
if "$bin" -S "$one" -t slow list > "$root/out" 2> "$root/err"; then fail "a list without an answer"; fi
(( SECONDS - began <= 4 )) || fail "a program waited $((SECONDS - began)) s"
grep -q 'timed out' "$root/err" || fail "$(cat "$root/err")"
wait
echo 'PASS  a command that makes something waits for a server that stands still for five seconds; a program that reads hears after three'
