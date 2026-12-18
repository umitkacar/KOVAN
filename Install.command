#!/usr/bin/env bash
# One entry point for a source checkout or a native release archive.
set -euo pipefail
cd "$(dirname "$0")"
if [[ $# -gt 1 || ${1:-} == --help ]]; then
    echo 'Usage: bash Install.command [absolute-install-prefix]'
    echo 'Default: $HOME/.local. Does not edit shell profiles or replace different files.'
    exit "$(( $# > 1 ? 2 : 0 ))"
fi
prefix=${1:-"$HOME/.local"}
[[ $prefix == /* && $prefix != / ]] || { echo "Choose an absolute install prefix" >&2; exit 2; }
if [[ -f PLATFORM ]]; then
    platform="$(uname -s)-$(uname -m)"
    [[ $(cat PLATFORM) == "$platform" ]] || {
        echo "This package is for $(cat PLATFORM). Download the $platform package." >&2
        exit 1
    }
    if command -v sha256sum >/dev/null; then
        sha256sum -c SHA256SUMS >/dev/null
    else
        shasum -a 256 -c SHA256SUMS >/dev/null
    fi
    if [[ $platform == Darwin-* ]] && ! "$PWD/core/tmux" -V >/dev/null; then
        echo "The Mac core cannot start. Check the package architecture and macOS version." >&2
        exit 1
    fi
    bash scripts/install.sh "$PWD/release/kovan" "$prefix"
else
    # Non-login terminals and Finder may omit the Rust user toolchain.
    cargo_bin=${CARGO_HOME:-"$HOME/.cargo"}/bin
    if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
        if [[ $cargo_bin == /* && -x $cargo_bin/cargo && -x $cargo_bin/rustc ]]; then
            export PATH="$cargo_bin:$PATH"
        fi
    fi
    case "$(uname -s)" in
        Darwin)
            hint='Install Xcode Command Line Tools and run: brew install rust pkgconf bison libevent'
            if ! command -v brew >/dev/null; then
                for tools in /opt/homebrew/bin /usr/local/bin; do
                    if [[ -x $tools/brew ]]; then export PATH="$PATH:$tools"; break; fi
                done
            fi
            if command -v brew >/dev/null; then
                brew_root=$(brew --prefix)
                export PATH="$brew_root/opt/bison/bin:$PATH"
                export PKG_CONFIG_PATH="$brew_root/opt/libevent/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
            fi ;;
        Linux) hint='On Ubuntu install build-essential pkg-config bison libevent-dev libncurses-dev and Rust 1.89+ with Cargo.' ;;
        *) echo "Source installer supports Linux and macOS" >&2; exit 1 ;;
    esac
    for tool in cargo rustc make cc pkg-config bison; do
        command -v "$tool" >/dev/null || { echo "Missing $tool. $hint" >&2; exit 1; }
    done
    if [[ $(uname -s) == Darwin ]] && ! command -v brew >/dev/null; then echo "$hint" >&2; exit 1; fi
    if ! pkg-config --exists libevent; then echo "Missing libevent. $hint" >&2; exit 1; fi
    make check-vendor
    if [[ ${CARGO_NET_OFFLINE:-false} != true ]]; then
        cargo fetch --locked
    fi
    make rust
    bash scripts/install.sh "${CARGO_TARGET_DIR:-$PWD/target}/release/kovan" "$prefix"
fi
"$prefix/bin/kovan" doctor
printf '\nTry the offline demo with %q demo\n' "$prefix/bin/kovan"
