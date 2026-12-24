#!/usr/bin/env bash
# KOVAN #216: a test run must not leave a new copy of the binary behind. Runs tests/doctor.sh twice in one fixed,
# reused directory and requires exactly one doctor root there afterwards. Nothing is deleted by this check.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
source "$(dirname "$0")/test-root.sh"
# Resolve both defaults without starting an installer or touching a system temp directory.
for setting in unset empty; do
    (
        if [[ $setting == unset ]]; then unset TMPDIR; else export TMPDIR=; fi
        [[ $(test_tmpdir) == "$PWD/target" ]] || fail "wrong default for $setting TMPDIR"
    )
done
# Keep socket paths as short as a direct invocation. Only the original
# doctor check and the intentionally invalid assets need the nested base.
parent=$(test_tmpdir)
base="$parent/kvg$(id -u)"
[[ $base == /* ]] || fail "TMPDIR must be absolute"
if [[ -L $base ]] || { [[ -e $base ]] && [[ ! -d $base || ! -O $base ]]; }; then fail "unsafe check root $base"; fi
mkdir -p -m 0700 "$base"
if [[ -L $base || ! -d $base || ! -O $base ]]; then fail "unsafe check root $base"; fi
exec 8>"$base/lock"
if command -v flock >/dev/null 2>&1; then flock 8; else echo "note: flock not found (macOS); runs of this script are not serialised" >&2; fi
TMPDIR="$base" bash "$(dirname "$0")/doctor.sh" >/dev/null
TMPDIR="$base" bash "$(dirname "$0")/doctor.sh" >/dev/null
roots=0
for entry in "$base"/kvd* "$base"/kv-doctor*; do
    if [[ -d $entry ]]; then roots=$((roots + 1)); fi
done
[[ $roots -eq 1 ]] || fail "expected one reused doctor root in $base, found $roots"
echo "PASS  doctor.sh reuses one test root (no per-run copy left behind)"

# A source checkout has no cross-platform release bundle. Exercise the
# distribution test's real checksum failure after it has allocated its root.
probe() {
    local script=$1 diagnostic
    shift
    if [[ $script == distribution ]]; then
        mkdir -p "$base/invalid"
        if diagnostic=$(TMPDIR="$parent" bash "$(dirname "$0")/distribution.sh" "$base/invalid" 2>&1); then
            fail 'distribution accepted missing assets'
        fi
        [[ $diagnostic == *SHA256SUMS* ]] || fail "$diagnostic"
    else
        # Quiet when all is well. A script that fails shows its last screen, and that must not get lost.
        if ! TMPDIR="$parent" bash "$(dirname "$0")/$script.sh" "$@" >"$base/said"; then
            tail -n 60 "$base/said" >&2
            fail "$script.sh failed, see above"
        fi
    fi
}

# Older random directories may already exist in the configured parent.
# Compare only this user's matching siblings across the two calls.
siblings() {
    local entry
    for entry in "${2%/*}/$1".* "${2%/*}/$1"-*; do
        if [[ $entry != "$2" && -d $entry && -O $entry ]]; then
            printf '%q\n' "$entry"
        fi
    done
}

check_reuse() {
    local name=$1 where first second before expected
    # The machines have their root in /tmp when this folder is too deep for the socket of a desk.
    where=$(TMPDIR=$parent; if [[ $name == kv-host ]]; then room_for_desk "$name"; fi; test_tmpdir)
    expected="$where/$name-$(id -u)"
    shift
    before=$(siblings "$name" "$expected")
    probe "$@"
    [[ -d $expected && ! -L $expected && -O $expected ]] || fail "missing private root $expected"
    first=$(du -sk "$expected" | awk '{print $1}')
    probe "$@"
    second=$(du -sk "$expected" | awk '{print $1}')
    [[ $(siblings "$name" "$expected") == "$before" ]] || fail "$name changed sibling roots"
    # Small state and log changes are fine. A second binary is not.
    (( second <= first + 1024 )) || fail "$name grew from $first to $second KiB"
    printf 'PASS  %s reused one root (%s -> %s KiB)\n' "$name" "$first" "$second"
}

check_reuse kv-inst install
check_reuse kv-rail desk operator
check_reuse kv-host machines
check_reuse kovan-assets distribution
