#!/usr/bin/env bash
# A real, unrelated session with the same name must survive both outcomes.
set -euo pipefail
fail() { echo "FAIL  doctor path: $*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=$(mktemp -d "${TMPDIR:-/tmp}/kv.XXXXXX")
export HOME="$base" SHELL=/bin/sh
socket="$base/s"
tmux -S "$socket" -f /dev/null new-session -d -s probe /bin/cat
trap 'tmux -S "$socket" kill-session -t "=probe"' EXIT
identity() { tmux -S "$socket" list-panes -a -F '#{pid} #{session_name} #{pane_pid}'; }
before=$(identity)
export TMUX="$socket,${before%% *},0" TMUX_PANE=%0

# Reserve the terminating NUL in sun_path and 13 bytes for /kvXXXXXXXX/s.
case $(uname -s) in
    Darwin) limit=103 ;;
    Linux)  limit=107 ;;
    *) echo "SKIP  unknown socket path limit"; exit 0 ;;
esac
for prefix in a é; do
    bytes=$(printf %s "$base/$prefix" | wc -c)
    pad=$((limit - 13 - bytes))
    (( pad >= 0 )) || fail "test TMPDIR too long for boundary fixture"
    printf -v fill '%*s' "$pad" ''
    fit="$base/$prefix${fill// /x}"
    mkdir "$fit" "${fit}x"
    TMPDIR="$fit" "$bin" doctor --smoke --json | jq -e '.ready' >/dev/null || fail "$limit bytes"
    rc=0
    TMPDIR="${fit}x" "$bin" doctor --smoke --json > "$base/long" || rc=$?
    [[ $rc == 1 ]] || fail "overlong path returned $rc"
    jq -e '(.ready|not) and any(.checks[]; .id=="smoke" and .status=="fail" and
        (.message|contains("TMPDIR") and contains("too long")))' "$base/long" >/dev/null || fail "diagnosis"
    [[ -z $(ls -A "$fit") && -z $(ls -A "${fit}x") ]] || fail "probe left files"
    [[ $(identity) == "$before" ]] || fail "existing session changed"
done
echo "PASS  smoke socket byte boundary, UTF-8 and existing session isolation"
