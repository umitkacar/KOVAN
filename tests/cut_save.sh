#!/usr/bin/env bash
# Requires bash, python3, tmux and a built Kovan binary. Run from the project root.
# tmux gives up on a format after 100 ms and leaves the parts empty that it had to work out, with success and without a word.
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
trap 'if [[ -S $sock ]]; then tmux -S "$sock" kill-session -t "=garden" 2>/dev/null || true; fi' EXIT
fail() {
    echo "cut save: $*" >&2
    exit 1
}
mkdir -p "$root/kovan/bin" "$root/kovan/lib/kovan" "$root/beds"
cp "$bin" "$root/kovan/bin/kovan"
cat > "$root/kovan/lib/kovan/tmux" <<'E'
#!/usr/bin/env python3
"""The real core, but the next answers to list-panes are cut, as many as KV_CUTS says. KV_CORE is the real one."""
import os
import sys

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
os.execv(os.environ["KV_CORE"], [os.environ["KV_CORE"], *args])
E
chmod 0755 "$root/kovan/lib/kovan/tmux"
export KV_CORE="$core"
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
