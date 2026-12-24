#!/usr/bin/env bash
# Requires bash, jq, tmux and a built Kovan binary. Run from the project root.
# A server dies with agents in it. Recovery says who sat where and how to get each one back, starts nothing and types nothing.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-res.XXXXXX")
root=$(cd "$root" && pwd -P)
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
sock="$root/s"
state="$root/state/kovan"
trap 'if [[ -S $sock ]]; then for s in team guest fresh first second plain other; do tmux -S "$sock" kill-session -t "=$s" 2>/dev/null || true; done; fi' EXIT
trap 'echo "resume offer: stopped at line $LINENO" >&2' ERR
fail() {
    echo "resume offer: $*" >&2
    exit 1
}
# Programs with the names of the agents: whoever starts one leaves a trace.
mkdir -p "$root/bin" "$root/api" "$root/both" "$root/in fra \$(touch x)" "$root/gone"
for agent in claude codex; do
    printf '#!/bin/sh\necho %s >> "%s/started"\nexec /bin/cat\n' "$agent" "$root" > "$root/bin/$agent"
    chmod 0755 "$root/bin/$agent"
done
export PATH="$root/bin:$PATH"

# What stands in for an agent here is a program that is no shell and no pager, with the label that `kovan launch` sets.
work=(python3 -c 'import time; time.sleep(600)')
tmux -S "$sock" -f /dev/null new-session -d -s team -n api -x 160 -y 40 -c "$root/api" "${work[@]}"
tmux -S "$sock" split-window -d -h -t '=team:0' -c "$root/api" "${work[@]}"
tmux -S "$sock" new-window -d -t '=team:3' -n infra -c "$root/in fra \$(touch x)" "${work[@]}"
tmux -S "$sock" new-window -d -t '=team:4' -n old -c "$root/gone" "${work[@]}"
tmux -S "$sock" new-window -d -t '=team:5' -n ended -c "$root/api" /bin/sh
tmux -S "$sock" new-window -d -t '=team:6' -n both -c "$root/both" "${work[@]}"
# Another session, without a sidebar and so without a checkpoint, has a claude in the folder of the last one.
tmux -S "$sock" new-session -d -s guest -c "$root/both" "${work[@]}"
tmux -S "$sock" set-option -pt '=guest:' @kovan-agent claude
# Neither a codex beside a claude nor one window that two sessions show makes two of a kind.
other=$(tmux -S "$sock" new-window -d -P -F '#{pane_id}' -t '=guest:' -c "$root/gone" "${work[@]}")
tmux -S "$sock" set-option -pt "$other" @kovan-agent codex
tmux -S "$sock" link-window -d -s '=team:3' -t '=guest:9'
"$bin" -S "$sock" -t team open
saved=
for _ in $(seq 100); do
    # The folder comes with the first save.
    saved=$(find "$state" -name 'workspace-v1-auto-*-team.json' 2>/dev/null | head -1) || true
    # The file beside it is written right after it.
    [[ -z $saved || ! -e ${saved%.json}.agents ]] || break
    sleep 0.1
done
[[ -n $saved ]] || fail 'no automatic checkpoint'
[[ $(jq -c '.agents' "${saved%.json}.agents") == '[]' ]] || fail 'an agent is named where none sits'
before=$(cksum < "$saved")

# Agents come without a change of the layout.
panes=()
while read -r pane; do panes+=("$pane"); done < <(tmux -S "$sock" list-panes -s -t '=team:' -F '#{?@kovan-sidebar,,#{pane_id}}' | grep .)
[[ ${#panes[@]} == 6 ]] || fail "expected six work panes: ${panes[*]}"
# The fifth has the label, but its agent has ended and a shell stands there.
for seat in 0:claude 1:claude 2:codex 3:claude 4:claude 5:claude; do
    tmux -S "$sock" set-option -pt "${panes[${seat%%:*}]}" @kovan-agent "${seat#*:}"
done
for _ in $(seq 400); do
    # All six labels, and not a save in their middle.
    [[ $(jq '.agents | length' "${saved%.json}.agents" 2>/dev/null) != 5 ]] || break
    sleep 0.1
done
[[ $(jq -c '[.agents[] | [.window, .pane, .agent, .alone]]' "${saved%.json}.agents") == \
    '[[0,0,"claude",false],[0,1,"claude",false],[3,0,"codex",true],[4,0,"claude",true],[6,0,"claude",false]]' ]] ||
    fail "$(cat "${saved%.json}.agents" 2>/dev/null || echo 'no file beside the checkpoint')"
[[ $(jq -c 'keys' "${saved%.json}.agents") == '["agents","layout","made","session"]' ]] || fail 'something more is in the file'
[[ $(cksum < "$saved") == "$before" ]] || fail 'the checkpoint itself has changed'
if grep -qE 'claude|codex|agent' "$saved"; then fail 'an older KOVAN could not read this checkpoint'; fi
echo 'PASS  the agents are noted beside the checkpoint, which stays as it was'

rmdir "$root/gone"
kill -9 "$(tmux -S "$sock" display-message -p '#{pid}')"
name=
for _ in $(seq 50); do
    name=$("$bin" -S "$sock" start --detach fresh 2>&1 | grep -o 'recover-workspace auto-[^ ]*-team ' | cut -d' ' -f2) || true
    [[ -z $name ]] || break
    sleep 0.1
done
[[ -n $name ]] || fail 'the new server names no checkpoint'
"$bin" -S "$sock" recover-workspace "$name" first > "$root/said"
ids=()
while read -r pane; do ids+=("$pane"); done < <(tmux -S "$sock" list-panes -s -t '=first:' -F '#{?@kovan-sidebar,,#{pane_id}}' | grep .)
sed -n '/^Agents that sat here/,$p' "$root/said" > "$root/offer"
cat > "$root/expected" <<E
Agents that sat here. None was started. To get one back, type its line in its pane:
  ${ids[0]}  0:api  $root/api
      claude --resume      more than one sat in this folder, choose from its list
  ${ids[1]}  0:api  $root/api
      claude --resume      more than one sat in this folder, choose from its list
  ${ids[2]}  3:infra  $root/in fra \$(touch x)
      codex resume --last  the last conversation in this folder
  ${ids[3]}  4:old  $root/gone
      claude sat here. This pane is not in its folder, and its conversations belong to that folder
  ${ids[5]}  6:both  $root/both
      claude --resume      more than one sat in this folder, choose from its list
E
diff -u "$root/expected" "$root/offer" || fail 'another offer'
sleep 1
[[ ! -e $root/started ]] || fail "an agent was started: $(cat "$root/started")"
for pane in "${ids[@]}"; do
    screen=$(tmux -S "$sock" capture-pane -p -t "$pane")
    [[ $screen != *claude* && $screen != *codex* ]] || fail "something was typed in $pane: $screen"
done
echo 'PASS  each agent is named with its pane, folder and line, nothing is started and nothing is typed'

# A folder was gone, so both files are kept. When it is back, the recovery is whole and both go.
[[ -e $saved && -e ${saved%.json}.agents ]] || fail 'the files are gone although a folder was missing'
mkdir "$root/gone"
"$bin" -S "$sock" recover-workspace "$name" second > "$root/said"
grep -qF 'claude --continue    the last conversation in this folder' "$root/said" || fail "$(cat "$root/said")"
[[ ! -e $saved && ! -e ${saved%.json}.agents ]] || fail 'a used checkpoint was kept'

# By hand: noted as well. Without the file, or with the one of another save, recovery is what it was before.
tmux -S "$sock" respawn-pane -k -t '=second:3' "${work[@]}"
tmux -S "$sock" set-option -pt '=second:3' @kovan-agent codex
"$bin" -S "$sock" -t second save-workspace hand > /dev/null
[[ $(jq -r '.agents[0].agent' "$state/workspace-v1-hand.agents") == codex ]] || fail 'a save by hand notes no agent'
tmux -S "$sock" set-option -pt '=second:3' @kovan-task 'Another layout'
"$bin" -S "$sock" -t second save-workspace later > /dev/null
cp -p "$state/workspace-v1-hand.agents" "$state/workspace-v1-later.agents"
"$bin" -S "$sock" recover-workspace later other > "$root/said"
if grep -q 'Agents that sat here' "$root/said"; then fail 'the file of another save was believed'; fi
mv "$state/workspace-v1-hand.agents" "$root/hand.agents"
"$bin" -S "$sock" recover-workspace hand plain > "$root/said"
grep -q '^Restored 5 windows in plain' "$root/said" || fail "$(cat "$root/said")"
if grep -q 'Agents that sat here' "$root/said"; then fail 'an offer out of nothing'; fi
[[ ! -e $root/started ]] || fail "an agent was started: $(cat "$root/started")"
echo 'PASS  the file goes with its checkpoint, and without it a recovery is what it was before'
