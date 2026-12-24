#!/usr/bin/env bash
# Requires bash, tmux, jq and a built Kovan binary. Run from the project root.
# An agent that starts KOVAN holds the names of its own session. Nothing that KOVAN begins may see them, on a
# server of its own and on one that an agent has begun. The settings of the person stay. Names are written down, never a value.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 40 ]]; then base=/tmp; fi   # the socket of a desk has a long name
root=$(mktemp -d "$base/kv-kin.XXXXXX")
mkdir -p "$root/work" "$root/bin" "$root/seen" "$root/run"
fail() {
    printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2
    exit 1
}
over() {
    local server id
    for server in kovan screen; do
        for id in $(tmux -N -L $server list-sessions -F '#{session_id}' 2>/dev/null); do tmux -N -L $server kill-session -t "$id" 2>/dev/null || true; done
    done
}
trap over EXIT

# The shell of the person and a stand-in for the agent: each pane leaves the names that it holds in a file of its own.
for name in claude shell; do
    printf '#!/bin/sh\nenv | cut -d= -f1 | sort >"%s/seen/$$.part" && mv "%s/seen/$$.part" "%s/seen/$$"\n%s\ncat\n' \
        "$root" "$root" "$root" "$([[ $name == claude ]] && printf '"%s" report claude working' "$bin")" >"$root/bin/$name"
    chmod 700 "$root/bin/$name"
done
export HOME="$root" SHELL="$root/bin/shell" TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state" XDG_RUNTIME_DIR="$root/run"
export PATH="$root/bin:$PATH"

# What the caller holds. The list comes out of the program, so that a new name is tried as well.
names=$(sed -n '/^pub(crate) const NAMES/,/^];/s/^    "\(.*\)",$/\1/p' src/of_a_session.rs)
[[ $(wc -l <<<"$names") -ge 10 ]] || fail "no list: $names"
kept='CLAUDE_CODE_OAUTH_TOKEN CLAUDE_CODE_USE_BEDROCK CODEX_HOME'
for name in $names $kept; do export "$name=of-the-caller"; done

# clean N WHAT: N new panes have written their names. None of the session, all of the person.
clean() {
    for _ in {1..100}; do
        if [[ $(find "$root/seen" -type f ! -name '*.part' | wc -l) -ge $1 ]]; then break; fi
        sleep .1
    done
    local files=("$root"/seen/*) file name
    [[ ${#files[@]} == "$1" && -f ${files[0]} ]] || fail "$2: not $1 panes: ${files[*]}"
    for file in "${files[@]}"; do
        for name in $names; do if grep -qx "$name" "$file"; then fail "$2: a new pane holds $name"; fi; done
        for name in $kept; do grep -qx "$name" "$file" || fail "$2: the setting $name is lost"; done
    done
    mkdir -p "$root/old"
    mv "$root"/seen/* "$root/old/"
}

launch() { "$bin" launch "$1" "$root/work" 'Look around' --yes --wait --shared --json </dev/null >"$root/out" 2>"$root/err" || fail "$(cat "$root/out" "$root/err")"; }

# A server that KOVAN begins, by each command that can begin one.
launch claude
clean 1 'launch, a new server'
over
"$bin" start --detach main >/dev/null
clean 1 'start, a new server'
"$bin" -L kovan -t main save-workspace kept >/dev/null
over
"$bin" -L kovan recover-workspace kept back >/dev/null
clean 1 'recover-workspace, a new server'
over

# A server that an agent has begun by itself: its surroundings hold everything, and the pane that is there does, too.
theirs() {
    tmux -L kovan -f /dev/null new-session -d -s theirs "$root/bin/shell"
    for _ in {1..100}; do if compgen -G "$root/seen/*[0-9]" >/dev/null; then break; fi; sleep .1; done
    grep -qx CLAUDECODE "$root"/seen/* || fail 'the control: this server should hold the names'
    mv "$root"/seen/* "$root/old/"
}
theirs
# The sidebar alone, as in the tmux of a person.
"$bin" -L kovan -t theirs open
tmux -L kovan new-window -d -t =theirs: "$root/bin/shell"
clean 1 'a window of tmux itself after the sidebar'
over
theirs
launch claude
clean 1 'launch, a server that stands'
# From now on the server gives them to nobody, also not to a window that a person opens with a key of tmux.
tmux -L kovan new-window -d -t =theirs: "$root/bin/shell"
clean 1 'a window of tmux itself'

# The desk stands on a server of its own, which is begun in another way.
tmux -L screen -f /dev/null new-session -d -x 120 -y 30 /bin/sh -c 'unset TMUX TMUX_PANE; "$1" -L kovan -t theirs desk --interactive; exec cat' desk "$bin"
desks() { find "$root/tmux-$(id -u)" -type s ! -name kovan ! -name screen; }
for _ in {1..100}; do if [[ -n $(desks) ]]; then break; fi; sleep .1; done
desk=$(desks)
[[ -n $desk && $desk != *$'\n'* ]] || fail "not one desk: $desk $(tmux -L screen capture-pane -p)"
held=$(tmux -N -S "$desk" show-environment -g | cut -d= -f1)
grep -qx CODEX_HOME <<<"$held" || fail "the desk has lost a setting: $held"
for name in $names; do if grep -qx "$name" <<<"$held"; then fail "the server of the desk holds $name"; fi; done
tmux -L screen send-keys q

# A name that a newer agent brings is said by the check-up, and its value is not.
export CLAUDE_CODE_OF_TOMORROW_TOKEN=nobody-may-read-this
"$bin" doctor --json >"$root/check"
jq -e 'any(.checks[]; .id=="session" and .status=="info" and (.message|contains("CLAUDE_CODE_OF_TOMORROW_TOKEN")))' "$root/check" >/dev/null ||
    fail "the check-up: $(cat "$root/check")"
if "$bin" doctor --json | grep -qE 'nobody-may-read-this|of-the-caller|OAUTH'; then fail 'the check-up says too much'; fi
unset CLAUDE_CODE_OF_TOMORROW_TOKEN
"$bin" doctor --json | jq -e 'all(.checks[]; .id!="session")' >/dev/null || fail 'the check-up warns of nothing'
echo "PASS  what KOVAN begins knows nothing of the session that started it, and keeps the settings of the person"
