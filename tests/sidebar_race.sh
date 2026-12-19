#!/usr/bin/env bash
# Requires bash and a built Kovan binary. Run from the project root.
# Two `kovan open` that do not share the client-side launch lock (another
# XDG_RUNTIME_DIR) must still leave exactly one sidebar in the window, at the
# width a single open gives it, also when grouped sessions share the window (#72).
set -euo pipefail
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-./target/debug/kovan}
name="kovan-sidebar-race-$$-${RANDOM}"
runtime=$(mktemp -d "${TMPDIR:-/tmp}/kovan-race.XXXXXX")
cleanup() {
    tmux -L "$name" kill-server 2>/dev/null || true
    # Only empty lock directories are created; rmdir never removes anything else.
    rmdir "$runtime/a/kovan" "$runtime/b/kovan" "$runtime/a" "$runtime/b" "$runtime" 2>/dev/null || true
}
trap cleanup EXIT
mkdir -p "$runtime/a" "$runtime/b"

fresh() {
    tmux -L "$name" kill-server 2>/dev/null || true
    tmux -L "$name" -f /dev/null new-session -d -s race -x 160 -y 40 '/bin/cat'
}
# live panes of the window that are sidebars, by marker or by start command
sidebars() {
    tmux -L "$name" list-panes -t "=race:" -F '#{pane_dead} #{@kovan-sidebar} #{pane_width} #{pane_start_command}' |
        awk '$1 == "0" && ($2 == "1" || $0 ~ / sidebar "?\$[0-9]+:@[0-9]+"?$/) { print $3 }'
}
race() {
    local first second
    XDG_RUNTIME_DIR="$runtime/a" "$bin" -L "$name" "${@:1:2}" open & first=$!
    XDG_RUNTIME_DIR="$runtime/b" "$bin" -L "$name" "${@:3:2}" open & second=$!
    wait "$first"
    wait "$second"
}

fresh
"$bin" -L "$name" open
single=$(sidebars)
[[ $(grep -c . <<<"$single") == 1 ]]

for round in 1 2 3 4 5; do
    fresh
    race -t race -t race
    widths=$(sidebars)
    if [[ $(grep -c . <<<"$widths") != 1 || $widths != "$single" ]]; then
        echo "round $round: sidebars of width [$(tr '\n' ' ' <<<"$widths")], single open gives $single" >&2
        exit 1
    fi
done
for round in 1 2 3; do
    fresh
    tmux -L "$name" new-session -d -t race -s grouped
    race -t race -t grouped
    widths=$(sidebars)
    if [[ $(grep -c . <<<"$widths") != 1 ]]; then
        echo "grouped round $round: $(grep -c . <<<"$widths") sidebars" >&2
        exit 1
    fi
done
echo 'PASS  concurrent opens without a shared launch lock leave one sidebar of normal width'
