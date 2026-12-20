#!/usr/bin/env bash
# Real binaries only. Checks run in a private directory without live agents.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
# Every exit names its step (KOVAN T10): under set -e a failing command (kovan doctor, jq -e, cmp) used to end the
# script with rc 1 and no output at all.
trap 'rc=$?; printf "FAIL %s:%s rc=%s: %s\n" "${0##*/}" "$LINENO" "$rc" "$BASH_COMMAND" >&2' ERR
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
# One fixed root per user, reused and overwritten on every run (KOVAN #216): a per-run mktemp root left a 59 MB
# copy of the binary behind each time. Nothing is deleted; the run holds a lock so two runs never share it.
# Short name: the smoke socket lives below this root and must stay under the 103-byte socket path limit.
root="${TMPDIR:-/tmp}/kvd$(id -u)"
if [[ -L $root ]] || { [[ -e $root ]] && [[ ! -d $root || ! -O $root ]]; }; then fail "unsafe test root $root"; fi
mkdir -p -m 0700 "$root"
# Re-check after mkdir, then lock INSIDE the private root (a lock file in the shared TMPDIR could be a planted link).
if [[ -L $root || ! -d $root || ! -O $root ]]; then fail "unsafe test root $root"; fi
exec 9>"$root/lock"
if command -v flock >/dev/null 2>&1; then flock 9; else echo "note: flock not found (macOS); runs of this script are not serialised" >&2; fi
export HOME="$root" TMPDIR="$root" XDG_STATE_HOME="$root/state"
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
"$bin" doctor --json > "$root/check"
"$bin" check-up --json > "$root/alias"
cmp "$root/check" "$root/alias"
jq -e '.ready and .schema==1 and any(.checks[]; .id=="core" and .status=="pass")' "$root/check" >/dev/null
if grep -Fq "$HOME" "$root/check"; then fail "doctor --json leaks the private HOME path"; fi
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
# A reused root keeps the core from the previous run; move it aside (never deleted) so "missing" is real.
if [[ -e "$root/lib/kovan/tmux" ]]; then mv -f "$root/lib/kovan/tmux" "$root/lib/kovan/tmux.previous"; fi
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
