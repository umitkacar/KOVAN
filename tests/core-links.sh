#!/usr/bin/env bash
# Building the tmux core must make no symbolic or hard link, not even a transient one (the
# autoconf `ln -s` / `ln` probe). Linux with strace: every link call of every child is counted.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
if [[ $(uname -s) != Linux ]] || ! command -v strace >/dev/null; then
    echo 'SKIP  core link check needs Linux and strace'
    exit 0
fi
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-core-links.XXXXXX")
CARGO_TARGET_DIR="$root/target" strace -f -qq -o "$root/links.trace" \
    -e trace=symlink,symlinkat,link,linkat bash scripts/build-core.sh >"$root/build.log" 2>&1 ||
    fail "core build failed: $(tail -3 "$root/build.log")"
calls=$(grep -cE '(symlink|link)(at)?\(' "$root/links.trace" || true)
[[ $calls == 0 ]] || fail "$calls link calls: $(grep -E '(symlink|link)(at)?\(' "$root/links.trace" | head -3)"
echo 'PASS  the core build makes no symbolic or hard link'
