#!/usr/bin/env bash
# Keep local source paths out of Rust panic locations in distributable executables.
set -euo pipefail
sep=$'\x1f'
flags=${CARGO_ENCODED_RUSTFLAGS:-}
if [[ -z $flags && -n ${RUSTFLAGS:-} ]]; then
    flags=${RUSTFLAGS// /$sep}
fi
remap() {
    [[ $1 == /* && $1 != / ]] || return 0
    flags="${flags:+$flags$sep}--remap-path-prefix=$1=$2"
}
remap "$HOME" /build/user
remap "${CARGO_HOME:-$HOME/.cargo}" /build/cargo
remap "$(rustc --print sysroot)" /build/rust
remap "$(pwd -P)" /build/kovan
export CARGO_ENCODED_RUSTFLAGS="$flags"
cargo build --locked --offline --release
