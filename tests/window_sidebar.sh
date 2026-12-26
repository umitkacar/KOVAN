#!/usr/bin/env bash
# A window that a person opens in a session of KOVAN gets a sidebar by itself. The words are not lost to it: the shell keeps the keys.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-win.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state"
over() { tmux -L kovan kill-server 2>/dev/null || true; }
trap over EXIT
panes() { tmux -L kovan list-panes -t "=garden:$1" -F '#{?@kovan-sidebar,side,shell}#{?pane_active, front,}'; }
# The path of the program has what a shell and tmux both read as their own.
mkdir -p "$root/it's #1/bin"
cp -p "$bin" "$root/it's #1/bin/kovan"
core=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
[[ -x $core ]] || core=$(cd "$(dirname "$bin")/.." && pwd)/lib/kovan/tmux
if [[ -x $core ]]; then mkdir -p "$root/it's #1/lib/kovan"; cp -p "$core" "$root/it's #1/lib/kovan/tmux"; fi
bin="$root/it's #1/bin/kovan"
"$bin" start --detach garden >/dev/null
tmux -L kovan new-window -t '=garden:' -n beds
for i in {1..200}; do
    if [[ $(panes beds) == $'side\nshell front' ]]; then break; fi
    sleep .05
done
[[ $(panes beds) == $'side\nshell front' ]] || fail "the new window: $(panes beds)"
# Three in a row: each has its own, though only the last one stays in front.
for name in one two three; do tmux -L kovan new-window -t '=garden:' -n "$name"; done
for name in one two three; do
    for i in {1..200}; do
        if [[ $(panes "$name") == $'side\nshell front' ]]; then break; fi
        sleep .05
    done
    [[ $(panes "$name") == $'side\nshell front' ]] || fail "window $name of three in a row: $(panes "$name")"
done
# A window behind the one in front is a program's, and somebody can switch it off.
tmux -L kovan new-window -d -t '=garden:' -n behind
tmux -L kovan set-option -t '=garden:' @kovan-window-sidebar off
tmux -L kovan new-window -t '=garden:' -n bare
sleep 1.5
[[ $(panes behind) == 'shell front' ]] || fail "the window behind: $(panes behind)"
[[ $(panes bare) == 'shell front' ]] || fail "switched off: $(panes bare)"
tmux -L kovan set-option -u -t '=garden:' @kovan-window-sidebar
# `start` gives the hook to a session that an older KOVAN made without it, and to one whose KOVAN is gone.
hook() { tmux -L kovan show-hooks -t '=garden:' after-new-window; }
made=$(hook)
again() {
    "$bin" start --detach garden >/dev/null
    [[ $(hook) == "$made" ]] || fail "$1, the hook after start: $(hook)"
    tmux -L kovan new-window -t '=garden:' -n "$1"
    for i in {1..200}; do
        if [[ $(panes "$1") == $'side\nshell front' ]]; then return; fi
        sleep .05
    done
    fail "$1, the new window after start: $(panes "$1")"
}
tmux -L kovan set-hook -u -t '=garden:' after-new-window
again older
tmux -L kovan set-hook -t '=garden:' after-new-window "if-shell -F '#{!=:#{@kovan-window-sidebar},off}' \"run-shell -b '/gone/kovan open >/dev/null 2>&1 || :'\""
again moved
# What the person has put there stays, alone and beside the one of KOVAN.
tmux -L kovan set-hook -t '=garden:' 'after-new-window[4]' 'display-message mine'
both=$(hook)
"$bin" start --detach garden >/dev/null
[[ $(hook) == "$both" ]] || fail "a hook beside: $(hook)"
tmux -L kovan set-hook -u -t '=garden:' after-new-window
tmux -L kovan set-hook -t '=garden:' after-new-window 'display-message mine'
own=$(hook)
"$bin" start --detach garden >/dev/null
[[ $(hook) == "$own" ]] || fail "a hook of the person: $(hook)"
echo 'PASS  a new window gets its sidebar, also three in a row, the shell keeps the keys, a window behind and a switched off session get none, start renews the hook and leaves the hooks of others'
