#!/usr/bin/env bash
# One request to tmux reads the screens of all agents, whatever happens to one of them meanwhile.
# KOVAN_PLAIN_TMUX names the folder of another tmux, for example of Ubuntu's 3.4: then the server is one of those.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
test_root kv-screens
dir=$root
export HOME="$dir" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$dir/state"
one="$dir/s"
real=$(command -v tmux)
if [[ -n ${KOVAN_PLAIN_TMUX:-} ]]; then PATH="$KOVAN_PLAIN_TMUX:$PATH"; fi
# The slot stays for the next run. The copy of the program in it is large, so it is emptied.
over() {
    if [[ -S $one ]]; then tmux -S "$one" kill-session -t "=snap" 2>/dev/null || true; fi
    if [[ -f $dir/app/bin/kovan ]]; then : > "$dir/app/bin/kovan"; fi
}
trap over EXIT
tmux -S "$one" -f /dev/null new-session -d -s snap -n plain -x 100 -y 30 /bin/cat

# A core of our own counts the requests, and closes a pane behind the list and before the screens.
mkdir -p "$dir/app/bin" "$dir/app/lib/kovan"
cp -p "$bin" "$dir/app/bin/kovan"
# A core that stands in front of the real one is asked only when questions go by a program (src/mux/wire.rs).
export KOVAN_ASK_BY_PROGRAM=1
cat > "$dir/app/lib/kovan/tmux" <<CORE
#!/bin/sh
printf '%s\n' "\$*" >> '$dir/requests'
for word do
    if [ "\$word" = source-file ]; then
        if [ "\$(cat '$dir/takes')" = none ]; then exit 1; fi
        '$real' -S '$one' kill-window -t '=snap:gone' 2>/dev/null
    fi
done
exec '$real' "\$@"
CORE
chmod +x "$dir/app/lib/kovan/tmux"
line='────────────────────────────────────────'
question="● Bash command\n   npm run clean\n$line\nDo you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel · Tab to amend"
working='• Working (1m 4s • esc to interrupt)\n'
idle='› Ask Codex to do anything\nGPT-6.x Astra · demo · medium\n← to return · ? for shortcuts'
agent() { # NAME AGENT SCREEN
    printf "$3" > "$dir/screen-$1"
    tmux -S "$one" new-window -d -t snap: -n "$1" "cat '$dir/screen-$1'; exec cat"
    tmux -S "$one" set-option -p -t "=snap:$1" @kovan-agent "$2"
}
echo one > "$dir/takes"
reads() { # SKIPPED SOURCE-FILES CAPTURES
    : > "$dir/requests"
    "$dir/app/bin/kovan" -S "$one" snapshot --names > "$dir/many.json" || fail "no reading"
    jq -r '.panes[] | (.window | sub("^[0-9]+ "; "")) + " " + .state' "$dir/many.json" | sort | tr '\n' ',' > "$dir/states"
    [[ $(cat "$dir/states") == 'asks blocked,plain unknown,rests idle,works working,' ]] || fail "states: $(cat "$dir/states")"
    [[ $(jq .skipped "$dir/many.json") == "$1" ]] || fail "skipped: $(jq .skipped "$dir/many.json")"
    [[ $(grep -c ' source-file ' "$dir/requests") == "$2" && $(grep -c ' capture-pane ' "$dir/requests") == "$3" ]] ||
        fail "$(cat "$dir/requests")"
}
agent asks claude "$question"
agent gone codex "$working"
agent works codex "$working"
agent rests codex "$idle"
sleep .3
reads 1 1 0
reads 0 1 0
# A server that does not take the request: each screen by itself.
echo none > "$dir/takes"
reads 0 1 3
echo "PASS  one request reads all screens of tmux $(tmux -S "$one" display-message -p '#{version}'), and a pane that ends meanwhile mixes nothing up"
