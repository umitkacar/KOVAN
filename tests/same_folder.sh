#!/usr/bin/env bash
# Two agents of one kind in one folder, and the hook of one of them does not run. A record belongs to the process
# that left it: never to its folder, to its place in the window or to the pane alone. Stand-in agents, own server.
set -euo pipefail
source "$(dirname "$0")/stand-in.sh"
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[*]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/kv-same.XXXXXX")" && pwd -P)   # /tmp of macOS is another folder
bin=$(realpath "${KOVAN_BIN:-"$PWD/target/debug/kovan"}")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s"
t() { tmux -S "$socket" "$@"; }
trap 'if [[ -S $socket ]]; then t kill-session -t "=r${round:-0}" 2>/dev/null || true; fi' EXIT

mkdir -p "$dir/bin" "$dir/one folder"
stand_in "$dir/bin/claude"
cat > "$dir/agent.sh" <<'EOF'
kovan=$1 in=$2
mkfifo "$in/pause"
exec 9<>"$in/pause"   # a pause without a process below the agent
while :; do
    for job in "$in"/*.job; do
        [ -e "$job" ] || continue
        mv "$job" "$job.now"
        . "$job.now"
        mv "$job.now" "$job.done"
    done
    read -r -t 0.02 -u 9 _
done
EOF
agents=0 looks=0 count=0
# start COMMAND...: a new agent in the one folder. Sets `pane` and `in[]`, by the number of the pane.
in=()
start() {
    agents=$((agents + 1))
    mkdir -p "$dir/in$agents"
    t -f /dev/null "$@" -c "$dir/one folder" "$dir/bin/claude" "$dir/agent.sh" "$bin" "$dir/in$agents" > "$dir/pane"
    pane=$(< "$dir/pane")
    local key=${pane:-$seen}
    in[${key#%}]="$dir/in$agents"
}
new=(-P -F '#{pane_id}')
# hook PANE EVENT [MORE]: both agents name the same folder and the same conversation.
hook() {
    count=$((count + 1))
    jq -nc --arg event "$2" --arg cwd "$dir/one folder" "{hook_event_name:\$event,cwd:\$cwd,session_id:\"one\"${3:+,$3}}" > "$dir/doc"
    local box=${in[${1#%}]}
    printf '"$kovan" hook claude < %q\n' "$dir/doc" > "$box/$count.tmp"
    mv "$box/$count.tmp" "$box/$count.job"
    for _ in {1..200}; do [[ -e $box/$count.job.done ]] && return 0; sleep 0.02; done
    fail "the agent did not run its hook"
}
# expect PANE STATE PANE STATE: in one snapshot, the state and every fact that a hook told. `none` is a row without any.
expect() {
    "$bin" -S "$socket" snapshot --names > "$dir/shot.json"
    [[ $(t list-panes -a -F '#{pane_current_path}' | sort -u) == "$dir/one folder" ]] || fail "not one folder"
    while (($#)); do
        case $2 in
            none) want=none ;;
            working) want="working by hook: working" ;;
            blocked) want="blocked by hook: working approval" ;;
        esac
        got=$(jq -r --argjson p "${1#%}" '.panes[]|select(.pin.pane==$p)|if .state_source!="hook" and (has("signals")|not)
            then "none" else "\(.state) by \(.state_source): \([.signals[]?|select(.source=="hook").signal]|join(" "))" end' "$dir/shot.json")
        [[ $got == "$want" ]] || fail "pane $1 is '$got' and not '$want': $(cat "$dir/shot.json")"
        looks=$((looks + 1))
        shift 2
    done
}

rounds=${ROUNDS:-6}
[[ $rounds =~ ^[1-9][0-9]*$ ]] || fail "ROUNDS=$rounds is no number of rounds"
for ((round = 0; round < rounds; round++)); do
    start new-session -d "${new[@]}" -s "r$round" -n work -x 120 -y 40; a=$pane
    start split-window -d "${new[@]}" -t "=r$round:"; b=$pane
    # The first and the second in the window take turns in being the one that nobody hears of.
    if ((round % 2)); then seen=$b silent=$a; else seen=$a silent=$b; fi
    expect "$seen" none "$silent" none
    hook "$seen" UserPromptSubmit
    expect "$seen" working "$silent" none
    # The other place in the window, and in every list.
    t swap-pane -d -s "$a" -t "$b"
    expect "$seen" working "$silent" none
    hook "$seen" PermissionRequest '"tool_name":"Bash","tool_input":{"command":"one"}'
    expect "$seen" blocked "$silent" none
    # Even its very text says nothing about another process.
    t set-option -p -t "$silent" @kovan-hook "$(t show-options -pqv -t "$seen" @kovan-hook)"
    expect "$seen" blocked "$silent" none
    # When the other one is heard, both keep their own.
    hook "$silent" UserPromptSubmit
    expect "$seen" blocked "$silent" working
    t swap-pane -d -s "$a" -t "$b"
    expect "$seen" blocked "$silent" working
    # A new agent in the pane of the first, in the same folder, has no record.
    start respawn-pane -k -t "$seen"
    expect "$seen" none "$silent" working
    hook "$seen" UserPromptSubmit
    expect "$seen" working "$silent" working
    t kill-session -t "=r$round"
done
echo "PASS  $rounds rounds, $looks looks at a pane in one folder: each record at its own process, none at another"
