#!/usr/bin/env bash
# One holder for a key: private server, three panes, no agents. The claims are a trial and not in the help.
set -euo pipefail
# The journals that this script puts back have to be private, as KOVAN writes them.
umask 077
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-claims.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state"
socket="$root/a"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=desk" 2>/dev/null || true; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s desk -x 100 -y 20 /bin/cat
tmux -S "$socket" new-window -d -t desk: /bin/cat
tmux -S "$socket" new-window -d -t desk: /bin/cat
server=$(tmux -S "$socket" display-message -p '#{pid}')
# as PANE COMMAND...: the command as the program in that pane would run it.
as() { local pane=$1; shift; TMUX="$socket,$server,0" TMUX_PANE="$pane" "$bin" -S "$socket" flow p "$@"; }
refuse() { if "$@" >"$root/out" 2>"$root/err"; then fail "unexpected success: $*"; fi; [[ ! -s $root/out ]] || fail "output with a refusal"; }
for i in 0 1 2; do "$bin" -S "$socket" flow p enroll "seat$i" claims "%$i" >/dev/null; done

as %0 claim 305 seat0 "red test first" | jq -e '.holder=="seat0" and .key=="305" and .taken_from==null' >/dev/null || fail
refuse as %1 claim 305 seat1
grep -E '^kovan: 305 is held by seat0 since [0-9]+ s: red test first$' "$root/err" >/dev/null || fail "$(cat "$root/err")"
since=$(as %0 claims | jq '.claims[0].since_ms')
as %0 claim 305 seat0 | jq -e --argjson s "$since" '.since_ms==$s and .why=="red test first"' >/dev/null || fail "asking again restarts the time"

# Nobody claims or releases for somebody else, or from outside a pane.
refuse as %1 claim 306 seat0
refuse as %1 release 305 seat0
refuse as %1 release 305 seat1
refuse "$bin" -S "$socket" flow p claim 306 seat0
# The same pane number on another tmux server.
refuse env TMUX="$root/b,1,0" TMUX_PANE=%0 "$bin" -S "$socket" flow p claim 306 seat0
refuse as %1 claim 305 seat1 --take-from seat0
grep -F 'still there' "$root/err" >/dev/null || fail "$(cat "$root/err")"
printf '["p","claim","306","seat0"]' >"$root/request"
refuse "$bin" -S "$socket" machine-flow <"$root/request"
grep -F 'local only' "$root/err" >/dev/null || fail "$(cat "$root/err")"

# Two at the same moment, twenty times: one wins, and the other one learns the name.
for n in $(seq 20); do
    as %0 claim "race$n" seat0 >"$root/r0" 2>"$root/e0" & first=$!
    as %1 claim "race$n" seat1 >"$root/r1" 2>"$root/e1" & second=$!
    a=0 b=0
    wait "$first" || a=$?
    wait "$second" || b=$?
    [[ $((a + b)) -eq 1 ]] || fail "race $n: $a and $b"
    if [[ $a -eq 0 ]]; then grep -F "race$n is held by seat0" "$root/e1" >/dev/null || fail; else grep -F "race$n is held by seat1" "$root/e0" >/dev/null || fail; fi
done
as %0 claims | jq -e '(.claims|length)==21 and .claims[0].key=="305" and (.claims|all(.pane=="here")) and .counts=={claimed:21,refused:21,released:0,taken_over:0}' >/dev/null || fail "$(as %0 claims)"

# An older journal comes back, and the claims stay as they are. A living holder is never gone.
state="$root/state/kovan"
put() { cp "$1" "$state/put.tmp" && mv "$state/put.tmp" "$state/flow-v1.json"; }
holder() { as %1 claims | jq -r '.claims[]|select(.key=="305")|.holder+" "+.pane'; }
enrolled() { jq -c "$@" "$root/all"; }
cp "$state/flow-v1.json" "$root/all"
enrolled '.workers|=map(select(.name!="seat0"))' >"$root/without"
enrolled '.workers|=map(if .name=="seat0" then .pin.pane=77 else . end)' >"$root/before-a-move"
for older in without before-a-move all; do
    put "$root/$older"
    [[ $(holder) == "seat0 here" ]] || fail "$older: $(holder)"
    refuse as %1 claim 305 seat1 --take-from seat0
    [[ $(holder) == "seat0 here" ]] || fail "a refused transfer changed the holder"
done

# The pane of a holder ends. The claim stays, the list says it, and somebody takes it over by name.
tmux -S "$socket" kill-pane -t %0
as %1 claims | jq -e '.claims[0]|.key=="305" and .holder=="seat0" and .pane=="gone"' >/dev/null || fail "$(as %1 claims)"
refuse as %1 claim 305 seat1
grep -F -- '--take-from seat0' "$root/err" >/dev/null || fail "$(cat "$root/err")"
refuse as %1 claim 305 seat1 --take-from seat2
# Without the enrollment nobody knows where the holder is.
put "$root/without"
[[ $(holder) == "seat0 unknown" ]] || fail "$(holder)"
refuse as %1 claim 305 seat1 --take-from seat0
grep -F 'cannot tell' "$root/err" >/dev/null || fail "$(cat "$root/err")"
put "$root/all"
# Just after tmux was asked, once, the holder comes back in a pane that did not exist then.
cat >"$root/back" <<EOF
[ ! -e "$root/came" ] || exit 0
new=\$(tmux -S "$socket" new-window -d -P -F '{"pane":#{s/%//:pane_id},"pid":#{pane_pid}}' -t desk: /bin/cat)
jq -c --argjson new "\$new" '.workers|=map(if .name=="seat0" then .pin+=\$new else . end)' "$root/all" >"$state/back.tmp"
mv "$state/back.tmp" "$state/flow-v1.json"
echo "\$new" >"$root/came"
EOF
tmux -S "$socket" set-hook -g after-list-panes "run-shell 'sh $root/back'"
refuse as %1 claim 305 seat1 --take-from seat0
tmux -S "$socket" set-hook -gu after-list-panes
[[ -s $root/came ]] || fail "the holder did not come back"
grep -F 'still there' "$root/err" >/dev/null || fail "$(cat "$root/err")"
[[ $(holder) == "seat0 here" ]] || fail "$(holder)"
put "$root/all"
[[ $(holder) == "seat0 gone" ]] || fail "$(holder)"
as %1 claim 305 seat1 "goes on" --take-from seat0 | jq -e '.holder=="seat1" and .taken_from=="seat0"' >/dev/null || fail
refuse as %2 claim 305 seat2 --take-from seat0
as %1 release 305 seat1 >/dev/null
as %2 claim 305 seat2 | jq -e '.holder=="seat2" and .taken_from==null' >/dev/null || fail

# The claims stand apart from the Flow journal, private, and a list writes nothing.
file="$root/state/kovan/claims-v1.json"
[[ $(stat -c %a "$file" 2>/dev/null || stat -f %Lp "$file") == 600 ]] || fail "not private"
before=$(cksum <"$file")
as %2 claims >/dev/null
[[ $(cksum <"$file") == "$before" ]] || fail "a list wrote"
jq -e 'has("claims")|not' "$root/state/kovan/flow-v1.json" >/dev/null || fail
if "$bin" flow --help | grep -i claim >/dev/null; then fail "the trial is in the help"; fi
echo 'PASS  one holder, twenty races, own pane only, taking over by name'
