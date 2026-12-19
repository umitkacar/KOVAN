#!/usr/bin/env bash
# Exercise the actual user toolchain in a shell without its Cargo directory.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
root=${CARGO_HOME:-"$HOME/.cargo"}
if [[ $(uname -s) != Linux || ! -x $root/bin/cargo || ! -x $root/bin/rustc ]]; then
    echo 'SKIP  requires Linux with a user Cargo toolchain'
    exit 0
fi
export PATH=/usr/bin:/bin
if command -v cargo >/dev/null || command -v rustc >/dev/null; then
    echo 'SKIP  system toolchain would hide the missing-PATH case'
    exit 0
fi
prefix=$(mktemp -d "${TMPDIR:-/tmp}/kv-path.XXXXXX")
export CARGO_NET_OFFLINE=true
bash Install.command "$prefix/local install"
"$prefix/local install/bin/kovan" --version
[[ $("$prefix/local install/lib/kovan/tmux" -V) == 'tmux 3.8a' ]] || fail
echo 'PASS  source installation finds Cargo outside PATH'
