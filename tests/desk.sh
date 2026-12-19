#!/usr/bin/env bash
# Three test-only servers: terminal emulator, source, and Kovan's private layout.
# The source contains only cat processes and never receives targeted input.
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-rail.XXXXXX")
source_socket="$root/source.sock"
display="$root/display.sock"
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color
cleanup() {
    if [[ -S "$display" ]]; then tmux -S "$display" kill-session -t '=display' 2>/dev/null || true; fi
    if [[ -S "$source_socket" ]]; then
        tmux -S "$source_socket" kill-session -t '=studio' 2>/dev/null || true
        tmux -S "$source_socket" kill-session -t '=other' 2>/dev/null || true
    fi
}
trap cleanup EXIT
tmux -S "$source_socket" -f /dev/null new-session -d -s studio -n first -x 100 -y 24 /bin/cat -u
tmux -S "$source_socket" new-session -d -s other -n second -x 100 -y 24 /bin/cat -u
tmux -S "$source_socket" new-window -d -t studio: -n third /bin/cat -u
ids() { tmux -S "$source_socket" list-panes -a -F '#{pane_id} #{pane_pid}' | sort; }
before=$(ids)
args=(--interactive)
if [[ ${1:-} == operator ]]; then
    bash scripts/install.sh "$bin" "$root/install" >/dev/null
    bin="$root/install/bin/kovan"
    grant="$root/install/lib/kovan/operator.toml"
    printf 'socket = "%s"\nfile = "%s"\n' "$source_socket" "$root/observations.json" > "$root/install/lib/kovan/activity.toml"
    printf '[[group]]\nname="Local"\nsession="studio"\n' > "$root/groups.toml"
    args=(--operator --groups "$root/groups.toml")
    deny() {
        tmux -S "$display" -f /dev/null new-session -d -s display -x 140 -y 32 \
            /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$source_socket" -t studio desk "$@"
        for try in {1..80}; do
            if ! tmux -S "$display" has-session -t '=display' 2>/dev/null; then break; fi
            sleep .05
        done
        if tmux -S "$display" has-session -t '=display' 2>/dev/null; then exit 1; fi
        [[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] || fail "desk.sh:40"
    }
    deny "${args[@]}"
    printf 'socket = "%s"\nkeyboard = true\n' "$root/wrong.sock" > "$grant"
    chmod 600 "$grant"
    deny "${args[@]}"
    printf 'socket = "%s"\nkeyboard = true\n' "$source_socket" > "$grant"
    chmod 644 "$grant"
    deny "${args[@]}"
    chmod 600 "$grant"
    deny --interactive
    echo 'PASS  no grant, wrong socket, exposed file and ordinary interactive mode refused'
fi
tmux -S "$display" -f /dev/null new-session -d -s display -x 140 -y 32 \
    /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$source_socket" -t studio desk "${args[@]}"
screen() { tmux -S "$display" capture-pane -p -t '=display:'; }
wait_text() {
    for try in {1..120}; do
        if [[ $(screen) == *"$1"* ]]; then return 0; fi
        sleep .05
    done
    screen
    echo "Missing marker $1" >&2
    return 1
}
input() { tmux -S "$display" send-keys -t '=display:' "$@"; }
wait_text KOVAN
# The right terminal's status line already shows "third" before discovery.
# Only the rail can show the window in the other session.
wait_text second
client=$(tmux -S "$source_socket" list-clients -F '#{client_pid}')
[[ -n "$client" ]] || fail "desk.sh:71"
flags=$(tmux -S "$source_socket" list-clients -F '#{client_flags}')
[[ $flags == *ignore-size* && $flags != *read-only* ]] || fail "desk.sh:73"
if [[ ${1:-} == operator ]]; then
    input / first
    wait_text "/ first"
    [[ -z $(tmux -S "$source_socket" capture-pane -p -t studio:first) ]] || fail "desk.sh:77"
    input Enter
    sleep .15
fi
for i in first second third; do
    if [[ "$i" != first ]]; then
        input F9
        sleep .15
        input / "$i"
        wait_text "/ $i"
        input Enter
    fi
    for try in {1..80}; do
        now=$(tmux -S "$source_socket" list-clients -F '#{client_pid} #{window_name}')
        [[ "$now" == "$client $i" ]] && break
        sleep .05
    done
    [[ "$now" == "$client $i" ]] || fail "desk.sh:94"
    sleep .1
    input -l "typed-$i"
    wait_text "typed-$i"
    wait_text KOVAN
done
for item in studio:first studio:third other:second; do
    [[ $(tmux -S "$source_socket" capture-pane -p -t "$item") == "typed-${item#*:}" ]] || fail "desk.sh:101"
done
input C-b d
for try in {1..100}; do
    [[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] && break
    sleep .05
done
[[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] || fail "desk.sh:108"
[[ $(ids) == "$before" ]] || fail "desk.sh:109"
echo "PASS  persistent rail, three distinct input paths, same client and preserved sources"
