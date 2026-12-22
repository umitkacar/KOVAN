#!/bin/sh
# Source bootstrap for the current preview. Binary releases use scripts/bootstrap.sh.
install_immutable_source() (
    set -eu
    umask 077
    revision=fc85f80aa1ca0eabd2405cefdc08542c7838a519
    digest=f78774e45b6833c62981595f5684ee0bb4d379554e08a86c5dae740b21057c12
    case "$(uname -s)" in Linux|Darwin) ;; *) echo "Use Ubuntu or macOS" >&2; exit 2 ;; esac
    prefix=${KOVAN_PREFIX:-"$HOME/.local"}
    case "$prefix" in /|'') echo 'Choose a non-root install prefix' >&2; exit 2 ;; /*) ;; *) echo 'KOVAN_PREFIX must be absolute' >&2; exit 2 ;; esac
    # Preserve managed installations and their operator files. Never execute
    # or replace a pre-existing program to decide which build it is.
    if [ -z "${KOVAN_PREFIX:-}" ] && { [ -e "$prefix/bin/kovan" ] || [ -L "$prefix/bin/kovan" ] || [ -e "$prefix/lib/kovan/tmux" ]; }; then
        prefix="$HOME/.local/kovan-$revision"
        printf 'Keeping the existing installation. Installing alongside it in %s\n' "$prefix"
    fi
    # A fresh terminal may not have loaded rustup's shell profile.
    cargo_bin=${CARGO_HOME:-"$HOME/.cargo"}/bin
    case "$cargo_bin" in
        /*) if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
                if [ -x "$cargo_bin/cargo" ] && [ -x "$cargo_bin/rustc" ]; then
                    PATH="$cargo_bin:$PATH"; export PATH
                fi
            fi ;;
    esac
    if [ "$(uname -s)" = Darwin ]; then
        PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"; export PATH
    fi
    for tool in cargo rustc bash curl tar make cc pkg-config bison; do
        if ! command -v "$tool" >/dev/null; then
            printf 'Missing %s. This preview builds from source.\n' "$tool" >&2
            echo 'Ubuntu: install build-essential pkg-config bison libevent-dev libncurses-dev curl and Rust 1.89+ with Cargo.' >&2
            echo 'macOS: install Xcode Command Line Tools, then brew install rust pkgconf bison libevent.' >&2
            echo 'https://github.com/umitkacar/KOVAN/blob/main/docs/install.md#install-from-source' >&2
            exit 1
        fi
    done
    if ! rustc --version | awk 'NR==1 {split($2,n,"."); ok=(n[1]+0>1 || (n[1]==1 && n[2]+0>=89))} END {exit !ok}'; then
        echo 'Rust 1.89 or newer is required. Update the active toolchain and retry.' >&2
        exit 1
    fi
    work=$(mktemp -d "${TMPDIR:-/tmp}/kovan-source.XXXXXXXX")
    cd "$work"
    printf 'Building the KOVAN source preview in %s\n' "$work"
    curl --proto '=https' --proto-redir '=https' --retry 2 --connect-timeout 15 --max-time 180 -fsSL \
        "https://codeload.github.com/umitkacar/KOVAN/tar.gz/$revision" -o source.tar.gz
    if command -v sha256sum >/dev/null; then
        printf '%s  source.tar.gz\n' "$digest" | sha256sum -c -
    else
        printf '%s  source.tar.gz\n' "$digest" | shasum -a 256 -c -
    fi
    tar -xzf source.tar.gz
    export KOVAN_BUILD_REVISION="$revision"
    bash "KOVAN-$revision/Install.command" "$prefix" </dev/null
    "$prefix/bin/kovan" doctor --smoke </dev/null
    printf 'Verified installation: %s/bin/kovan\n' "$prefix"
)
install_immutable_source
