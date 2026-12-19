#!/usr/bin/env bash
# Real binaries only. Checks run in a private directory without live agents.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
root=$(mktemp -d /tmp/kv-doctor.XXXXXX)
export HOME="$root" TMPDIR="$root" XDG_STATE_HOME="$root/state"
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
"$bin" doctor --json > "$root/check"
"$bin" check-up --json > "$root/alias"
cmp "$root/check" "$root/alias"
jq -e '.ready and .schema==1 and any(.checks[]; .id=="core" and .status=="pass")' "$root/check" >/dev/null
if grep -Fq "$HOME" "$root/check"; then exit 1; fi
"$bin" doctor --smoke --json | jq -e '.ready and any(.checks[]; .id=="smoke" and .status=="pass")' >/dev/null
[[ -z $(find "$root" -type s -print -quit) ]] || fail
mkdir -p "$root/bin" "$root/lib/kovan"
client="$root/bin/kovan"
cat "$bin" > "$client"
chmod 755 "$client"
reject() {
    if "$client" doctor --json > "$root/error"; then exit 1; fi
    jq -e --arg fragment "$1" '(.ready|not) and any(.checks[]; .id=="core" and .status=="fail" and (.message|contains($fragment)) and (.fix|length>0))' "$root/error" >/dev/null
}
reject missing
core="$root/lib/kovan/tmux"
cat /usr/bin/true > "$core"
chmod 644 "$core"
reject executable
chmod 755 "$core"
reject version
cat "$(dirname "$bin")/../core/tmux" > "$core"
chmod 755 "$core"
PATH="$root/bin" "$client" doctor --json | jq -e '.ready and any(.checks[]; .id=="ssh" and .status=="optional") and any(.checks[]; .id=="path" and .status=="pass")' >/dev/null
echo "PASS  doctor, alias, offline readiness, optional tools, missing core, permissions, version and isolated PTY"
