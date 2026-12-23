#!/usr/bin/env bash
# kovan question: what an agent asks, read from its screen. Stand-in agents with made-up screens on a private server.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
here=$(cd "$(dirname "$0")" && pwd)
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-ask.XXXXXX")
export HOME="$dir" SHELL=/bin/sh TERM=xterm-256color
socket="$dir/s"
over() {
    if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=ask" 2>/dev/null || true; fi
    if [[ -f $dir/app/bin/kovan ]]; then : > "$dir/app/bin/kovan"; fi
}
trap over EXIT

# Without a pane: each screen has its whole answer.
for screen in "$here"/questions/*.txt; do
    name=$(basename "$screen" .txt)
    "$bin" classify --agent "${name%%-*}" --question < "$screen" > "$dir/answer" || fail "$name"
    [[ $(jq -S . "$dir/answer") == "$(jq -S . "$here/questions/$name.json")" ]] || fail "$name: $(cat "$dir/answer")"
done
if printf 'x' | "$bin" classify --agent nobody --question >"$dir/out" 2>/dev/null; then fail "an unknown agent"; fi
if printf '  Earlier messages available\n' | "$bin" classify --agent codex --question >"$dir/out" 2>/dev/null; then fail "a scrolled agent"; fi
[[ ! -s $dir/out ]] || fail "an answer beside an error"

# The agent is a shell with the name of the program. It draws a screen and waits.
mkdir -p "$dir/bin"
cp /bin/bash "$dir/bin/claude"
cp /bin/bash "$dir/bin/codex"
# macOS ends a copy of its own bash at once; signed again, here, it runs.
if [[ $(uname) == Darwin ]]; then codesign -s - -f "$dir/bin/claude" "$dir/bin/codex" 2>/dev/null; fi
cat > "$dir/agent.sh" <<'EOF'
stty -echo
echo $$ > "$1.pid"
draw() { printf '\033[H\033[2J\033[3J'; printf '%s' "$(cat "$1")"; }
draw "$1"
while IFS= read -r next; do
    case $next in
        "hook "*) printf '%s' "${next#hook }" | "$KOVAN" hook claude ;;
        *) draw "$next" ;;
    esac
    : > "$1.seen"
done
EOF
export KOVAN="$bin"
mark() { printf '%s/%s' "$dir" "$1"; }
open() { # WINDOW AGENT SCREEN
    cp "$3" "$(mark "$1")"
    tmux -S "$socket" new-window -d -t ask: -n "$1" "'$dir/bin/$2' '$dir/agent.sh' '$(mark "$1")'; sleep 60"
}
tell() { # WINDOW LINE
    local n
    if [[ -e $(mark "$1").seen ]]; then : > "$dir/empty"; mv "$(mark "$1").seen" "$dir/seen.$RANDOM$RANDOM"; fi
    tmux -S "$socket" send-keys -l -t "=ask:$1" "$2"
    tmux -S "$socket" send-keys -t "=ask:$1" Enter
    for n in {1..200}; do [[ -e $(mark "$1").seen ]] && return 0; sleep 0.02; done
    fail "$1 did not take: $2"
}
pin() { tmux -S "$socket" display-message -p -t "=ask:$1" '#{pid}.#{start_time}.#{s/^.//:session_id}.#{s/^.//:window_id}.#{s/^.//:pane_id}.#{pane_pid}'; }
question() { "$bin" -S "$socket" question "$(pin "$1")" --json; }
shows() { # WINDOW NAME: until the screen is there
    local n
    for n in {1..100}; do
        if question "$1" > "$dir/doc" 2>"$dir/err" &&
            [[ $(jq -S .question "$dir/doc") == "$(jq -S . "$here/questions/$2.json")" ]]; then return 0; fi
        sleep 0.05
    done
    fail "$1 $2: $(cat "$dir/doc" "$dir/err")"
}
refuses() { # WORDS PIN
    if "$bin" -S "$socket" question "$2" > "$dir/out" 2> "$dir/err"; then fail "an answer: $(cat "$dir/out")"; fi
    [[ ! -s $dir/out ]] || fail "JSON beside an error"
    grep -q "$1" "$dir/err" || fail "$(cat "$dir/err")"
}

tmux -S "$socket" -f /dev/null new-session -d -s ask -n shell -x 100 -y 40 /bin/sh
open claude claude "$here/questions/claude-command.txt"
open codex codex "$here/questions/codex-choice.txt"
shows claude claude-command
jq -e --arg pin "$(pin claude)" '
    .version == 1 and (.captured_ms|type) == "number" and (.process|keys) == ["pid","started"] and
    ([.pin.server,.pin.started,.pin.session,.pin.window,.pin.pane,.pin.pid]|map(tostring)|join(".")) == $pin and
    keys == ["captured_ms","pin","process","question","version"]' "$dir/doc" >/dev/null || fail "$(cat "$dir/doc")"
shows codex codex-choice

# The attributes and the links of Claude Code are no part of a text.
printf '%b' "$(sed -e 's/npm run clean -- --all$/\\033[1mnpm\\033[0m \\033]8;;https:\/\/example.com\\033\\\\run\\033]8;;\\033\\\\ clean -- --all/' "$here/questions/claude-command.txt")" > "$dir/styled"
grep -q 'example.com' "$dir/styled" || fail "no style"
tell claude "$dir/styled"
shows claude claude-command

# One dialog after another, and none.
tell claude "$here/questions/claude-plan.txt"
shows claude claude-plan
tell claude "$here/questions/claude-none.txt"
shows claude claude-none
[[ $(jq -c .question "$dir/doc") == null ]] || fail "$(cat "$dir/doc")"

# The time comes from the hook alone, and only on Linux.
tell claude "$here/questions/claude-command.txt"
shows claude claude-command
if [[ $(uname) == Linux ]]; then
    before=$(date +%s%3N)
    tell claude 'hook {"hook_event_name":"PermissionRequest","tool_name":"Bash"}'
    question claude > "$dir/doc"
    jq -e --argjson before "$before" '.question.since_ms >= $before - 1000 and .question.since_ms <= .captured_ms' "$dir/doc" >/dev/null ||
        fail "$(cat "$dir/doc")"
    jq -e --slurpfile want "$here/questions/claude-command.json" '(.question|del(.since_ms)) == $want[0]' "$dir/doc" >/dev/null || fail "more than the time"
    # Two at once: nobody can tell which one is on the screen.
    tell claude 'hook {"hook_event_name":"PermissionRequest","agent_id":"x","tool_name":"Read"}'
    question claude | jq -e '.question|has("since_ms")|not' >/dev/null || fail "a guessed time"
fi

# No evidence is not "no question".
keys=$(tmux -S "$socket" display-message -p -t '=ask:claude' '#{history_size}.#{cursor_x}.#{cursor_y}')
tmux -S "$socket" copy-mode -t '=ask:claude'
refuses 'copy mode' "$(pin claude)"
tmux -S "$socket" send-keys -t '=ask:claude' -X cancel
shows codex codex-choice
question claude >/dev/null || fail "after copy mode"
refuses 'no agent' "$(pin shell)"
here_now=$(pin claude)
refuses 'target moved, closed or unavailable' "${here_now%.*}.1"
refuses 'invalid pane identity' "$(pin claude) more"
old=$(pin codex)
tmux -S "$socket" respawn-pane -k -t '=ask:codex' "'$dir/bin/codex' '$dir/agent.sh' '$(mark codex)'"
refuses 'target moved, closed or unavailable' "$old"
shows codex codex-choice
# The pane, or only the agent in it, is another one before the screen is read: no word of it comes out.
mkdir -p "$dir/app/bin" "$dir/app/lib/kovan"
cp "$bin" "$dir/app/bin/kovan"
cat > "$dir/app/lib/kovan/tmux" <<CORE
#!/bin/sh
for word do
    if [ "\$word" = capture-pane ] && [ -s '$dir/swap' ]; then
        name=\$(cat '$dir/swap')
        : > '$dir/swap'
        old=\$(cat "$dir/\$name.pid")
        if [ "\$name" = codex ]; then
            '$(command -v tmux)' -S '$socket' respawn-pane -k -t '=ask:codex'
        else
            kill "\$old"
        fi
        while [ "\$(cat "$dir/\$name.pid")" = "\$old" ]; do sleep 0.02; done
    fi
done
exec '$(command -v tmux)' "\$@"
CORE
chmod +x "$dir/app/lib/kovan/tmux"
cp "$here/questions/claude-command.txt" "$(mark two)"
one="'$dir/bin/claude' '$dir/agent.sh' '$(mark two)'"
tmux -S "$socket" new-window -d -t ask: -n two "$one; $one; sleep 60"
shows two claude-command
plain=$bin
bin="$dir/app/bin/kovan"
: > "$dir/swap"
shows two claude-command
for name in codex two; do
    now=$(pin "$name")
    echo "$name" > "$dir/swap"
    refuses 'target moved, closed or unavailable' "$now"
    [[ ! -s $dir/swap ]] || fail "$name was not replaced"
done
shows two claude-command
bin=$plain
# It only reads.
[[ $(tmux -S "$socket" display-message -p -t '=ask:claude' '#{history_size}.#{cursor_x}.#{cursor_y}') == "$keys" ]] || fail "the pane changed"
echo 'PASS  the question of an agent from its screen, its time from the hook, and an error where nothing can be seen'
