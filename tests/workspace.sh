#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-save.XXXXXX")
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
