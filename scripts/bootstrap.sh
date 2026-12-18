#!/bin/sh
# Generated release files replace the version and platform hashes below.
# Do not run a template or an unverified download.
kovan_install() (
    set -eu
    umask 077
    version='@VERSION@'
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) sha='@LINUX@' ;;
        Darwin-arm64) sha='@DARWIN@' ;;
        *) echo "KOVAN requires Linux x86-64 or Apple Silicon. See the source guide." >&2; exit 2 ;;
    esac
    [ "${#sha}" = 64 ] || { echo "Use the generated release installer." >&2; exit 1; }
    prefix=${KOVAN_PREFIX:-"$HOME/.local"}
    case "$prefix" in /*) ;; *) echo "An absolute KOVAN_PREFIX is required." >&2; exit 2 ;; esac
    name="kovan-$version-$(uname -s)-$(uname -m)"
    if [ -n "${KOVAN_ARCHIVE_DIR:-}" ]; then
        case "$KOVAN_ARCHIVE_DIR" in /*) ;; *) echo "Use an absolute archive directory." >&2; exit 2 ;; esac
    fi
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/kovan-install.XXXXXXXX")
    cd "$tmp"
    if [ -n "${KOVAN_ARCHIVE_DIR:-}" ]; then
        cat "$KOVAN_ARCHIVE_DIR/$name.tar.gz" > "$name.tar.gz"
    else
        curl --proto '=https' --proto-redir '=https' --retry 2 --connect-timeout 15 --max-time 180 -fsSL \
            "https://github.com/umitkacar/KOVAN/releases/download/v$version/$name.tar.gz" -o "$name.tar.gz"
    fi
    if command -v sha256sum >/dev/null; then
        printf '%s  %s\n' "$sha" "$name.tar.gz" | sha256sum -c -
    else
        printf '%s  %s\n' "$sha" "$name.tar.gz" | shasum -a 256 -c -
    fi
    tar -xzf "$name.tar.gz"
    bash "$name/Install.command" "$prefix" </dev/null
    printf 'Installer cache: %s\n' "$tmp"
)
kovan_install
