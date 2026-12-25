#!/usr/bin/env bash
# Requires bash, tmux, jq and a built Kovan binary. Run from the project root.
# `kovan launch --wait` says whether a new agent has begun, needs a person, has ended or is not known in time. The agents are
# stand-ins that publish their own state; nothing is ever typed into them.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-wait.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state"
mkdir -p "$root/work" "$root/named" "$root/bin"
fail() {
    printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2
    exit 1
}
cleanup() { tmux -L kovan kill-server 2>/dev/null || true; }
trap cleanup EXIT
export PATH="$root/bin:$PATH"

# A stand-in named claude that runs the given lines, then reads: whatever is typed into it lands in the file "typed".
agent() {
    printf '#!/bin/sh\nstate() { "%s" report claude "$1"; }\n%s\ncat >>"%s/typed"\n' "$bin" "$1" "$root" >"$root/bin/claude"
    chmod 700 "$root/bin/claude"
}
# launch CODE [flags]: runs without a terminal and wants this exit code; the object is in $out.
launch() {
    local want=$1 code=0
    shift
    # A folder of its own each time, else the agents before it stop the start.
    dir=$(mktemp -d "$root/work/XXXXXX")
    out=$("$bin" launch claude "$dir" 'Check the draft' --yes --wait --json "$@" 2>"$root/err" </dev/null) || code=$?
    [[ $code == "$want" ]] || fail "exit $code, not $want: $out $(cat "$root/err")"
}
is() { jq -e "$1" <<<"$out" >/dev/null || fail "$1 in $out"; }
sessions() { tmux -N -L kovan list-sessions -F '#{session_name}' 2>/dev/null | wc -l | tr -d ' '; }

agent 'sleep .4; state working'
launch 0
is '.outcome=="begun" and .state=="working" and .agent=="claude" and .task=="Check the draft" and .last_line==""'
session=$(jq -r .session <<<"$out")
pane=$(jq -r .id <<<"$out")
"$bin" -L kovan -t "$session" list | jq -e --arg id "$pane" \
    'length==1 and .[0].id==$id and .[0].task=="Check the draft" and .[0].agent=="claude"' >/dev/null || fail "not in the list"
[[ $(tmux -L kovan show-options -pqv -t "$pane" remain-on-exit) == "" ]] || fail "the pane keeps an option of ours"

# At its start it rests before it has read the task: that alone is no beginning.
agent 'state idle; sleep .8; state working'
launch 0
is '.outcome=="begun" and .state=="working"'
agent 'state idle'
launch 124 --timeout-ms 2500
is '.outcome=="not_known" and .state=="idle" and .elapsed_ms>=2400'
# A program can show the terminal while the agent comes up: the pane is named at once, and the last line says how it came out.
started() { # CODE OUTCOME
    local code=0 job
    dir=$(mktemp -d "$root/work/XXXXXX")
    : >"$root/lines"   # nothing of the round before
    "$bin" launch claude "$dir" 'Check the draft' --yes --wait --json --started >"$root/lines" 2>"$root/err" </dev/null &
    job=$!
    for _ in {1..100}; do if [[ -s $root/lines ]]; then break; fi; sleep .02; done
    out=$(<"$root/lines")
    is '.outcome=="started" and .agent=="claude" and has("last_line")==false'
    pane=$(jq -r .id <<<"$out")
    [[ $(tmux -L kovan display-message -p -t "$pane" '#{pane_dead}') == 0 ]] || fail "no pane $pane while the agent comes up"
    wait "$job" || code=$?
    [[ $code == "$1" && $(wc -l <"$root/lines") -eq 2 ]] || fail "exit $code, not $1: $(cat "$root/lines" "$root/err")"
    out=$(tail -n 1 "$root/lines")
    is ".outcome==\"$2\" and .id==\"$pane\""
}
agent 'sleep 1.5; state working'
started 0 begun
agent 'sleep 1.5; echo no login; exit 3'
started 1 ended
is '.last_line=="no login"'
# Its own hook says that it took the task, although it rests again when we look.
agent 'state idle; tmux -L kovan set-option -p -t "$TMUX_PANE" @kovan-hook 2/5/claude/done/0/0/0/6.7/1/1/0/-/-'
launch 0 --timeout-ms 8000
is '.outcome=="begun" and .state=="idle"'

# Without a first task there is nothing to take, so its rest is the sign. The session has the name that was given, and no word
# reaches the agent. The pane gets the PATH of whoever launches, and not the one of the server.
agent 'printf "<%s>" "$@" >"$HOME/told"; printf %s "$PATH" >"$HOME/path"; state idle'
named() { # CODE NAME [words]
    local want=$1 name=$2 code=0
    shift 2
    out=$(PATH="$root/more:$PATH" "$bin" launch claude "$root/named" "$@" --session "$name" --yes --shared --wait --json 2>"$root/err" </dev/null) || code=$?
    [[ $code == "$want" ]] || fail "exit $code, not $want: $out $(cat "$root/err")"
}
named 0 shop
is '.outcome=="begun" and .state=="idle" and .session=="shop" and .task==null'
[[ $(<"$root/told") == '<>' && $(<"$root/path") == "$root/more:"* ]] || fail "$(<"$root/told") $(<"$root/path")"
[[ -z $(tmux -L kovan display-message -p -t '=shop:' '#{@kovan-task}') ]] || fail 'a task that nobody gave'
# A name that somebody has is left alone. One whose agent has ended has KOVAN's sidebar alone in it, and it is free again.
before=$(sessions)
named 1 shop
grep -qF 'There is a session shop already' "$root/err" || fail "$(cat "$root/err")"
tmux -L kovan new-session -d -s theirs cat
named 1 theirs
[[ $(sessions) == $((before + 1)) && $(tmux -L kovan list-panes -t '=theirs:' | wc -l) -eq 1 ]] || fail 'a session of somebody else'
tmux -L kovan kill-pane -t "$(tmux -L kovan list-panes -t '=shop:' -F '#{?@kovan-sidebar,,#{pane_id}}' | grep .)"
named 124 shop 'Look around' --timeout-ms 1500
is '.session=="shop" and .task=="Look around"'
[[ $(<"$root/told") == '<--><Look around>' ]] || fail "$(<"$root/told")"

agent 'sleep .3; state blocked'
launch 3
is '.outcome=="needs_you" and .state=="blocked" and has("question")'

# Nobody reads the preview with --yes, so another agent in the folder stops the start and is named.
before=$(sessions)
agent 'state working'
launch 0
taken=$(jq -r .id <<<"$out")
code=0
"$bin" launch claude "$dir" 'Check the draft' --yes --wait --json </dev/null >"$root/out" 2>"$root/err" || code=$?
[[ $code == 4 && ! -s $root/out ]] || fail "exit $code in a folder that is taken"
grep -qF "$taken" "$root/err" || fail "the other agent is not named: $(cat "$root/err")"
[[ $(sessions) == $((before + 1)) ]] || fail "a start that was stopped has started something"
"$bin" launch claude "$dir" 'Check the draft' --yes --shared --wait --json </dev/null >/dev/null 2>&1 || fail "--shared"

# It can end before, between and after the marks that KOVAN gives a new pane.
before=$(sessions)
for pause in '' '' '' '' '' '' 'sleep .01;' 'sleep .02;' 'sleep .05;' 'sleep .1;' 'sleep .3;'; do
    agent "$pause echo 'not signed in'; exit 1"
    launch 1
    is '.outcome=="ended" and .last_line=="not signed in"'
done
[[ $(sessions) == "$before" ]] || fail "an ended program leaves its session"

agent ':'
launch 124 --timeout-ms 700
is '.outcome=="not_known" and .elapsed_ms<5000'
[[ $(sessions) == $((before + 1)) ]] || fail "it has to go on running"

out=$("$bin" launch shell "$root/work" 'Look around' --yes --wait --json </dev/null 2>/dev/null) || fail "shell"
is '.outcome=="begun" and .agent=="shell"'
text=$("$bin" launch shell "$root/work" 'Look around' --yes --wait </dev/null 2>/dev/null)
[[ $text == *'the shell is there. Open: kovan start task-'* ]] || fail "$text"
text=$(KOVAN_LANGUAGE=tr "$bin" launch shell "$root/work" 'Look around' --yes --wait </dev/null 2>/dev/null)
[[ $text == *'kabuk hazır. Açmak için: kovan start task-'* ]] || fail "in Turkish: $text"

# An agent or a script that sits in a pane of tmux itself: it starts there, too, and a person gets a sentence and not the whole help.
export TMUX="$root/no-server,1,0" TMUX_PANE=%0
agent 'state working'
launch 0
is '.outcome=="begun" and .agent=="claude"'
code=0
"$bin" launch shell "$root/work" 'Look around' </dev/null >"$root/out" 2>"$root/err" || code=$?
[[ $code == 1 && $(wc -l <"$root/err") -eq 1 ]] || fail "exit $code: $(head -3 "$root/err")"
grep -qF 'add --yes --wait' "$root/err" || fail "inside tmux: $(cat "$root/err")"
unset TMUX TMUX_PANE

# A person who says no at the preview: nothing starts, and it is not the code of a beginning.
before=$(sessions)
printf '#!/bin/sh\n"%s" launch shell "%s/work" "Look around" --wait\necho $? >"%s/code"\n' "$bin" "$root" "$root" >"$root/person"
tmux -S "$root/view" -f /dev/null new-session -d -s view -x 135 -y 30 /usr/bin/env -u TMUX -u TMUX_PANE sh "$root/person"
for _ in {1..100}; do
    if [[ $(tmux -S "$root/view" capture-pane -p -t '=view:') == *'Press Enter to launch'* ]]; then break; fi
    sleep .04
done
tmux -S "$root/view" send-keys -t '=view:' q Enter
for _ in {1..100}; do
    if [[ -s $root/code ]]; then break; fi
    sleep .04
done
[[ $(cat "$root/code") == 4 && $(sessions) == "$before" ]] || fail "a no at the preview"

[[ ! -s $root/typed ]] || fail "something was typed into an agent"
before=$(sessions)
for wrong in '--session' '--session a.b' '--session x --session y' '--json' '--shared --shared' '--timeout-ms 5' '--wait --timeout-ms x' '--wait --wait' '--wait --timeout-ms 99999999' '--soon'; do
    # shellcheck disable=SC2086
    if "$bin" launch claude "$root/work" 'Check' --yes $wrong </dev/null >/dev/null 2>&1; then fail "$wrong is taken"; fi
done
for alone in '--wait' '--yes' ''; do
    # shellcheck disable=SC2086
    if "$bin" launch claude "$root/work" 'Check' $alone </dev/null >/dev/null 2>&1; then fail "without a person: $alone"; fi
done
[[ $(sessions) == "$before" ]] || fail "a refused launch has started something"
echo 'PASS  begun, without a task, by its name, taken by its own record, needs a person, folder taken, ended with its last line, not known in time, a shell; nothing typed, nothing left'
