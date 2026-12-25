#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-save.XXXXXX")
root=$(cd "$root" && pwd -P)   # /tmp and /var are links on macOS, and tmux names the place itself
export HOME="$root" XDG_STATE_HOME="$root/state" SHELL=/bin/sh TERM=xterm-256color
old="$root/old"
new="$root/new"
trap 'if [[ -S $old ]]; then tmux -S "$old" kill-session -t "=studio" || true; fi; if [[ -S $new ]]; then tmux -S "$new" kill-session -t "=review" || true; fi' EXIT
trap 'echo "Workspace regression at $LINENO" >&2' ERR
mkdir "$root/path with spaces"
"$bin" -S "$old" start --detach studio
tmux -S "$old" split-window -h -t '=studio:' -c "$root/path with spaces"
tmux -S "$old" set-option -pt '=studio:' @kovan-name "reviewer"
tmux -S "$old" set-option -pt '=studio:' @kovan-task "Review two panels"
tmux -S "$old" set-option -pt '=studio:' @kovan-lane "review"
tmux -S "$old" new-window -d -t studio:5 -n 'notes ##{session_name}' -c "$root"
record() {
    tmux -S "$1" list-panes -s -t "=$2:" -F '#{window_index} #{window_name} #{window_active} #{pane_active} #{pane_left}x#{pane_top} #{pane_width}x#{pane_height} #{?@kovan-sidebar,side,#{pane_current_path}} #{@kovan-name} #{@kovan-task} #{@kovan-lane}'
}
record "$old" studio > "$root/original"
# A short write must leave the checkpoint name available for a retry.
if (trap '' XFSZ; ulimit -f 0; exec "$bin" -S "$old" -t studio save-workspace first) 2>/dev/null; then
    fail "save succeeded despite the zero file-size limit"
fi
[[ ! -e "$XDG_STATE_HOME/kovan/workspace-v1-first.json" ]] || fail "failed save published a checkpoint"
"$bin" -S "$old" -t studio save-workspace first
if "$bin" -S "$old" -t studio save-workspace first 2>/dev/null; then exit 1; fi
tmux -S "$old" kill-session -t '=studio'
if KOVAN_ACTIVITY_FILE="$root/managed" "$bin" -S "$new" recover-workspace first review 2>/dev/null; then exit 1; fi
[[ ! -S $new ]] || fail
"$bin" -S "$new" recover-workspace first review
if "$bin" -S "$new" recover-workspace first review 2>/dev/null; then exit 1; fi
record "$new" review > "$root/restored"
diff -u "$root/original" "$root/restored"
"$bin" -S "$new" -t review list |jq -e 'length==3 and any(.[]; .task=="Review two panels" and .lane=="review")' >/dev/null
echo 'PASS  server loss, layout, index gap, sidebar, selection, folders, task labels and no overwrite'

# One folder that was removed, and names that nobody expects, stop neither the save nor the recovery of all the others.
mkdir -p "$root/work/clone/deep" "$root/work/later"
tmux -S "$new" new-window -d -t review:7 -n 'odd\;' -c "$root/work/clone/deep"
tmux -S "$new" set-option -pt '=review:7' @kovan-lane 'mine'
tmux -S "$new" set-option -pt '=review:7' @kovan-task 'Look again\;'
tmux -S "$new" new-window -d -t review:8 -n later -c "$root/work/later"
rmdir "$root/work/clone/deep" "$root/work/clone"
"$bin" -S "$new" -t review save-workspace odd
rmdir "$root/work/later"
"$bin" -S "$new" recover-workspace odd third > "$root/said"
trap 'if [[ -S $new ]]; then for s in review third; do tmux -S "$new" kill-session -t "=$s" || true; done; fi' EXIT
tmux -S "$new" list-panes -t '=third:7' -F '#{window_name}|#{pane_current_path}|#{@kovan-task}|#{@kovan-lane}' > "$root/seven"
[[ $(<"$root/seven") == "odd|$root/work|Look again|" ]] || fail "$(<"$root/seven")"
[[ $(tmux -S "$new" display-message -p -t '=third:8' '#{pane_current_path}') == "$root/work" ]] || fail
grep -qF "7:odd  $root/work/clone/deep -> $root/work" "$root/said" || fail "$(<"$root/said")"
grep -qF "8:later  $root/work/later -> $root/work" "$root/said" || fail "$(<"$root/said")"
[[ $(grep -c -- ' -> ' "$root/said") == 2 && -e $XDG_STATE_HOME/kovan/workspace-v1-odd.json ]] || fail "$(<"$root/said")"
diff -u "$root/original" <(record "$new" third | grep -vE '^[78] ')
echo 'PASS  a removed folder and odd names: the rest is saved and comes back, and each stand-in is named'

# A person gets their own shell back, as `kovan start` opens it, and not /bin/sh.
mine="$root/mine"
trap 'if [[ -S $new ]]; then for s in review third; do tmux -S "$new" kill-session -t "=$s" || true; done; fi; if [[ -S $mine ]]; then tmux -S "$mine" kill-session -t "=own" || true; fi' EXIT
SHELL=$(command -v bash)
"$bin" -S "$mine" recover-workspace first own >/dev/null
for _ in $(seq 100); do
    shells=$(tmux -S "$mine" list-panes -s -t '=own:' -F '#{?@kovan-sidebar,,#{pane_current_command}}' | grep . | sort | uniq -c | tr -s ' ')
    [[ $shells != ' 3 bash' ]] || break
    sleep 0.1
done
[[ $shells == ' 3 bash' ]] || fail "not the shell of the person: $shells"
echo 'PASS  recovery opens the shell of the person'

# These shells edit their line, so KOVAN sees when they are at their prompts. It does not wait two seconds then. One quick time of
# five is enough: a busy computer makes the rest of it slow.
quick=
for n in 1 2 3 4 5; do
    before=$(python3 -c 'import time; print(time.monotonic())')
    "$bin" -S "$mine" recover-workspace first "quick$n" >/dev/null
    quick=$(python3 -c 'import sys, time; print("yes" if time.monotonic() - float(sys.argv[1]) < 1.9 else "")' "$before")
    tmux -S "$mine" kill-session -t "=quick$n"
    [[ -z $quick ]] || break
done
[[ -n $quick ]] || fail 'the wait goes by the clock'
echo 'PASS  recovery goes on when the shells are at their prompts'

# A line break or a separator in one pane does not spoil the rows of the others, and a folder that cannot be read is not the root.
# "two lines" is another folder: the pane must not open there.
mkdir -p "$root/plain" "$root/hidden" "$root/two"$'\n'"lines" "$root/two lines"
three="$root/three"
trap 'if [[ -S $new ]]; then for s in review third; do tmux -S "$new" kill-session -t "=$s" || true; done; fi; if [[ -S $mine ]]; then tmux -S "$mine" kill-session -t "=own" || true; fi; if [[ -S $three ]]; then for s in rows again; do tmux -S "$three" kill-session -t "=$s" || true; done; fi' EXIT
tmux -S "$three" -f /dev/null new-session -d -s rows -x 120 -y 30 -c "$root/plain" -n good /bin/cat
tmux -S "$three" new-window -d -t rows:3 -n odd -c "$root/two"$'\n'"lines" /bin/cat
tmux -S "$three" set-option -pt '=rows:3' @kovan-task 'First'$'\n''second'$'\x1f''third'
tmux -S "$three" set-option -pt '=rows:3' @kovan-name 'a'$'\n''b'
expected="0|$root/plain|| 3|$root|First second third|a b"
if [[ $(uname -s) == Linux ]]; then
    # A program that hides its folder, as one with other rights does.
    tmux -S "$three" new-window -d -t rows:4 -n hidden -c "$root/hidden" \
        python3 -c 'import ctypes, time; ctypes.CDLL(None).prctl(4, 0, 0, 0, 0); time.sleep(600)'
    for _ in $(seq 100); do
        [[ -n $(tmux -S "$three" display-message -p -t '=rows:4' '#{pane_current_path}') ]] || break
        sleep 0.1
    done
    [[ -z $(tmux -S "$three" display-message -p -t '=rows:4' '#{pane_current_path}') ]] || fail 'the folder is not hidden'
    expected+=" 4|$root/hidden||"
fi
"$bin" -S "$three" -t rows save-workspace rows
"$bin" -S "$three" recover-workspace rows again >/dev/null
got=$(tmux -S "$three" list-panes -s -t '=again:' -F '#{window_index}|#{pane_current_path}|#{@kovan-task}|#{@kovan-name}' | paste -sd ' ' -)
[[ $got == "$expected" ]] || fail "$got"
echo 'PASS  line breaks, separators and a hidden folder in one pane: every pane is saved and comes back'

# Startup files that end the shell: the panes close, so the automatic checkpoint stays and the command fails.
# One pane beside a sidebar, and a shell that lives for half a second: the rebuilding itself meets no fault.
echo 'sleep 0.5; exit 0' > "$root/.bash_profile"
ends="$root/ends"
trap 'if [[ -S $new ]]; then for s in review third; do tmux -S "$new" kill-session -t "=$s" || true; done; fi; if [[ -S $mine ]]; then tmux -S "$mine" kill-session -t "=own" || true; fi; if [[ -S $three ]]; then for s in rows again; do tmux -S "$three" kill-session -t "=$s" || true; done; fi; if [[ -S $ends ]]; then for s in keeper lost back; do tmux -S "$ends" kill-session -t "=$s" 2>/dev/null || true; done; fi' EXIT
tmux -S "$ends" -f /dev/null new-session -d -s keeper -x 120 -y 30 -c "$root" /bin/cat
"$bin" -S "$ends" -t keeper open
"$bin" -S "$ends" -t keeper save-workspace one
cp -p "$XDG_STATE_HOME/kovan/workspace-v1-one.json" "$XDG_STATE_HOME/kovan/workspace-v1-auto-one.json"
if "$bin" -S "$ends" recover-workspace auto-one lost > "$root/said" 2>&1; then fail "a recovery without its panes succeeded: $(<"$root/said")"; fi
grep -qF '0 of 1 panes are still open in lost.' "$root/said" || fail "$(<"$root/said")"
[[ -e $XDG_STATE_HOME/kovan/workspace-v1-auto-one.json ]] || fail "the checkpoint is gone: $(<"$root/said")"
# One that asks for a key first waits for it in the same way as a prompt, but it is none.
echo 'read -rs -t 0.6 -n 1; exit 0' > "$root/.bash_profile"
if "$bin" -S "$ends" recover-workspace auto-one lost > "$root/said" 2>&1; then fail "a question was taken for a prompt: $(<"$root/said")"; fi
[[ -e $XDG_STATE_HOME/kovan/workspace-v1-auto-one.json ]] || fail "the checkpoint is gone: $(<"$root/said")"
mv "$root/.bash_profile" "$root/profile.off"
"$bin" -S "$ends" recover-workspace auto-one back > "$root/said"
grep -qF 'The automatic checkpoint auto-one is retired.' "$root/said" || fail "$(<"$root/said")"
[[ ! -e $XDG_STATE_HOME/kovan/workspace-v1-auto-one.json ]] || fail 'the used checkpoint was kept'
echo 'PASS  a shell that ends at once costs no checkpoint'
