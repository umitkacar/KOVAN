#!/usr/bin/env bash
# printed_ms: the pane's own output moves it, and nothing else does. Own server; each program prints by itself.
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

# printed PANE: its time, or null
printed() {
    "$bin" -S "$socket" snapshot > "$dir/shot.json"
    jq -e '(.panes|length)==3 and all(.panes[]; .printed_ms==null or (.printed_ms>0 and .printed_ms<=.captured_ms
        and .printed_ms%1000==0))' "$dir/shot.json" >/dev/null || fail "$(cat "$dir/shot.json")"
    jq --argjson p "$1" '.panes[]|select(.pin.pane==$p).printed_ms' "$dir/shot.json"
}
# prints FILE: the program behind it prints now
prints() {
    : > "$dir/$1"
    for _ in {1..100}; do [[ -e $dir/$1.done ]] && break; sleep 0.02; done
    mv "$dir/$1.done" "$dir/$1.seen" || fail "nothing was printed"
    sleep 0.1
}

sleep 0.3
[[ $(printed 0) == null ]] || fail "a time before the first output"
prints one
own=$(printed 0)
[[ $own =~ ^[0-9]+$ && $(printed 1) == null ]] || fail "own output gave '$own'"

# Silence, the pane beside it, another window, and a window that somebody selects and leaves again.
sleep 1.2
prints two
prints three
t select-window -t "=active:second"
sleep 1.2
t select-window -t "=active:first"
[[ $(printed 0) -eq $own ]] || fail "something else moved it"
[[ $(printed 1) -gt $own && $(printed 2) -gt $own ]] || fail "the others have no time of their own"

prints one
[[ $(printed 0) -gt $own ]] || fail "own output did not move it"

# The first output comes while a pass is on its way. That pass says nothing of it, and the time that the next one gives
# is that of the output: it does not move when nothing more is printed.
t new-window -d -t "=active:" -n late /bin/sh "$dir/printer.sh" "$dir/four"
t set-environment -g KOVAN_TEST_PRINT "$dir/four"
t set-hook -g after-list-clients "run-shell 'sleep 1.05; : > \"\$KOVAN_TEST_PRINT\"; sleep 0.3'"
during=$("$bin" -S "$socket" snapshot --clients | jq '.captured_ms as $at|.panes[]|select(.pin.pane==3)|.printed_ms==null and .captured_ms==$at')
t set-hook -gu after-list-clients
[[ $during == true && -e $dir/four.done ]] || fail "an output after the start of the pass: $during"
after=$("$bin" -S "$socket" snapshot | jq '.panes[]|select(.pin.pane==3).printed_ms')
sleep 1.2
[[ $after -gt $own && $("$bin" -S "$socket" snapshot | jq '.panes[]|select(.pin.pane==3).printed_ms') -eq $after ]] || fail "it moved: $after"
echo "PASS  before and during the first output, own output, silence, a neighbour, another window and a selected window"
