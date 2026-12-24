#!/usr/bin/env bash
# Three test-only servers: terminal emulator, source, and Kovan's private layout.
# The source contains only cat processes and never receives targeted input.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
source "$(dirname "$0")/test-root.sh"
test_root kv-rail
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
    # Keep the negative control permanently unconfigured, even on repeat runs.
    for prefix in "$root/without-grant" "$root/install"; do
        refresh_pair "$bin" "$prefix"
        bash scripts/install.sh "$bin" "$prefix" >/dev/null
        printf 'socket = "%s"\nfile = "%s"\n' "$source_socket" "$root/observations.json" > "$prefix/lib/kovan/activity.toml"
    done
    [[ ! -e $root/without-grant/lib/kovan/operator.toml ]] || fail "unexpected grant"
    bin="$root/without-grant/bin/kovan"
    grant="$root/install/lib/kovan/operator.toml"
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
        [[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] || fail
    }
    deny "${args[@]}"
    bin="$root/install/bin/kovan"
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
[[ -n "$client" ]] || fail
flags=$(tmux -S "$source_socket" list-clients -F '#{client_flags}')
[[ $flags == *ignore-size* && $flags != *read-only* ]] || fail
if [[ ${1:-} == operator ]]; then
    input / first
    wait_text "/ first"
    [[ -z $(tmux -S "$source_socket" capture-pane -p -t studio:first) ]] || fail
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
    [[ "$now" == "$client $i" ]] || fail
    sleep .1
    input -l "typed-$i"
    wait_text "typed-$i"
    wait_text KOVAN
done
for item in studio:first studio:third other:second; do
    [[ $(tmux -S "$source_socket" capture-pane -p -t "$item") == "typed-${item#*:}" ]] || fail
done
# F9 and F10 name a side. Pressed again they stay there, so no key for the rail reaches an agent.
input F10
input F10
sleep .15
input -l " twice"
wait_text "typed-third twice"
input F9
input F9
sleep .15
input / first
wait_text "/ first"
[[ $(tmux -S "$source_socket" capture-pane -p -t studio:third) == "typed-third twice" ]] || fail "a key for the rail reached the terminal"
# The desk's own menu can zoom the terminal. F9 still leads back to the rail.
input F10
sleep .15
pid=$(tmux -S "$display" display-message -p -t '=display:' '#{pane_pid}')
own=$(ps -ax -o ppid=,args= | awk -v p="$pid" '$1==p {for (i=2;i<NF;i++) if ($i=="-L") print $(i+1)}')
[[ $own == kovan-desk-* ]] || fail "the server of the desk was not found: $own"
tmux -L "$own" resize-pane -Z -t desk:.1
input F9
sleep .15
[[ $(tmux -L "$own" display-message -p -t desk: '#{pane_index} #{window_zoomed_flag}') == '0 0' ]] || fail "F9 stays in a zoomed terminal"
input F10
sleep .15
input C-b d
for try in {1..100}; do
    [[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] && break
    sleep .05
done
[[ -z $(tmux -S "$source_socket" list-clients -F '#{client_pid}') ]] || fail
[[ $(ids) == "$before" ]] || fail
echo "PASS  persistent rail, three distinct input paths, same client and preserved sources"
# #175: the same desk in Turkish, chosen by KOVAN_LANGUAGE.
for try in {1..100}; do
    tmux -S "$display" has-session -t '=display' 2>/dev/null || break
    sleep .05
done
tmux -S "$display" kill-session -t '=display' 2>/dev/null || true
tmux -S "$display" -f /dev/null new-session -d -s display -x 140 -y 32 \
    /usr/bin/env -u TMUX -u TMUX_PANE KOVAN_LANGUAGE=tr "$bin" -S "$source_socket" -t studio desk "${args[@]}"
wait_text panel || fail "no Turkish pane count"
wait_text "Tuşlar" || fail "no Turkish rail footer"
[[ $(screen) != *" panes"* ]] || fail "English pane count in a Turkish desk"
echo "PASS  the desk speaks Turkish with KOVAN_LANGUAGE=tr"
