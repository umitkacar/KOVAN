#!/usr/bin/env bash
# A server of the tmux that people have already, for example Ubuntu's 3.4: its agents are read, and not opened.
# KOVAN_PLAIN_TMUX names the folder of that tmux. Without one, or with one that tells the paste mode, there is nothing to try.
set -euo pipefail
umask 077
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
folder=${KOVAN_PLAIN_TMUX:-/usr/bin}
if [[ ! -x $folder/tmux ]]; then echo "SKIP  no tmux in $folder"; exit 0; fi
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-plain.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state" PATH="$folder:$PATH"
socket="$root/s"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=work" 2>/dev/null || true; fi' EXIT
line='────────────────────────────────────────'
printf ' Project summary ─\n❯ clean the build folder\n● Bash command\n   npm run clean\n%s\nDo you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel · Tab to amend' "$line" >"$root/question"
tmux -S "$socket" -f /dev/null new-session -d -s work -n plain -x 100 -y 30 /bin/cat
tmux -S "$socket" new-window -d -t work: -n agent "cat '$root/question'; exec cat"
tmux -S "$socket" set-option -p -t work:agent @kovan-agent claude
# A name may hold the very letters in which this tmux writes a control character, and a real tab.
tmux -S "$socket" set-option -p -t work:agent @kovan-name "$(printf 'a\\037b\tc')"
version=$(tmux -S "$socket" display-message -p '#{version}')
if [[ -n $(tmux -S "$socket" display-message -p '#{bracket_paste_flag}') ]]; then echo "SKIP  tmux $version tells the paste mode"; exit 0; fi
for _ in {1..30}; do tmux -S "$socket" capture-pane -p -t work:agent | grep -F 'Tab to amend' >/dev/null && break; sleep 0.1; done

"$bin" -S "$socket" snapshot --names --clients --views >"$root/snapshot" 2>"$root/err" || fail "$(cat "$root/err")"
jq -e '(.panes|length)==2 and .skipped==0 and (.panes[]|select(.agent=="claude")|.name=="a\\037b c" and .state=="blocked" and .state_reason=="bash_permission_prompt" and .window=="1 agent" and .session=="work")' "$root/snapshot" >/dev/null || fail "$(cat "$root/snapshot")"
"$bin" -S "$socket" machine-inventory | jq -e '.panes|length==2' >/dev/null || fail "inventory"
"$bin" -S "$socket" -t work list | jq -e 'length==2 or (.panes|length)==2' >/dev/null || fail "list"
# KOVAN asks this server by itself (src/mux/wire.rs). A tmux client would have brought the same, but for the clocks.
steady() { jq -S 'walk(if type=="object" then with_entries(select(.key|endswith("_ms")|not)) else . end)' "$1"; }
KOVAN_ASK_BY_PROGRAM=1 "$bin" -S "$socket" snapshot --names --clients --views >"$root/by-program"
diff <(steady "$root/snapshot") <(steady "$root/by-program") >&2 || fail "tmux $version: by itself and by a client the answers differ"

# An agent is not opened before 3.7, a shell not before 3.6. The sentence says what helps, and nothing arrives.
pin() { jq -r --arg agent "$1" '.panes[]|select((.agent//"")==$agent)|.pin|[.server,.started,.session,.window,.pane,.pid]|map(tostring)|join(".")' "$root/snapshot"; }
refused() { # WINDOW NEEDED PIN FLAG...
    local window=$1 needed=$2 before
    shift 2
    before=$(tmux -S "$socket" capture-pane -p -t "work:$window")
    if printf 'typed\n' | "$bin" -S "$socket" machine-join "$@" >"$root/out" 2>"$root/err"; then fail "opened"; fi
    [[ $(cat "$root/err") == "kovan: this tmux is $version. KOVAN shows what runs there, and opens it only on tmux $needed or newer or on its own server: kovan start" ]] || fail "$(cat "$root/err")"
    [[ $(tmux -S "$socket" capture-pane -p -t "work:$window") == "$before" ]] || fail "something was typed"
}
refused agent 3.7 "$(pin claude)" --interactive --own-window
[[ $version == 3.6* ]] || refused plain 3.6 "$(pin '')" --interactive
echo "PASS  the agents of tmux $version are read, and opening one says what helps"
