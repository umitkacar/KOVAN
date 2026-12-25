#!/usr/bin/env bash
# Requires bash, jq, tmux and a built Kovan binary. Run from the project root.
# What the last server of a socket has kept, as data for a window: asked without starting a server and without removing anything,
# and brought back under its own name with the pin of each pane. Nobody's session is touched.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-kept.XXXXXX")
root=$(cd "$root" && pwd -P)
export HOME="$root" XDG_STATE_HOME="$root/state" XDG_RUNTIME_DIR="$root/run" TMUX_TMPDIR="$root" SHELL=/bin/sh TERM=xterm-256color
mkdir -p "$root/run" "$root/api" "$root/gone"
sock="$root/s"
state="$root/state/kovan"
long=a-name-that-is-longer-than-a-file-has-room-for
trap 'for s in main "$long" other fresh; do tmux -S "$sock" kill-session -t "=$s" 2>/dev/null || true; done; tmux -S "$root/tmux-$(id -u)/kovan" kill-session -t =main 2>/dev/null || true' EXIT
trap 'echo "kept: stopped at line $LINENO" >&2' ERR
fail() {
    echo "kept: $*" >&2
    exit 1
}
kept() { "$bin" -S "$sock" kept --json; }

# Nothing was ever kept, and no server runs.
[[ $(kept | jq -c '[.format, .running, .sessions]') == '[1,false,[]]' ]] || fail "at first: $(kept)"
[[ ! -e $sock && ! -e $state ]] || fail 'the question has made something'
if "$bin" kept --json 2>/dev/null; then fail 'no server was named, and it answered'; fi
echo 'PASS  nothing kept is an empty list, and the question starts no server'

work=(python3 -c 'import time; time.sleep(600)')
tmux -S "$sock" -f /dev/null new-session -d -s main -n api -x 160 -y 40 -c "$root/api" "${work[@]}"
tmux -S "$sock" set-option -pt '=main:0.0' @kovan-agent claude
tmux -S "$sock" split-window -d -h -t '=main:0' -c "$root/api" /bin/sh
tmux -S "$sock" new-window -d -t '=main:3' -n old -c "$root/gone" "${work[@]}"
tmux -S "$sock" set-option -pt '=main:3' @kovan-agent codex
tmux -S "$sock" new-session -d -s "$long" -c "$root/api" /bin/sh
"$bin" -S "$sock" -t main open
"$bin" -S "$sock" -t "$long" open
for _ in $(seq 100); do
    # The layout comes behind the file beside it.
    [[ $(find "$state" -name '*.json' 2>/dev/null | wc -l) -lt 2 ]] || break
    sleep 0.1
done
said=$(kept)
[[ $(jq -c '[.running, .sessions]' <<<"$said") == '[true,[]]' ]] || fail "while it runs: $said"
name=$(find "$state" -name 'workspace-v1-auto-*-main.json' | sed 's/.*workspace-v1-//; s/[.]json$//')
[[ $("$bin" -S "$sock" recover-workspace "$name" main --json | jq -c '[.done, .panes]') == '[false,[]]' ]] ||
    fail 'a session that runs was not left alone'
[[ $(tmux -S "$sock" list-sessions -F '#{session_name}' | sort | tr '\n' ' ') == "$long main " ]] || fail 'another session stands there'
echo 'PASS  what a living server keeps is no question, and its session stays its own'

# Who sat there is written before the layout. A server that ends between the two leaves nothing that nobody can place. Here the layout
# cannot be written at all, because something else stands in its place.
early="$state/workspace-v1-${name%-main}-early"
mkdir -p "$early.json/full"
tmux -S "$sock" new-session -d -s early -c "$root/api" /bin/sh
"$bin" -S "$sock" -t early open
for _ in $(seq 100); do
    [[ ! -e $early.agents ]] || break
    sleep 0.1
done
[[ $(jq -r .session "$early.agents") == early ]] || fail 'the layout is written before anybody knows whose it is'
tmux -S "$sock" kill-session -t '=early'
rmdir "$early.json/full" "$early.json"
echo 'PASS  who sat there is written first, and the layout behind it'

# An old file of an earlier server, which a start may remove. The question must not.
hash=$(cut -d- -f2 <<<"$name")
old="$state/workspace-v1-auto-$hash-1-1-main.json.1.tmp"
echo partial > "$old"
touch -d '2020-01-01' "$old" 2>/dev/null || touch -t 202001010000 "$old"
rmdir "$root/gone"
kill -9 "$(tmux -S "$sock" display-message -p '#{pid}')"
for _ in $(seq 50); do
    said=$(kept)
    [[ $(jq -c '[.sessions[].why] | unique' <<<"$said") != '[null]' ]] || break
    sleep 0.1
done
[[ $(jq -c '[.running, ([.sessions[] | [.name, .windows, .panes, .why]] | sort)]' <<<"$said") == "[false,[[\"$long\",1,1,null],[\"main\",2,3,null]]]" ]] ||
    fail "after the crash: $said"
[[ $(jq -c '.sessions[] | select(.name == "main") | .agents | map([.window, .folder, .agent])' <<<"$said") == \
    "[[\"0:api\",\"$root/api\",\"claude\"],[\"3:old\",\"$root/gone\",\"codex\"]]" ]] || fail "who sat there: $said"
[[ $(jq '[.sessions[].age_s] | max' <<<"$said") -lt 120 ]] || fail "the age: $said"
[[ -e $old ]] || fail 'the question has removed a file'
[[ $(jq -c '[.sessions[].last] | unique' <<<"$said") == '[true]' ]] || fail "of the last server: $said"
# The same socket in other words, and through a link: on a Mac /tmp is one.
mkdir -p "$root/work"
for other in "$root/./s" "$root//s" "$root/work/../s"; do
    [[ $("$bin" -S "$other" kept --json | jq -c '[.sessions[].name] | sort') == "[\"$long\",\"main\"]" ]] || fail "not found as $other"
done
if tmux -N -S "$sock" list-sessions 2>/dev/null; then fail 'the question has started a server'; fi
echo 'PASS  after a crash every session is offered by its whole name, with who sat where'

# What the file beside a checkpoint says about the name is not believed when it is another one.
name=$(jq -r '.sessions[] | select(.name == "main") | .checkpoint' <<<"$said")
beside="$state/workspace-v1-$name.agents"
cp -p "$beside" "$root/beside"
jq -c '.session = "other"' "$root/beside" > "$root/changed"
cat "$root/changed" > "$beside"
[[ $(kept | jq -c --arg n "$name" '.sessions[] | select(.checkpoint == $n) | [.name, .why]') == '["main",null]' ]] || fail "a wrong name: $(kept)"
# Without that file nobody can say whether the server has ended. A layout that a recovery would refuse is not offered either.
mv "$beside" "$root/away"
[[ $(kept | jq -c --arg n "$name" '.sessions[] | select(.checkpoint == $n) | [.name, .why, .panes]') == '["main","unknown",3]' ]] || fail "without it: $(kept)"
cp -p "$state/workspace-v1-$name.json" "$root/layout"
echo '[{' > "$state/workspace-v1-$name.json"
[[ $(kept | jq -c --arg n "$name" '.sessions[] | select(.checkpoint == $n) | [.why, .panes]') == '["unreadable",0]' ]] || fail "half a file: $(kept)"
cat "$root/layout" > "$state/workspace-v1-$name.json"
cat "$root/beside" > "$beside"
chmod 600 "$beside"
[[ $(kept | jq -c --arg n "$name" '.sessions[] | select(.checkpoint == $n) | [.name, .why]') == '["main",null]' ]] || fail "as it was: $(kept)"
echo 'PASS  a name that does not fit, a missing file and half a layout are said and not offered'

"$bin" -S "$sock" recover-workspace "$name" main --json > "$root/back"
[[ $(wc -l < "$root/back") -eq 1 ]] || fail "more than one line: $(cat "$root/back")"
[[ $(jq -c '[.format, .done, .session, .whole]' "$root/back") == '[1,true,"main",false]' ]] || fail "$(cat "$root/back")"
[[ $(jq -c '.panes | map([.window, .place, .folder_gone, .agent, .line])' "$root/back") == \
    '[[0,0,false,"claude","claude --continue"],[0,1,false,null,null],[3,0,true,"codex",null]]' ]] || fail "$(cat "$root/back")"
# The sidebar stands there again as well, and is no pane of the layout.
now=$(tmux -S "$sock" list-panes -s -t '=main:' -F '#{?@kovan-sidebar,,#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}}' | grep . | tr -d '$@%' | sort)
[[ $(jq -r '.panes[].pin' "$root/back" | sort) == "$now" ]] || fail "the pins: $(cat "$root/back"), and there is: $now"
[[ $(tmux -S "$sock" list-sessions -F '#{session_name}') == main ]] || fail 'something else stands there, too'
[[ -e $state/workspace-v1-$name.json ]] || fail 'the checkpoint is gone although a folder was missing'
for pane in $(tmux -S "$sock" list-panes -s -t '=main:' -F '#{pane_id}'); do
    screen=$(tmux -S "$sock" capture-pane -p -t "$pane")
    [[ $screen != *claude* && $screen != *codex* ]] || fail "something was typed in $pane: $screen"
done
echo 'PASS  it comes back under its own name, each pane with its pin, and nothing is typed'

# The other one is still asked about, although a server runs now and keeps its own.
[[ $(kept | jq -c '[.running, ([.sessions[] | [.name, .last, .why]] | sort)]') == "[true,[[\"$long\",true,null],[\"main\",true,null]]]" ]] || fail "the others have gone from the list: $(kept)"
# This one is whole, so its checkpoint goes with it.
other=$(jq -r --arg n "$long" '.sessions[] | select(.name == $n) | .checkpoint' <<<"$said")
[[ $("$bin" -S "$sock" recover-workspace "$other" "$long" --json | jq -c '[.done, .whole, (.panes | length)]') == '[true,true,1]' ]] || fail 'the second one'
[[ ! -e $state/workspace-v1-$other.json && ! -e $state/workspace-v1-$other.agents ]] || fail 'a used checkpoint was kept'
if "$bin" -S "$sock" recover-workspace "$other" again --json > "$root/none" 2>/dev/null; then fail 'a checkpoint that has gone came back'; fi
[[ ! -s $root/none ]] || fail "half an answer: $(cat "$root/none")"
echo 'PASS  a whole one retires its checkpoint, and a failure is no answer'

# It ends once more, at once and not 30 seconds later: before the sidebar has looked again. Both come back under their names, and the
# older layout of "main", which stayed because a folder was gone, is not named beside the new one.
[[ -e $state/workspace-v1-$name.json ]] || fail 'the older layout has gone too early'
pid=$(tmux -S "$sock" display-message -p '#{pid}')
kill -9 "$pid"
for _ in $(seq 50); do
    said=$(kept)
    [[ $(jq -c '[.sessions[].why] | unique' <<<"$said") != '[null]' || $(jq .running <<<"$said") != false ]] || break
    sleep 0.1
done
[[ $(jq -c '[.sessions[] | [.name, .last]] | sort' <<<"$said") == "[[\"$long\",true],[\"main\",true]]" ]] || fail "after the second crash: $said"
[[ $(jq -r '.sessions[].checkpoint' <<<"$said" | cut -d- -f4 | sort -u) == "$pid" ]] || fail "of another server: $said"
echo 'PASS  a second crash at once loses nothing, and the later layout of a name is the one that counts'

# One comes back and the server ends again: the other one is of a server before the last, and still asked about.
other=$(jq -r '.sessions[] | select(.name == "main") | .checkpoint' <<<"$said")
# KOVAN knows the start of a server to the second. A quick computer began two in the same one, and both were the last.
sleep 1.1
"$bin" -S "$sock" recover-workspace "$other" main --json > /dev/null
kill -9 "$(tmux -S "$sock" display-message -p '#{pid}')"
for _ in $(seq 50); do
    said=$(kept)
    [[ $(jq -c '[.sessions[].why] | unique' <<<"$said") != '[null]' || $(jq .running <<<"$said") != false ]] || break
    sleep 0.1
done
[[ $(jq -c '[.sessions[] | [.name, .last]] | sort' <<<"$said") == "[[\"$long\",false],[\"main\",true]]" ]] || fail "after the third crash: $said"
echo 'PASS  what nobody has brought back is still named behind a later server'

# KOVAN keeps sessions with names that it would not give itself. They come back, and nothing in a name is a command.
# The path has no dot, which tmux would change in a name.
odd='müşteri #(touch $HOME/ran) & my work'
tmux -S "$sock" -f /dev/null new-session -d -s plain -c "$root/api" /bin/sh
tmux -S "$sock" rename-session -t '=plain' -- "${odd//#/##}"
odd=$(tmux -S "$sock" list-sessions -F '#{session_name}')
sid=$(tmux -S "$sock" list-sessions -F '#{session_id}')
tmux -S "$sock" set-option -t "$sid" @kovan-session 1
TMUX="$sock,1,0" TMUX_PANE=$(tmux -S "$sock" list-panes -s -t "$sid" -F '#{pane_id}') "$bin" open
for _ in $(seq 100); do
    beside=$(grep -lsF 'my work' "$state"/workspace-v1-auto-*.agents) || true
    [[ -z $beside || ! -e ${beside%.agents}.json ]] || break
    sleep 0.1
done
kill -9 "$(tmux -S "$sock" display-message -p '#{pid}')"
for _ in $(seq 50); do
    said=$(kept)
    [[ $(jq .running <<<"$said") != false ]] || break
    sleep 0.1
done
other=$(jq -r --arg n "$odd" '.sessions[] | select(.name == $n and .why == null) | .checkpoint' <<<"$said")
[[ -n $other ]] || fail "the odd name is not named: $said"
[[ $("$bin" -S "$sock" recover-workspace "$other" "$odd" --json | jq -c '[.done, .whole]') == '[true,true]' ]] || fail 'the odd name does not come back'
[[ $(tmux -S "$sock" list-sessions -F '#{session_name}') == "$odd" ]] || fail "another name: $(tmux -S "$sock" list-sessions -F '#{session_name}')"
sleep 1
[[ ! -e $root/ran ]] || fail 'a name was run as a command'
if "$bin" -S "$sock" recover-workspace "$other" 'some other name' --json 2>/dev/null; then fail 'an odd name that nobody has kept was taken'; fi
tmux -S "$sock" kill-session -t "$sid" 2>/dev/null || true
echo 'PASS  a name with blanks, letters of other alphabets and signs of tmux comes back as it was'

# By the name of a server, as by its socket.
"$bin" start --detach main > /dev/null
[[ $("$bin" -L kovan kept --json | jq -r '.socket') == "$(tmux -S "$root/tmux-$(id -u)/kovan" display-message -p '#{socket_path}')" ]] || fail 'another socket'
echo 'PASS  a server by its name is the same as by its socket'
