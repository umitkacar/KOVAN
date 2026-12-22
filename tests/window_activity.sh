#!/usr/bin/env bash
# window_activity_ms: what moves it, and what does not. Own server; each program prints by itself.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[*]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-active.XXXXXX")
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
t() { tmux -S "$socket" "$@"; }
trap 'if [[ -S $socket ]]; then t kill-session -t "=active" 2>/dev/null || true; fi' EXIT

# Prints one line each time the file appears, and nothing else.
cat > "$dir/printer.sh" <<'EOF'
while :; do
    if [ -e "$1" ]; then mv "$1" "$1.done"; echo x; fi
    sleep 0.05
done
EOF
# Two windows. The first has two panes, the second is there to be selected.
t -f /dev/null new-session -d -s active -n first -x 80 -y 24 /bin/sh "$dir/printer.sh" "$dir/one"
t split-window -d -t "=active:first" /bin/sh "$dir/printer.sh" "$dir/two"
t new-window -d -t "=active:" -n second /bin/sh "$dir/printer.sh" "$dir/three"

activity() {
    "$bin" -S "$socket" snapshot > "$dir/shot.json"
    jq -e '(.panes|length)==3 and all(.panes[]; .window_activity_ms>0 and .window_activity_ms<=.captured_ms
        and .window_activity_ms%1000==0)' "$dir/shot.json" >/dev/null || fail "$(cat "$dir/shot.json")"
    jq --argjson p "$1" '.panes[]|select(.pin.pane==$p).window_activity_ms' "$dir/shot.json"
}
# prints FILE: the program behind it prints now
prints() {
    : > "$dir/$1"
    for _ in {1..100}; do [[ -e $dir/$1.done ]] && break; sleep 0.02; done
    mv "$dir/$1.done" "$dir/$1.seen" || fail "nothing was printed"
    sleep 0.1
}

sleep 0.3
before=$(activity 0)
sleep 1.2
[[ $(activity 0) -eq $before ]] || fail "silence moved it"

prints one
own=$(activity 0)
[[ $own -gt $before ]] || fail "own output did not move it"

# tmux keeps one time for a window. The silent pane beside it gets the time of its neighbour.
sleep 1.2
prints two
beside=$(activity 0)
[[ $beside -gt $own && $(activity 1) -eq $beside ]] || fail "the neighbour did not move it"
sleep 1.2
prints three
[[ $(activity 0) -eq $beside && $(activity 2) -gt $beside ]] || fail "another window moved it"

# No output at all: somebody selects another window and comes back. This is why the name does not say "printed".
text=$(t capture-pane -p -t "=active:first.0")
t select-window -t "=active:second"
sleep 1.2
t select-window -t "=active:first"
[[ $(activity 0) -gt $beside && $(t capture-pane -p -t "=active:first.0") == "$text" ]] || fail "selecting did not move it"
echo "PASS  silence, own output, a neighbour, another window and a selected window"
