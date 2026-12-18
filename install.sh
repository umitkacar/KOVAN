#!/bin/sh
# Source bootstrap for the current preview. Binary releases use scripts/bootstrap.sh.
install_immutable_source() (
    set -eu
    umask 077
    revision=62e0b84a758d52af73b3b895162b579e7411c366
    digest=990e2662bdedcd185793927093d18c3e8fd5e1711f21515f74c4fb9900931e11
    case "$(uname -s)" in Linux|Darwin) ;; *) echo "Use Ubuntu or macOS" >&2; exit 2 ;; esac
    prefix=${KOVAN_PREFIX:-"$HOME/.local"}
    case "$prefix" in /*) ;; *) echo 'KOVAN_PREFIX must be absolute' >&2; exit 2 ;; esac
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
)
install_immutable_source
