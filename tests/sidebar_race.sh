#!/usr/bin/env bash
# #72: concurrent `kovan open` from clients that do not share the launch lock (each its own
# XDG_RUNTIME_DIR and HOME) must still leave exactly one sidebar in the window.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
test_root kv-race
# The sidebars run in the server, and save the layout there: into this folder, not into that of the person.
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh
server="kv-race-$$"
cleanup() { tmux -L "$server" kill-server 2>/dev/null || true; }
trap cleanup EXIT
sidebars() {
    tmux -L "$server" list-panes -t "=$1:" -F '#{?@kovan-sidebar,1,0}' | grep -c '^1$' || true
}
for round in 1 2 3 4 5 6 7 8 9 10; do
    tmux -L "$server" -f /dev/null new-session -d -s "r$round" -x 160 -y 40 /bin/cat
    pids=()
    for client in 1 2 3 4 5 6; do
        dir="$root/r$round-c$client"
        mkdir -p "$dir/run" "$dir/home"
        chmod 700 "$dir/run"
        XDG_RUNTIME_DIR="$dir/run" HOME="$dir/home" XDG_STATE_HOME="$dir/state" "$bin" -L "$server" -t "r$round" open \
            >"$dir/out" 2>&1 &
        pids+=("$!")
    done
    failed=0
    for pid in "${pids[@]}"; do wait "$pid" || failed=$((failed + 1)); done
    count=$(sidebars "r$round")
    [[ $count == 1 ]] || fail "round $round: $count sidebars"
    panes=$(tmux -L "$server" list-panes -t "=r$round:" -F x | grep -c x || true)
    [[ $panes == 2 ]] || fail "round $round: $panes panes, an unmarked extra sidebar"
    # Every open succeeds: the losers find the winner's sidebar and change nothing.
    [[ $failed == 0 ]] || fail "round $round: $failed opens failed: $(cat "$root"/r"$round"-c*/out)"
done
echo 'PASS  six concurrent opens from separate clients leave one sidebar, ten rounds'
