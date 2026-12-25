#!/usr/bin/env bash
# Requires bash, python3, tmux and a built Kovan binary. Run from the project root.
# tmux gives up on a format after 100 ms and leaves the rest of it out, with success and without a word.
# A core in front of the real one answers like that, as often as a file says. A cut answer never becomes a checkpoint.
# tests/cut_answers.sh looks at the lists and the views; this one at what is written to the disk.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
core=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-cut.XXXXXX")
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
sock="$root/s"
trap 'if [[ -S $sock ]]; then for s in garden slow1 slow2 slow3 slow4 slow5; do tmux -S "$sock" kill-session -t "=$s" 2>/dev/null || true; done; fi
if [[ -S $sock.back ]]; then tmux -S "$sock.back" kill-session -t "=back" 2>/dev/null || true; fi' EXIT
fail() {
    echo "cut save: $*" >&2
    exit 1
}
mkdir -p "$root/kovan/bin" "$root/kovan/lib/kovan" "$root/beds"
cp "$bin" "$root/kovan/bin/kovan"
# A core that stands in front of the real one is asked only when questions go by a program (src/mux/wire.rs).
export KOVAN_ASK_BY_PROGRAM=1
cat > "$root/kovan/lib/kovan/tmux" <<'E'
#!/usr/bin/env python3
"""The real core, but the next answers to list-panes are cut, as many as KV_CUTS says. KV_CORE is the real one."""
import os
import sys
import time

args, cuts = sys.argv[1:], os.environ.get("KV_CUTS", "/dev/null")
left = open(cuts).read().strip() if os.path.exists(cuts) else ""
if "list-panes" in args and "-F" in args and left not in ("", "0"):
    with open(cuts, "w") as file:
        file.write(str(int(left) - 1))
    at = args.index("-F") + 1
    text, out, n = args[at], "", 0
    while n < len(text):
        if text.startswith(("#{?", "#{s/"), n):
            depth, n = 1, n + 2
            while depth:
                depth += {"{": 1, "}": -1}.get(text[n], 0)
                n += 1
        else:
            out += text[n]
            n += 1
    args[at] = out
# The count of the panes after a recovery holds plain names alone. tmux leaves those out as well: here it stops at the second one.
short = os.environ.get("KV_SHORT", "/dev/null")
left = open(short).read().strip() if os.path.exists(short) else ""
if left not in ("", "0") and any(arg.startswith("#{pane_dead}#{@kovan-sidebar}") for arg in args):
    with open(short, "w") as file:
        file.write(str(int(left) - 1))
    args = ["#{pane_dead}" if arg.startswith("#{pane_dead}#{@kovan-sidebar}") else arg for arg in args]
# A save that takes long. It asks for the layout of the windows and nothing else does; here it waits as long as the file is there.
hold = os.environ.get("KV_HOLD", "/dev/null")
if os.path.isfile(hold) and any("#{window_layout}" in arg for arg in args):
    with open(hold + ".who", "w") as file:
        file.write(str(os.getpid()))
    while os.path.exists(hold):
        time.sleep(0.02)
os.execv(os.environ["KV_CORE"], [os.environ["KV_CORE"], *args])
E
chmod 0755 "$root/kovan/lib/kovan/tmux"
export KV_CORE="$core" KV_HOLD="$root/hold"
kovan="$root/kovan/bin/kovan"
state="$root/state/kovan"

tmux -S "$sock" -f /dev/null new-session -d -s garden -n beds -x 120 -y 30 -c "$root/beds" /bin/cat
tmux -S "$sock" set-option -pt '=garden:' @kovan-task 'Water the beds'
# The sidebar runs without KV_CUTS, so that only the commands below meet a cut answer.
"$kovan" -S "$sock" -t garden open
export KV_CUTS="$root/cuts"
"$kovan" -S "$sock" -t garden save-workspace good
grep -qF 'Water the beds' "$state/workspace-v1-good.json" || fail "$(cat "$state/workspace-v1-good.json")"

echo 40 > "$KV_CUTS"
if "$kovan" -S "$sock" -t garden save-workspace rubbish > "$root/said" 2>&1; then
    fail "a cut answer was saved: $(cat "$state/workspace-v1-rubbish.json")"
fi
[[ $(cat "$KV_CUTS") -lt 40 ]] || fail 'no answer was cut'
grep -qF 'tmux did not answer to its end' "$root/said" || fail "$(cat "$root/said")"
[[ ! -e $state/workspace-v1-rubbish.json ]] || fail 'a cut answer left a file'
echo 40 > "$KV_CUTS"
[[ $("$kovan" -S "$sock" checkpoints) == 'garden: unknown: tmux did not answer to its end'* ]] || fail "$("$kovan" -S "$sock" checkpoints)"

# One cut answer is asked for again.
echo 1 > "$KV_CUTS"
"$kovan" -S "$sock" -t garden save-workspace again > /dev/null
[[ $(cat "$KV_CUTS") == 0 ]] || fail 'the first answer was not cut'
cmp "$state/workspace-v1-good.json" "$state/workspace-v1-again.json" || fail 'the second answer differs'
echo 'PASS  an answer that tmux cut is asked for again and never saved'

# A shell that ends a moment later leaves the sidebar alone. When tmux leaves out which pane is the sidebar, that one looks like an
# open work pane, and the only checkpoint would go.
echo 0 > "$KV_CUTS"
auto=
for _ in $(seq 100); do
    auto=$(find "$state" -name 'workspace-v1-auto-*.json' | head -1)
    [[ -z $auto ]] || break
    sleep 0.1
done
[[ -n $auto ]] || fail 'the sidebar has saved nothing'
name=${auto##*/workspace-v1-}
# The shell ends on a sign and not on a clock: on a busy computer the rebuilding can take longer than any time chosen here.
echo 'until [ -e "$HOME/end" ]; do sleep 0.05; done; exit 0' > "$root/.bash_profile"
export KV_SHORT="$root/short"
echo 2 > "$KV_SHORT"
SHELL=$(command -v bash) "$kovan" -S "$sock.back" recover-workspace "${name%.json}" back > "$root/said" 2>&1 &
recovery=$!
for _ in $(seq 400); do
    if grep -q '^Restored' "$root/said" || ! kill -0 "$recovery" 2>/dev/null; then break; fi
    sleep 0.05
done
: > "$root/end"
if wait "$recovery"; then fail "nothing came back, and it said: $(cat "$root/said")"; fi
[[ $(cat "$KV_SHORT") == 0 ]] || fail 'the count was not cut'
[[ -e $auto ]] || fail "the checkpoint is gone: $(cat "$root/said")"
echo 'PASS  a cut count of the panes costs no checkpoint'

# A save can take seconds, on a busy disk for one, and the list of the agents never waits for it. KOVAN gives up on a silent tmux
# after three seconds, so a computer that needs longer for the first list proves nothing: another sidebar tries it again.
beside=
for n in 1 2 3 4 5; do
    : > "$KV_HOLD"
    : > "$KV_HOLD.who"
    tmux -S "$sock" new-session -d -s "slow$n" -n "bed$n" -x 120 -y 30 -c "$root/beds" /bin/cat
    "$kovan" -S "$sock" -t "slow$n" open
    side=$(tmux -S "$sock" list-panes -s -t "=slow$n:" -F '#{?@kovan-sidebar,#{pane_id},}' | grep .)
    for _ in $(seq 200); do
        who=$(cat "$KV_HOLD.who")
        if tmux -S "$sock" capture-pane -p -t "$side" | grep -qF ' SHELL' && [[ -n $who ]]; then
            if kill -0 "$who" 2>/dev/null; then beside=$n; fi
            break
        fi
        sleep 0.05
    done
    mv "$KV_HOLD" "$root/held$n"
    if [[ -n $beside ]]; then break; fi
done
[[ -n $beside ]] || fail "the list waited for the save: $(tmux -S "$sock" capture-pane -p -t "$side" | grep .)"
for _ in $(seq 100); do
    [[ $("$kovan" -S "$sock" checkpoints) != *"slow$beside: saved"* ]] || break
    sleep 0.1
done
[[ $("$kovan" -S "$sock" checkpoints) == *"slow$beside: saved"* ]] || fail "$("$kovan" -S "$sock" checkpoints)"
echo 'PASS  the list is there while a save still waits, and the save comes'
