#!/usr/bin/env bash
# One entry point for a source checkout or a native release archive.
set -euo pipefail
cd "$(dirname "$0")"
if [[ $# -gt 1 || ${1:-} == --help ]]; then
    echo 'Usage: bash Install.command [absolute-install-prefix]'
    echo 'Default: $HOME/.local, or $HOME/.local/kovan-VERSION beside another KOVAN. Does not edit shell profiles or replace different files.'
    echo 'On macOS set KOVAN_ITERM2=1 to include the iTerm2 preview and AutoLaunch entry.'
    exit "$(( $# > 1 ? 2 : 0 ))"
fi
prefix=${1:-"$HOME/.local"}
[[ $prefix == /* && $prefix != / ]] || { echo "Choose an absolute install prefix" >&2; exit 2; }
iterm2_mode=${KOVAN_ITERM2:-0}
[[ $iterm2_mode == 0 || $iterm2_mode == 1 ]] || {
    echo "KOVAN_ITERM2 must be 0, 1 or unset" >&2; exit 2; }
if [[ $iterm2_mode == 1 && ( $(uname -s) != Darwin || ! -f integrations/iterm2/install.sh || -f PLATFORM ) ]]; then
    echo 'The iTerm2 preview requires a macOS source checkout.' >&2
    exit 2
fi
if [[ -f PLATFORM ]]; then
    machine=$(uname -m)
    # A shell under Rosetta calls an Apple Silicon Mac x86_64.
    if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then machine=arm64; fi
    platform="$(uname -s)-$machine"
    [[ $(cat PLATFORM) == "$platform" ]] || {
        echo "This package is for $(cat PLATFORM). Download the $platform package." >&2
        exit 1
    }
    if command -v sha256sum >/dev/null; then
        sha256sum -c SHA256SUMS >/dev/null
    else
        shasum -a 256 -c SHA256SUMS >/dev/null
    fi
    # A browser marks what it downloads, and macOS asks about each marked program at its first start. Until then nothing moves here.
    if [[ $platform == Darwin-* ]] && /usr/bin/xattr -p com.apple.quarantine "$PWD/core/tmux" >/dev/null 2>&1; then
        echo 'macOS may ask whether "tmux" and "kovan" may be opened, once for each. Choose Open: this installer waits for your answer.'
    fi
    if [[ $platform == Darwin-* ]] && ! "$PWD/core/tmux" -V >/dev/null; then
        echo "The Mac core cannot start. Check the package architecture and macOS version." >&2
        exit 1
    fi
    # Like install.sh: another KOVAN in the default place stays as it is, with its open sessions, and this one goes beside it.
    # Without the mode bit it is a copy of this package that was cut short, and scripts/install.sh completes it.
    differs() { [[ -L $2 || ( -x $2 && ! -d $2 ) ]] && ! cmp -s "$1" "$2"; }
    if [[ $# == 0 ]] && { differs release/kovan "$prefix/bin/kovan" || differs core/tmux "$prefix/lib/kovan/tmux"; }; then
        version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
        prefix="$HOME/.local/kovan-$version"
        printf 'Keeping the existing installation. Installing alongside it in %s\n' "$prefix"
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
# The iTerm2 front end ships with source checkouts (native archives do not carry integrations/).
if [[ $iterm2_mode == 1 ]]; then
    printf '\nInstalling the iTerm2 front end\n'
    sh integrations/iterm2/install.sh --prefix "$prefix/share/kovan-iterm2" --kovan "$prefix/bin/kovan" || {
        echo "KOVAN is installed in $prefix; the iTerm2 front end was not (see above)." >&2; exit 1; }
    printf 'iTerm2: restart iTerm2, then View > Show Toolbelt shows the KOVAN views.\n'
fi
printf '\nTry the offline demo with %q demo\n' "$prefix/bin/kovan"
