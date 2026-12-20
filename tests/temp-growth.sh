#!/usr/bin/env bash
# KOVAN #216: a test run must not leave a new copy of the binary behind. Runs tests/doctor.sh twice in one fixed,
# reused directory and requires exactly one doctor root there afterwards. Nothing is deleted by this check.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
base="${TMPDIR:-/tmp}/kvg$(id -u)"
if [[ -L $base ]] || { [[ -e $base ]] && [[ ! -d $base || ! -O $base ]]; }; then fail "unsafe check root $base"; fi
mkdir -p -m 0700 "$base"
if [[ -L $base || ! -d $base || ! -O $base ]]; then fail "unsafe check root $base"; fi
exec 8>"$base/lock"
flock 8
TMPDIR="$base" bash "$(dirname "$0")/doctor.sh" >/dev/null
TMPDIR="$base" bash "$(dirname "$0")/doctor.sh" >/dev/null
roots=0
for entry in "$base"/kvd* "$base"/kv-doctor*; do
    if [[ -d $entry ]]; then roots=$((roots + 1)); fi
done
[[ $roots -eq 1 ]] || fail "expected one reused doctor root in $base, found $roots"
echo "PASS  doctor.sh reuses one test root (no per-run copy left behind)"
