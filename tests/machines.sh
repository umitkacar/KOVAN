#!/usr/bin/env bash
# Exercise independent servers with deliberately overlapping pane IDs.
set -euo pipefail
step=setup
trap 'rc=$?; if (( rc != 0 )); then printf "FAIL %s: %s\n" "${0##*/}" "$step" >&2; fi' EXIT
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
room_for_desk kv-host
test_root kv-host
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state" TMUX_TMPDIR="$root"
# Transfer request IDs are intentionally repeated in each test run.
if [[ -f $XDG_STATE_HOME/kovan/handoffs.json ]]; then
    printf '[]\n' > "$XDG_STATE_HOME/kovan/handoffs.json"
fi
east="$root/e.sock"; west="$root/w.sock"; display="$root/screen.sock"
file="$root/hosts.toml"
north="$root/n.sock"
cleanup() {
    if [[ -S "$north" ]]; then tmux -S "$north" kill-session -t '=studio' || true; fi
    if [[ -S "$display" ]]; then tmux -S "$display" kill-session -t '=display' 2>/dev/null || true; fi
    if [[ -S "$east" ]]; then tmux -S "$east" kill-session -t '=studio' || true; fi
    if [[ -S "$west" ]]; then tmux -S "$west" kill-session -t '=studio' || true; fi
}
# Bash can report expansion errors inside a conditional without failing
# the command. Never certify a step that emitted an unexpected diagnostic.
diagnostics="$root/machines.stderr"
completed=no
finish() {
    local rc=$?
    exec 2>&3 3>&-
    cleanup
    if [[ -s $diagnostics ]]; then
        cat "$diagnostics" >&2
        rc=1
    fi
    if [[ $completed != yes && $rc == 0 ]]; then rc=1; fi
    if (( rc != 0 )); then printf 'FAIL %s: %s\n' "${0##*/}" "$step" >&2; fi
    exit "$rc"
}
pass_step() {
    [[ ! -s $diagnostics ]] || exit 1
    printf 'PASS  %s\n' "$step"
}
exec 3>&2 2>"$diagnostics"
trap finish EXIT
trap 'echo "Host scenario failed on line $LINENO" >&2' ERR

step='ordered SSH routes, timeout policy, failures and no replay'
# Use the real SSH client for the closed loopback endpoints. The successful
# endpoint and remote failures are local programs, with no login or keys.
(
    REAL_SSH=$(command -v ssh)
    export REAL_SSH
    export KOVAN_SSH_CONFIG="$root/ssh.conf" TRACE="$root/routes.log"
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    export CLOSED_PORT="$port"
    cat >"$KOVAN_SSH_CONFIG" <<EOF
Host *
    HostName 127.0.0.1
    Port $port
    IdentityFile none
    IdentityAgent none
    ControlMaster no
EOF
    mkdir -p "$root/bin"
    cat >"$root/bin/ssh" <<'SH'
#!/bin/bash
set -eu
original=("$@")
while [[ $1 != -- ]]; do
    case $1 in ConnectTimeout=*) seconds=${1#*=} ;; esac
    shift
done
echo "$2 $seconds" >>"$TRACE"
case "$2" in
    wired|wifi) exec "$REAL_SSH" "${original[@]}" ;;
    tail) printf '{"version":1,"panes":[]}' ;;
    rejected) exit 42 ;;
    silent) exit 255 ;;
    jump|jump-output|jump-auth|jump-exit)
        echo "Authenticated to jump ([127.0.0.1]:22) using publickey." >&2
        if [[ $2 == jump-auth ]]; then echo 'target: Permission denied (publickey).' >&2; exit 255; fi
        python3 -c 'import errno, os, socket; s=socket.socket(); assert s.connect_ex(("127.0.0.1",int(os.environ["CLOSED_PORT"]))) == errno.ECONNREFUSED'
        if [[ $2 == jump-output ]]; then printf x; fi
        echo 'channel 0: open failed: connect failed: Connection refused' >&2
        echo 'stdio forwarding failed' >&2
        if [[ $2 == jump-exit ]]; then exit 42; fi
        exit 255 ;;
    partial) printf x; echo 'ssh: connect to host test port 22: Connection refused' >&2; exit 255 ;;
    action)
        if [[ $3 == true ]]; then exit 0; fi
        cat > "$TRACE.body"
        echo 'ssh: connect to host test port 22: Connection refused' >&2
        exit 255 ;;
    join)
        if [[ $3 == true ]]; then exit 0; fi
        printf '%s\n' "${original[@]}" >"$TRACE.join"
        exit 255 ;;
    *) exit 99 ;;
esac
SH
    chmod 700 "$root/bin/ssh"
    export PATH="$root/bin:$PATH"
    routes() {
        : >"$TRACE"
        printf '[[machine]]\nname="Mac"\nssh=%s\n' "$1" >"$root/routes.toml"
    }
    # The checked file as JSON: every default filled in, the order kept, and no route tried.
    : >"$TRACE"
    cat >"$root/config.toml" <<'TOML'
[[machine]]
name = "zeta"
ssh = ["wired", "ops@wifi"]
colony = "outside"
input = true
[[machine]]
name = "Alpha"
[[machine]]
name = "beta"
ssh = "tail"
program = "/opt/k/bin/kovan"
server = "work"
operator = true
[[machine]]
name = "own"
socket = "/run/own.sock"
colony = "ours"
TOML
    for flags in "--config --json" "--json --config"; do
        # shellcheck disable=SC2086
        "$bin" machines "$root/config.toml" $flags >"$root/config.json"
        jq -e '. == {version: 1, machines: [
            {name: "zeta", colony: "outside", ssh: ["wired", "ops@wifi"], program: "kovan", server: "kovan", input: true, operator: false},
            {name: "Alpha", server: "kovan", input: false, operator: false},
            {name: "beta", ssh: ["tail"], program: "/opt/k/bin/kovan", server: "work", input: false, operator: true},
            {name: "own", colony: "ours", socket: "/run/own.sock", input: false, operator: false}]}' "$root/config.json" >/dev/null || fail "$(cat "$root/config.json")"
    done
    # What is refused before a contact is refused here, with the same words and no JSON.
    refused=0
    while IFS= read -r body; do
        printf '%b' "$body" >"$root/config.toml"
        for flags in "--json" "--config --json"; do
            rc=0
            # shellcheck disable=SC2086
            "$bin" machines "$root/config.toml" $flags >"$root/${flags// /}.out" 2>"$root/${flags// /}.err" || rc=$?
            [[ $rc == 1 && ! -s $root/${flags// /}.out ]] || fail "accepted: $body"
        done
        cmp "$root/--json.err" "$root/--config--json.err" || fail "another message: $body"
        refused=$((refused + 1))
    done <<'CASES'
[[machine]]\n
machine = []\n
[[machine]]\nname="a"\nunknown=1\n
[[machine]]\nname="a"\n[[machine]]\nname="A"\nserver="b"\n
[[machine]]\nname="a"\n[[machine]]\nname="b"\n
[[machine]]\nname="a"\nssh=[]\n
[[machine]]\nname="a"\nssh="-oProxyCommand=x"\n
[[machine]]\nname="a"\nssh="h"\nprogram="/opt/../kovan"\n
[[machine]]\nname="a"\nprogram="/opt/kovan"\n
[[machine]]\nname="a"\nsocket="relative"\n
[[machine]]\nname="a"\nsocket="/s"\nserver="b"\n
CASES
    [[ $refused == 11 ]] || fail "only $refused cases ran"
    if "$bin" machines "$root/none.toml" --config --json >"$root/result.txt" 2>/dev/null || [[ -s $root/result.txt ]]; then fail "a missing file"; fi
    if "$bin" machines "$root/config.toml" --config >/dev/null 2>&1; then fail "--config alone"; fi
    [[ ! -s $TRACE ]] || fail "a machine was contacted: $(cat "$TRACE")"
    routes '["wired","wifi","tail"]'
    "$bin" machines "$root/routes.toml" --json >"$root/result.json"
    jq -e '.complete and .machines[0].online and .machines[0].route=="tail"' "$root/result.json" >/dev/null
    [[ $(cat "$TRACE") == $'wired 2\nwifi 2\ntail 4' ]] || fail "route order or timeout"
    "$bin" machines "$root/routes.toml" | grep -F 'Mac · online via tail'
    routes '"tail"'
    "$bin" machines "$root/routes.toml" --json | jq -e '.machines[0].route=="tail"' >/dev/null
    [[ $(cat "$TRACE") == 'tail 4' ]] || fail "legacy timeout"
    routes '["jump","tail"]'
    "$bin" machines "$root/routes.toml" --json >"$root/result.json"
    jq -e '.complete and .machines[0].route=="tail"' "$root/result.json" >/dev/null
    [[ $(cat "$TRACE") == $'jump 2\ntail 4' ]] || fail "jump channel did not fall back"
    for bad in rejected silent partial jump-output jump-auth jump-exit; do
        routes "[\"$bad\",\"tail\"]"
        if "$bin" machines "$root/routes.toml" --json >"$root/result.json" 2>&1; then fail "retried $bad"; fi
        [[ $(cat "$TRACE") == "$bad 2" ]] || fail "duplicated remote program"
    done
    routes '["wired","wifi"]'
    if "$bin" machines "$root/routes.toml" >"$root/result.txt" 2>&1; then fail "offline success"; fi
    grep -E 'wired.*wifi' "$root/result.txt" >/dev/null
    routes '["wired","action","tail"]'
    if "$bin" flow --via "$root/routes.toml" Mac demo status >"$root/flow.txt" 2>&1; then fail "lost receipt"; fi
    [[ $(cat "$TRACE") == $'wired 2\naction 2\naction 2' ]] || fail "flow action repeated"
    jq -e '.==["demo","status"]' "$TRACE.body" >/dev/null
    grep 'delivery unconfirmed' "$root/flow.txt" >/dev/null
    : >"$TRACE"
    endpoint='{"name":"Mac","ssh":["wired","join","tail"],"operator":true,"input":true}'
    if "$bin" internal-machines join-routes "$endpoint" 2.3.4.5.6.7 0; then fail "lost join"; fi
    [[ $(cat "$TRACE") == $'wired 2\njoin 2\njoin 2' ]] || fail "interactive retry"
    grep -Fx -- -tt "$TRACE.join" >/dev/null
    [[ $(tail -3 "$TRACE.join") == $'machine-join\n2.3.4.5.6.7\n--operator' ]] || fail "operator pin changed"
)
pass_step

step='colliding pane IDs, receipt, idempotent retry, conflict and manual acceptance'

cat >"$file" <<EOF
[[machine]]
name = "east"
colony = "ours"
socket = "$east"
input = true
[[machine]]
name = "west"
colony = "outside"
socket = "$west"
input = true
EOF
create_host() {
    tmux -S "$1" -f /dev/null new-session -d -s studio -n code -x 100 -y 32 /bin/cat -u
    tmux -S "$1" set-option -pt %0 @kovan-name "$2"
}
create_host "$east" Alpha
create_host "$west" Beta
grep -v '^input =' "$file" > "$root/observe.toml"
"$bin" machines "$file" --json | jq -e '(.machines | map(.mode)) == ["interactive", "interactive"]' >/dev/null
"$bin" machines "$root/observe.toml" --json | jq -e '(.machines | map(.mode)) == ["monitor", "monitor"]' >/dev/null
reject() {
    if "$@" > "$root/rejected.log" 2>&1; then echo 'Expected rejection' >&2; exit 1; fi
}
"$bin" machines "$file" --json | jq -e '.complete and (.machines|length)==2 and all(.machines[];.online and .panes[0].pin.pane==0)' >/dev/null
"$bin" -S "$east" -t studio task %0 'Check both themes'
inventory=$("$bin" machines "$file")
echo "$inventory"
a=$(awk '$1 ~ /^east\//{print $1}' <<<"$inventory")
b=$(awk '$1 ~ /^west\//{print $1}' <<<"$inventory")
[[ -n "$a" && -n "$b" ]] || fail
reject "$bin" -S "$east" machine-join "${a#east/}"
grep -q "explicit input" "$root/rejected.log"
propose() {
    "$bin" transfer "$file" "$a" "$b" --id job-01 --note "$1" --stage verify
}
# A locked destination must send a definite refusal before the sender gives up.
mkdir -p -m 700 "$XDG_STATE_HOME/kovan"
(
    exec 8<"$XDG_STATE_HOME/kovan"
    python3 -c 'import fcntl; fcntl.flock(8, fcntl.LOCK_EX)'
    reject "$bin" transfer "$file" "$a" "$b" --id job-locked --note "Locked"
    grep -q 'destination refused the proposal; busy:' "$root/rejected.log" ||
        fail "lock refusal: $(cat "$root/rejected.log")"
)
# Replaying an expired proposal returns the original receipt without renewing it.
expired_request() {
    "$bin" transfer "$file" "$a" "$b" --id job-expired --note "Expired"
}
expired_id=$(expired_request | jq -er 'select(.state=="pending") | .id')
ledger="$XDG_STATE_HOME/kovan/handoffs.json"
python3 - "$ledger" "$expired_id" <<'PY'
import json, sys
with open(sys.argv[1], "r+") as ledger:
    rows = json.load(ledger)
    assert len(rows) == 1 and rows[0]["id"] == sys.argv[2]
    rows[0]["created"] = rows[0]["updated"] = 1
    ledger.seek(0)
    json.dump(rows, ledger)
    ledger.truncate()
PY
expired_request | jq -e --arg id "$expired_id" '.id==$id and .state=="expired"' >/dev/null
jq -e 'length==1 and .[0].created==1' "$ledger" >/dev/null
id=$(propose 'Compare results' | jq -er 'select(.state=="pending") | .id')
[[ $(propose 'Compare results' | jq -er '.id') == "$id" ]] || fail
reject propose 'Conflicting replay'
grep -q 'destination refused the proposal; conflict:' "$root/rejected.log" || fail "#59 conflict code: $(cat "$root/rejected.log")"
"$bin" -S "$west" -t studio list | jq -e '.[0].task==""' >/dev/null
"$bin" -S "$west" -t studio inbox --json | jq -e --arg id "$id" 'any(.items[]; .id==$id and .from=="east/%0" and .to=="west/%0" and .stage=="verify" and (has("note")|not))' >/dev/null
reject "$bin" -S "$east" -t studio accept "$id"
"$bin" -S "$west" -t studio accept "$id" --json | jq -e '.state=="accepted"' >/dev/null
propose 'Compare results' | jq -e '.state=="accepted"' >/dev/null
# #59: a new request to a destination that holds an accepted task is refused as busy.
reject "$bin" transfer "$file" "$a" "$b" --id job-busy --note 'Second task' --stage verify
grep -q 'destination refused the proposal; busy:' "$root/rejected.log" || fail "#59 busy code: $(cat "$root/rejected.log")"
"$bin" -S "$west" -t studio list | jq -e '.[0].task=="Check both themes"' >/dev/null
pass_step

step='default machine inventory attaches no clients'

start_desk() {
    tmux -S "$display" -f /dev/null new-session -d -s display -x 140 -y 32 \
        /usr/bin/env -u TMUX -u TMUX_PANE "$bin" desk --machines "$1"
}
screen() { tmux -S "$display" capture-pane -p -t '=display:'; }
wait_text() {
    for try in {1..140}; do
        if [[ $(screen) == *"$1"* ]]; then return; fi
        sleep .05
    done
    screen
    echo "Missing $1" >&2; return 1
}
input() { tmux -S "$display" send-keys -t '=display:' "$@"; }
choose() {
    input F9
    sleep .12
    input / "$1"
    wait_text "/ $1"
    input Enter
    # The search goes when the desk has taken the terminal as opened. Until then the keys still belong to the rail.
    for try in {1..200}; do
        if [[ -n $(tmux -S "$2" list-clients -F '#{client_pid}') && $(screen) != *"/ $1"* ]]; then return; fi
        sleep .05
    done
    screen; return 1
}
start_desk "$root/observe.toml"
wait_text Alpha
wait_text Beta
input Enter
sleep .2
for sock in "$east" "$west"; do
    [[ -z $(tmux -S "$sock" list-clients -F '#{client_pid}') ]] || fail
done
input q
for try in {1..100}; do
    if ! tmux -S "$display" has-session -t '=display' 2>/dev/null; then break; fi
    sleep .05
done
pass_step

step='scoped operator inventory, group, wrong-session and file-mode checks'
for prefix in "$root/without-grant" "$root/endpoint"; do
    refresh_pair "$bin" "$prefix"
    bash scripts/install.sh "$bin" "$prefix" >/dev/null
done
[[ ! -e $root/without-grant/lib/kovan/machine-operator.toml ]] || fail "unexpected grant"
reject "$root/without-grant/bin/kovan" -S "$east" operator-inventory
# In the list the file is named and no folder. A view may be opened from elsewhere, so it hears neither.
printf '[[machine]]\nname="own"\nsocket="%s"\ninput=true\noperator=true\n' "$east" > "$root/no-grant.toml"
chmod 600 "$root/no-grant.toml"
"$root/without-grant/bin/kovan" machines "$root/no-grant.toml" --json > "$root/no-grant.json" 2> "$root/no-grant.log" || true
jq -e '.machines[0] | .online==false and .error=="no machine-operator.toml in lib/kovan of this installation"' "$root/no-grant.json" >/dev/null || fail "$(cat "$root/no-grant.json")"
any=$("$root/without-grant/bin/kovan" -S "$east" machine-inventory | jq -r '.panes[0].pin|[.server,.started,.session,.window,.pane,.pid]|join(".")')
reject "$root/without-grant/bin/kovan" -S "$east" machine-join "$any" --operator
if grep -q 'grant file\|machine-operator\|without-grant' "$root/rejected.log"; then fail "a view names the file: $(cat "$root/rejected.log")"; fi
bin="$root/endpoint/bin/kovan"
grant="$root/endpoint/lib/kovan/machine-operator.toml"
printf 'socket="%s"\nkeyboard=true\nsessions=["studio"]\n[[group]]\nname="Team"\nsession="studio"\n' "$east" > "$grant"
chmod 600 "$grant"
tmux -S "$east" new-session -d -s hidden -n hidden /bin/cat -u
"$bin" -S "$east" operator-inventory | jq -e '(.panes | length)==1 and .panes[0].team=="Team"' >/dev/null
hidden=$("$bin" -S "$east" machine-inventory |jq -r '.panes[] |select(.session=="hidden") |.pin|[.server,.started,.session,.window,.pane,.pid]|join(".")')
reject "$bin" -S "$east" machine-join "$hidden" --operator
# #147: a label-only grant (keyboard = false) names teams through the real
# operator-inventory path, and an operator join stays refused.
studio=$("$bin" -S "$east" machine-inventory | jq -r '.panes[] |select(.session=="studio") |.pin|[.server,.started,.session,.window,.pane,.pid]|join(".")' | head -1)
printf 'socket="%s"\nkeyboard=false\nsessions=["studio"]\n[[group]]\nname="Team"\nsession="studio"\n' "$east" > "$grant"
"$bin" -S "$east" operator-inventory | jq -e '(.panes | length)==1 and .panes[0].team=="Team"' >/dev/null
reject "$bin" -S "$east" machine-join "$studio" --operator
grep -q "keyboard disabled" "$root/rejected.log"
printf 'socket="%s"\nkeyboard=true\nsessions=["studio"]\n[[group]]\nname="Team"\nsession="studio"\n' "$east" > "$grant"
tmux -S "$east" kill-session -t '=hidden'
chmod 644 "$grant"
reject "$bin" -S "$east" operator-inventory
chmod 600 "$grant"
sed '/name = "east"/a\
operator = true
' "$file" > "$root/scoped.toml"
file="$root/scoped.toml"
pass_step

step='machine shortcuts and adaptive rail at 75, 105 and 140 columns'
create_host "$north" Gamma
cat >> "$file" <<EOF
[[machine]]
name = "north"
socket = "$north"
EOF
start_desk "$file"
wait_text Alpha
wait_text Beta
wait_text Gamma
wait_text Host
wait_text 'OUR COLONIES'
wait_text 'OUTSIDE COLONIES'
# Resize the outer terminal as a font zoom would. The separator follows the
# private desk width, without connecting a client to either source.
for pair in 75:25 105:35 140:44; do
    # Bash 3.2 cannot parse a nested prefix removal in the substring offset.
    column=${pair#*:}
    tmux -S "$display" resize-window -t '=display:' -x "${pair%:*}"
    for try in {1..100}; do
        line=$(screen | sed -n '3p')
        [[ ${#line} -gt column && ${line:column:1} == '│' ]] && break
        sleep .05
    done
    [[ ${line:column:1} == '│' ]] || fail
done
input 3
input Enter
wait_text 'monitor only'
for sock in "$east" "$west" "$north"; do
    [[ -z $(tmux -S "$sock" list-clients -F '#{client_pid}') ]] || fail
done
pass_step

step='alternating real clients, rail retained, typing isolated'
# What the terminal itself got. On the screen the same words could also stand in the search of the rail,
# or be left from the turn before.
received() { # SOCKET TEXT
    for try in {1..140}; do
        if [[ $(tmux -S "$1" capture-pane -p -t %0) == "$2" ]]; then return; fi
        sleep .05
    done
    screen
    echo "The terminal has $(tmux -S "$1" capture-pane -p -t %0) and not $2" >&2; return 1
}
to_east=''
to_west=''
for name in east west east; do
    case "$name" in
        east) sock=$east; to_east+="typed-east"; want=$to_east ;;
        west) sock=$west; to_west+="typed-west"; want=$to_west ;;
    esac
    choose "$name" "$sock"
    sleep .15
    [[ $(tmux -S "$sock" list-clients -F '#{client_flags}') == *ignore-size* ]] || fail
    input -l "typed-$name"
    received "$sock" "$want"
    wait_text KOVAN
done
received "$west" "$to_west"
pass_step

step='a late answer of the private server is no failure, and the next pane opens'
# The pane is opened at once, and the answer that says so comes after KOVAN's limit of three seconds, as on a computer
# that stands still for a moment. The search has to be over then, and the next pane must not be refused.
core="$root/endpoint/lib/kovan/tmux"
# A copy, and then one rename: the desk asks every machine with this program all the time.
cp -p "$core" "$core.real"
cat > "$core.late" <<CORE
#!/usr/bin/env bash
if [[ "\$*" == *respawn-pane* && -e '$root/late' ]]; then mv '$root/late' '$root/armed'; fi
# Read once, and taken by a rename: the opened terminal asks its own server at the same moment, and must not be held up.
want=\$(cat '$root/armed' 2>/dev/null) || want=
if [[ -n \$want && "\$*" == *"\$want"* ]] && mv '$root/armed' '$root/taken' 2>/dev/null; then
    rc=0; '$core.real' "\$@" || rc=\$?
    sleep 3.5
    exit "\$rc"
fi
exec '$core.real' "\$@"
CORE
chmod 755 "$core.late"
mv "$core.late" "$core"
for answer in 'respawn-pane' '#{pane_id} #{pane_dead} #{pane_pid}' 'select-pane'; do
    printf '%s' "$answer" > "$root/late"
    choose west "$west" || fail "not taken as opened after a late answer: $answer"
    [[ ! -e $root/late && ! -e $root/armed ]] || fail "no answer was late: $answer"
    to_west+='late'
    input -l 'late'
    received "$west" "$to_west"
    choose east "$east"
done
mv "$core.real" "$core"
pass_step

step='folding every machine retains the attached terminal and input route'
input F9
input C
wait_text 'Expand all machines'
[[ -n $(tmux -S "$east" list-clients -F '#{client_pid}') ]] || fail
input F10
input -l 'still-connected'
wait_text 'typed-easttyped-eaststill-connected'
input F9
input a
wait_text Gamma
wait_text Beta
pass_step

step='reselect restores the requested source after an external window change'
# Another attached client changes the session's active window.
other=$(tmux -S "$east" new-window -t studio: -n Elsewhere -P -F '#{pane_id}' /bin/cat -u)
wait_text Elsewhere
choose Alpha "$east"
for attempt in {1..65}; do
    if [[ $(tmux -S "$east" display-message -pt studio: '#{pane_id}') == %0 ]]; then break; fi
    sleep .05
done
if [[ $(tmux -S "$east" display-message -pt studio: '#{pane_id}') != %0 ]]; then
    screen
    tmux -S "$east" list-windows -t studio -F '#{window_name} #{pane_id} active #{window_active}'
    tmux -S "$east" list-clients -F 'client #{client_pid} since #{client_created}'
    fail "the source still shows another window"
fi
[[ -z $(tmux -S "$east" capture-pane -pt "$other") ]] || fail
pass_step

step='offline isolation, reconnect, stale target refusal and source survival'
tmux -S "$west" kill-session -t '=studio'
# A previously reachable machine shows its last successful poll (#148).
wait_text 'west · endpoint error'
wait_text 'No connection · last seen'
wait_text 'OFF'
wait_text Alpha
if "$bin" machines "$file" --json >"$root/partial.json" 2>"$root/partial.err"; then exit 1; fi
grep -Fxq 'kovan: one or more machines unavailable' "$root/partial.err"
jq -e '(.complete|not) and .machines[0].online and (.machines[1].online|not)' "$root/partial.json" >/dev/null
create_host "$west" Recovered
wait_text Recovered
reject "$bin" transfer "$file" "$a" "$b" --id job-02 --note 'No stale route'
grep -q 'destination refused the proposal; unavailable:' "$root/rejected.log" || fail "#59 unavailable code: $(cat "$root/rejected.log")"
choose west "$west"
pass_step

step='the open terminal ends with its server, and another one opens in its place'
tmux -S "$west" kill-session -t '=studio'
wait_text 'Pane is dead'
wait_text 'OFF'
choose Alpha "$east"
input -l 'opened-again'
wait_text 'still-connectedopened-again'
create_host "$west" Returned
wait_text Returned
[[ -z $(tmux -S "$west" list-clients -F '#{client_pid}') ]] || fail "opened by itself"
choose west "$west"
input F9
sleep .1
input q
for try in {1..80}; do
    [[ -z $(tmux -S "$west" list-clients -F '#{client_pid}') ]] && break
    sleep .05
done
[[ -z $(tmux -S "$west" list-clients -F '#{client_pid}') ]] || fail
[[ $(tmux -S "$east" capture-pane -p -t %0) == typed-easttyped-eaststill-connectedopened-again ]] || fail
pass_step
completed=yes
