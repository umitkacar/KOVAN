#!/usr/bin/env bash
# Requires bash, jq, tmux and a built Kovan binary. Run from the project root.
# `kovan launch --session NAME` takes a name whose programs have all ended, and touches nothing else. A core in front of the real one
# opens a window in that session in the very moment in which KOVAN frees the name.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE KOVAN_CHECKPOINTS KOVAN_LANGUAGE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
KV_CORE=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-nam.XXXXXX")
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color TMUX_TMPDIR="$root" XDG_STATE_HOME="$root/state" KV_CORE KV_GUEST="$root/guest"
# Each question goes through the core of this test, also where KOVAN could ask by itself.
export KOVAN_ASK_BY_PROGRAM=1
trap '"$KV_CORE" -L kovan kill-session -t "=shop" 2>/dev/null || true' EXIT
fail() {
    printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2
    exit 1
}
mkdir -p "$root/kovan/bin" "$root/kovan/lib/kovan" "$root/bin" "$root/work"
cp "$bin" "$root/kovan/bin/kovan"
kovan="$root/kovan/bin/kovan"
cat > "$root/kovan/lib/kovan/tmux" <<'E'
#!/usr/bin/env bash
# The real core. When KOVAN is about to end something and the file is there, somebody comes in first.
if [[ " $* " == *" kill-"* && -f $KV_GUEST ]]; then
    mv "$KV_GUEST" "$KV_GUEST.in"
    "$KV_CORE" -L kovan new-window -d -t '=shop:' -n guest /bin/cat
fi
exec "$KV_CORE" "$@"
E
# Its word counts as long as it runs itself, so it stays and has a cat of its own.
printf '#!/bin/sh\n"%s" report claude idle\ncat\n' "$kovan" > "$root/bin/claude"
chmod 0755 "$root/kovan/lib/kovan/tmux" "$root/bin/claude"

core() { "$KV_CORE" -L kovan "$@"; }
begin() { # CODE
    local code=0
    out=$(PATH="$root/bin:$PATH" "$kovan" launch claude "$root/work" --session shop --yes --shared --wait --json 2>"$root/err" </dev/null) || code=$?
    [[ $code == "$1" ]] || fail "exit $code, not $1: $out $(cat "$root/err")"
}
end_the_agent() {
    local agent
    agent=$(core list-panes -s -t '=shop:' -F '#{?@kovan-sidebar,,#{pane_id}}' | grep .)
    core kill-pane -t "$agent"
    [[ $(core list-panes -s -t '=shop:' -F '#{?@kovan-sidebar,sidebar,work}') == sidebar ]] || fail 'expected the sidebar alone'
}

begin 0
[[ $(jq -r .session <<<"$out") == shop ]] || fail "$out"
begin 1
grep -qF 'There is a session shop already' "$root/err" || fail "$(cat "$root/err")"
# It is the only session of this server. The server stays while the old one goes and the new one comes.
for _ in 1 2 3 4 5; do
    end_the_agent
    before=$(core display-message -p -t '=shop:' '#{pid}')
    begin 0
    [[ $(core display-message -p -t '=shop:' '#{pid}') == "$before" ]] || fail 'the server has ended meanwhile'
done
echo 'PASS  a name is free again when the sidebar is left alone, also as the only session'

end_the_agent
: > "$KV_GUEST"
begin 1
[[ -e $KV_GUEST.in ]] || fail 'nobody came in'
grep -qF 'There is a session shop already' "$root/err" || fail "$(cat "$root/err")"
[[ $(core list-panes -s -t '=shop:' -F '#{window_name} #{pane_dead}') == 'guest 0' ]] ||
    fail "the window that somebody has opened: $(core list-panes -s -t '=shop:' -F '#{window_name} #{pane_dead}' 2>&1)"
echo 'PASS  a window that somebody opens there in the same moment stays'

# The program ends at once. KOVAN takes its pane away, and in that moment somebody opens a window in the session.
core kill-session -t '=shop'
printf '#!/bin/sh\necho no login\nexit 3\n' > "$root/bin/claude"
begin 1
[[ $(jq -r .outcome <<<"$out") == ended ]] || fail "$out"
core has-session -t '=shop' 2>/dev/null && fail 'a session without a program stays behind'
: > "$KV_GUEST"
begin 1
[[ $(jq -r .outcome <<<"$out") == ended && ! -e $KV_GUEST ]] || fail "$out"
[[ $(core list-windows -t '=shop' -F '#{window_name}') == guest ]] || fail "$(core list-windows -t '=shop' 2>&1)"
[[ $(core list-panes -t '=shop:guest' -F '#{?@kovan-sidebar,,#{pane_start_command} #{pane_dead}}' | grep .) == '/bin/cat 0' ]] || fail 'the guest has ended'
echo 'PASS  a program that ends at once takes its own pane along, and nobody else has to go'
