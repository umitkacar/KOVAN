#!/usr/bin/env bash
# Requires bash and a built Kovan binary. Run from the project root.
# Two `kovan open` that do not share the client-side launch lock (another
# XDG_RUNTIME_DIR) must still leave exactly one sidebar in the window, with
# every pane at the width a single open gives it, on a one-pane and a two-pane
# window and when grouped sessions share the window (#72).
set -euo pipefail
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-./target/debug/kovan}
name="kovan-sidebar-race-$$-${RANDOM}"
runtime=$(mktemp -d "${TMPDIR:-/tmp}/kovan-race.XXXXXX")
cleanup() {
    tmux -L "$name" kill-server 2>/dev/null || true
    # Only empty lock directories are created; rmdir never removes anything else.
    rmdir "$runtime/a/kovan" "$runtime/b/kovan" "$runtime/c/kovan" \
        "$runtime/a" "$runtime/b" "$runtime/c" "$runtime" 2>/dev/null || true
}
trap cleanup EXIT
mkdir -p "$runtime/a" "$runtime/b" "$runtime/c"
# Explicit exits: a failed bare [[ ]] does not stop set -e under bash 3.2.
fail() {
    echo "sidebar race: $*" >&2
    exit 1
}

# A fresh server with session "race"; with "split", its window already has two panes.
fresh() {
    tmux -L "$name" kill-server 2>/dev/null || true
    tmux -L "$name" -f /dev/null new-session -d -s race -x 160 -y 40 '/bin/cat'
    if [[ ${1:-} == split ]]; then
        tmux -L "$name" split-window -h -d -t '=race:' '/bin/cat'
    fi
}
# Live marked sidebars of the window, one line each.
sidebars() {
    tmux -L "$name" list-panes -t '=race:' -F '#{pane_dead} #{?@kovan-sidebar,1,0}' |
        awk '$1 == "0" && $2 == "1"'
}
# Every pane's width, left to right: the layout a single open must match.
widths() {
    tmux -L "$name" list-panes -t '=race:' -F '#{pane_left} #{pane_width}' | sort -n | awk '{ printf "%s ", $2 }'
}
open_with() {
    XDG_RUNTIME_DIR="$runtime/$1" "$bin" -L "$name" "${@:2}" open
}
race() {
    local first second
    open_with a "${@:1:2}" & first=$!
    open_with b "${@:3:2}" & second=$!
    wait "$first" || fail "first open failed"
    wait "$second" || fail "second open failed"
}
# True when both opens split: on a fresh server the next pane ID then skips one.
both_split() {
    local base=$1 probe
    probe=$(tmux -L "$name" split-window -d -P -F '#{pane_id}' -t '=race:' '/bin/cat')
    tmux -L "$name" kill-pane -t "$probe"
    [[ ${probe#%} -ge $((base + 2)) ]]
}

for layout in single split; do
    fresh "$layout"
    open_with c -t race
    [[ $(sidebars | grep -c .) == 1 ]] || fail "$layout: a single open made $(sidebars | grep -c .) sidebars"
    want=$(widths)
    start=$(tmux -L "$name" list-panes -t '=race:' -F '#{?@kovan-sidebar,#{pane_start_command},}' | grep .)
    [[ $start =~ \ sidebar\ \"?\$[0-9]+:@[0-9]+\"?$ ]] || fail "unexpected sidebar start command: $start"

    for round in 1 2 3 4 5; do
        fresh "$layout"
        race -t race -t race
        count=$(sidebars | grep -c . || true)
        [[ $count == 1 ]] || fail "$layout round $round: $count sidebars in one window"
        [[ $(widths) == "$want" ]] || fail "$layout round $round: widths [$(widths)], a single open gives [$want]"
    done

    for round in 1 2 3; do
        fresh "$layout"
        tmux -L "$name" new-session -d -t race -s grouped
        race -t race -t grouped
        count=$(sidebars | grep -c . || true)
        [[ $count == 1 ]] || fail "$layout grouped round $round: $count sidebars"
        [[ $(widths) == "$want" ]] || fail "$layout grouped round $round: widths [$(widths)], want [$want]"
    done
done
# Fallback: the server lock is held by an opener that died (simulated). Both opens time out,
# clear it and split; the reconcile step still leaves one sidebar of the single-open width.
fresh
open_with c -t race
single=$(widths)
raced=0
for round in 1 2 3; do
    fresh
    window=$(tmux -L "$name" display-message -p -t '=race:' '#{window_id}')
    tmux -L "$name" wait-for -L "kovan-open-$window"
    race -t race -t race
    count=$(sidebars | grep -c . || true)
    [[ $count == 1 ]] || fail "stale lock round $round: $count sidebars"
    [[ $(widths) == "$single" ]] || fail "stale lock round $round: widths [$(widths)], want [$single]"
    if both_split 1; then raced=$((raced + 1)); fi
done
[[ $raced -ge 1 ]] || fail "no stale-lock round had both opens split, so the reconcile step was not exercised"
echo 'PASS  concurrent opens without a shared launch lock leave one sidebar and the single-open layout; stale server lock falls back'
