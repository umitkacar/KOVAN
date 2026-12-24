#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-run.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state"
display="$root/view"
task='Check the draft $HOME with spaces'
mkdir "$root/project files"
cleanup() {
    if [[ -S "$display" ]]; then tmux -S "$display" kill-session -t '=view' 2>/dev/null || true; fi
    # The server is this test's own (TMUX_TMPDIR above). Also after a failure nothing of it stays behind.
    tmux -L kovan kill-server 2>/dev/null || true
}
trap cleanup EXIT
trap 'echo "Launch failed at $LINENO" >&2' ERR
for action in cancel launch; do
    tmux -S "$display" -f /dev/null new-session -d -s view -x 135 -y 30 \
        /usr/bin/env -u TMUX -u TMUX_PANE "$bin" launch shell "$root/project files" "$task"
    for i in {1..100}; do
        frame=$(tmux -S "$display" capture-pane -p -t '=view:')
        if [[ $frame == *'Press Enter to launch'* ]]; then break; fi
        sleep .04
    done
    [[ $frame == *"$task"* && $frame == *'project files'* ]] || fail
    if tmux -N -L kovan list-sessions >/dev/null 2>&1; then exit 1; fi
    if [[ $action == cancel ]]; then
        tmux -S "$display" send-keys -t '=view:' q Enter
        for i in {1..100}; do
            if ! tmux -S "$display" has-session -t '=view' 2>/dev/null; then break; fi
            sleep .04
        done
        if tmux -N -L kovan list-sessions >/dev/null 2>&1; then exit 1; fi
    else
        tmux -S "$display" send-keys -t '=view:' Enter
    fi
done
for i in {1..100}; do
    session=$(tmux -N -L kovan list-sessions -F '#{session_name}' 2>/dev/null || true)
    if [[ $session == task-* ]] && [[ $(tmux -L kovan list-panes -t "=$session:" -F '#{pane_id}'|wc -l) -eq 2 ]]; then break; fi
    sleep .04
done
[[ $session == task-* && $session != *$'\n'* ]] || fail
"$bin" -L kovan -t "$session" list |jq -e --arg task "$task" 'length==1 and .[0].task==$task' >/dev/null
folder=$(tmux -L kovan display-message -pt "=$session:" '#{pane_current_path}')
[[ $folder -ef "$root/project files" ]] || fail
[[ $(tmux -L kovan list-panes -t "=$session:" -F '#{pane_id}' |wc -l) -eq 2 ]] || fail
# The same dress as `kovan start`, option for option.
"$bin" start --detach dressed >/dev/null
look() { tmux -L kovan show-options -t "=$1:" | grep -v "^default-size "; tmux -L kovan show-options -w -t "=$1:"; }
[[ $(look "$session") == *' KOVAN '* && $(look "$session") == "$(look dressed)" ]] || fail "$(diff <(look "$session") <(look dressed))"
tmux -L kovan kill-session -t '=dressed'
echo 'PASS  cancel, one Enter, private session, exact task label, working directory and sidebar'
