#!/usr/bin/env bash
# Requires bash, jq, tmux and a built Kovan binary. Run from the project root.
# A shell, an agent and a recovered layout stand in the folder that was named, also when its name has signs of a format, and no name
# starts anything. Where nobody can go in, no agent begins at all. A core in front of the real one takes a folder away in the moment of
# the start.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
KV_CORE=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 40 ]]; then base=/tmp; fi   # the socket of a desk has a long name
root=$(mktemp -d "$base/kv-fol.XXXXXX")
root=$(cd "$root" && pwd -P)
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state" KV_CORE KV_TAKE="$root/take" KV_BEGAN="$root/began"
# Each question goes through the core of this test, also where KOVAN could ask by itself.
export KOVAN_ASK_BY_PROGRAM=1
sessions="plain back shut"
trap '"$KV_CORE" -L screen kill-session -t "=screen" 2>/dev/null || true; for s in $sessions; do "$KV_CORE" -L kovan kill-session -t "=$s" 2>/dev/null || true; done; chmod 0700 "$root/work/"* 2>/dev/null || true' EXIT
fail() {
    printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2
    exit 1
}
mkdir -p "$root/kovan/bin" "$root/kovan/lib/kovan" "$root/bin" "$root/work"
cp "$bin" "$root/kovan/bin/kovan"
kovan="$root/kovan/bin/kovan"
cat > "$root/kovan/lib/kovan/tmux" <<'E'
#!/usr/bin/env bash
if [[ " $* " == *" new-session "* && -f $KV_TAKE ]]; then
    mv "$(cat "$KV_TAKE")" "$HOME/taken"
    mv "$KV_TAKE" "$KV_TAKE.done"
fi
exec "$KV_CORE" "$@"
E
# Its word counts as long as it runs itself, so it stays and has a cat of its own.
printf '#!/bin/sh\npwd -P >> "$KV_BEGAN"\n"%s" report claude working\ncat\n' "$kovan" > "$root/bin/claude"
chmod 0755 "$root/kovan/lib/kovan/tmux" "$root/bin/claude"
core() { "$KV_CORE" -L kovan "$@"; }
folders() { core list-panes -s -t "=$1:" -F '#{?@kovan-sidebar,,#{pane_current_path}}' | grep .; }
launch() { # DIR
    code=0
    out=$(PATH="$root/bin:$PATH" "$kovan" launch claude "$1" 'Look around' --yes --shared --wait --json 2>"$root/err" </dev/null) || code=$?
}

# The server that KOVAN begins stands in a folder that nobody deletes, whichever command begins it, and the first pane where it should.
stands() {
    local pid
    pid=$(core list-sessions -F '#{pid}' | head -n 1)
    if [[ -e /proc/$pid/cwd ]]; then readlink "/proc/$pid/cwd"; else lsof -a -p "$pid" -d cwd -Fn | sed -n 's/^n//p'; fi
}
mkdir "$root/work/first"
(cd "$root/work/first" && "$kovan" start --detach plain >/dev/null 2>"$root/err") || fail "$(cat "$root/err")"
[[ $(stands) == / && $(folders plain) == "$root/work/first" ]] || fail "start: the server stands in $(stands), the shell in $(folders plain)"
"$kovan" -L kovan -t plain save-workspace first >/dev/null
core kill-session -t '=plain'
(cd "$root/work/first" && "$kovan" -L kovan recover-workspace first back >/dev/null 2>"$root/err") || fail "$(cat "$root/err")"
[[ $(stands) == / && $(folders back) == "$root/work/first" ]] || fail "recover: the server stands in $(stands), the shell in $(folders back)"
core kill-session -t '=back'
launch "$root/work/first"
name=$(jq -r .session <<<"$out")
sessions+=" $name"
[[ $(stands) == / && $(folders "$name") == "$root/work/first" ]] || fail "launch: the server stands in $(stands), the agent in $(folders "$name")"
core kill-session -t "=$name"
echo 'PASS  the server of KOVAN stands in a folder that stays, and its first pane in the one that was named'

n=0
for odd in 'a #(touch ran)' 'b #[fg=red] #(touch ran)' 'c ##[x]' 'd #{pane_id}#S#' "e '; touch ran; '" 'f %H $(touch ran)' '#[g'; do
    place="$root/work/$odd"
    mkdir "$place"
    n=$((n + 1))
    (cd "$place" && "$kovan" start --detach plain >/dev/null 2>"$root/err") || fail "$odd: $(cat "$root/err")"
    [[ $(folders plain) == "$place" ]] || fail "the shell of $odd stands in $(folders plain)"
    launch "$place"
    [[ $code == 0 ]] || fail "$odd: exit $code $out $(cat "$root/err")"
    name=$(core display-message -p -t "$(jq -r .id <<<"$out")" '#{session_name}')
    sessions+=" $name"
    [[ $(folders "$name") == "$place" && $(tail -n 1 "$KV_BEGAN") == "$place" ]] || fail "the agent of $odd stands in $(folders "$name")"
    "$kovan" -L kovan -t plain save-workspace "kept$n" >/dev/null
    "$kovan" -L kovan recover-workspace "kept$n" back >/dev/null 2>"$root/err" || fail "$odd: $(cat "$root/err")"
    [[ $(folders back) == "$place" ]] || fail "after the recovery $odd stands in $(folders back)"
    for s in back "$name" plain; do core kill-session -t "=$s"; done
done
[[ -z $(find "$root" -name ran) ]] || fail "the name of a folder was run: $(find "$root" -name ran)"
echo 'PASS  a folder whose name has signs of a format: a shell, an agent and a recovered layout stand in it, and nothing is started'

# The desk begins an agent beside a pane, in the folder of that pane. A blank at the end of a name belongs to it.
mkdir "$root/work/blank" "$root/work/blank "
(cd "$root/work/blank " && "$kovan" start --detach plain >/dev/null 2>"$root/err") || fail "$(cat "$root/err")"
screen() { "$KV_CORE" -L screen "$@"; }
sees() {
    for _ in {1..200}; do if [[ $(screen capture-pane -p -t '=screen:') == *"$1"* ]]; then return; fi; sleep .05; done
    fail "the desk shows no $1: $(screen capture-pane -p -t '=screen:')"
}
screen -f /dev/null new-session -d -s screen -x 160 -y 40 /usr/bin/env -u TMUX -u TMUX_PANE KOVAN_LANGUAGE=en PATH="$root/bin:$PATH" "$kovan" -L kovan -t plain desk --interactive
sees SHELL
screen send-keys -t '=screen:' F9
sleep .3
screen send-keys -t '=screen:' N
sees claude
began=$(wc -l < "$KV_BEGAN")
screen send-keys -t '=screen:' Enter
for _ in {1..100}; do if [[ $(wc -l < "$KV_BEGAN") -gt $began ]]; then break; fi; sleep .05; done
[[ $(tail -n 1 "$KV_BEGAN") == "$root/work/blank " ]] || fail "the agent beside the pane began in [$(tail -n 1 "$KV_BEGAN")]"
screen kill-session -t '=screen'
core kill-session -t '=plain'
echo 'PASS  the desk begins an agent in the folder of the pane beside it, by its whole name'

began=$(wc -l < "$KV_BEGAN")
mkdir "$root/work/goes"
printf '%s' "$root/work/goes" > "$KV_TAKE"
launch "$root/work/goes"
[[ -e $KV_TAKE.done && $code != 0 ]] || fail "exit $code: $out $(cat "$root/err")"
[[ $(wc -l < "$KV_BEGAN") -eq $began ]] || fail "an agent began in $(tail -n 1 "$KV_BEGAN")"
[[ $(jq -r .outcome <<<"$out") == ended ]] || fail "$out"
echo 'PASS  a folder that goes in the moment of the start: no agent begins, and the answer says so'

# tmux takes a last ';' as the end of a command, and no line end at all. Such a folder has a name that KOVAN cannot give to it.
n=0
for odd in 'f;' $'line\nend' $'tab\tend'; do
    n=$((n + 1))
    mkdir "$root/work/$odd"
    (cd "$root/work/$odd" && "$kovan" start --detach plain >/dev/null 2>"$root/err") || fail "$(cat "$root/err")"
    "$kovan" -L kovan -t plain save-workspace "odd$n" >/dev/null
    "$kovan" -L kovan recover-workspace "odd$n" back --json >"$root/back" 2>"$root/err" || fail "$(cat "$root/err")"
    [[ $(folders back) == "$root/work" ]] || fail "the shell stands in $(folders back)"
    [[ $(jq -c '[.whole, (.panes | map(.folder_gone))]' "$root/back") == '[false,[true]]' ]] || fail "$(cat "$root/back")"
    core kill-session -t '=back'
    out=$("$kovan" -L kovan recover-workspace "odd$n" back 2>&1) || fail "$out"
    [[ $out == *" -> $root/work"* ]] || fail "nothing said: $out"
    for s in back plain; do core kill-session -t "=$s"; done
done
echo 'PASS  a folder whose name cannot be handed on: the recovered shell stands above it, and both answers say so'

if [[ $(id -u) == 0 ]]; then
    echo 'SKIP  a folder that nobody can enter: root can'
    exit 0
fi
mkdir "$root/work/shut"
(cd "$root/work/shut" && "$kovan" start --detach shut >/dev/null 2>"$root/err") || fail "$(cat "$root/err")"
"$kovan" -L kovan -t shut save-workspace shut >/dev/null
chmod 0 "$root/work/shut"
launch "$root/work/shut"
[[ $code == 1 && -z $out && $(wc -l < "$KV_BEGAN") -eq $began ]] || fail "exit $code: $out"
grep -qF 'that you can enter' "$root/err" || fail "$(cat "$root/err")"
out=$("$kovan" -L kovan recover-workspace shut back 2>&1) || fail "$out"
[[ $(folders back) == "$root/work" ]] || fail "the shell of a folder that nobody can enter stands in $(folders back)"
grep -qF "$root/work/shut -> $root/work" <<<"$out" || fail "nothing said: $out"
echo 'PASS  a folder that nobody can enter: no agent begins, and a recovered shell stands above it and says so'
