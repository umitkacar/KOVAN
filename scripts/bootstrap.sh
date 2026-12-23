#!/bin/sh
# Generated release files replace the version, the platform hashes and the release key below.
# Do not run a template or an unverified download.
kovan_install() (
    set -eu
    umask 077
    version='@VERSION@'
    machine=$(uname -m)
    # A shell under Rosetta calls an Apple Silicon Mac x86_64.
    if [ "$(uname -s)" = Darwin ] && [ "$(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then machine=arm64; fi
    case "$(uname -s)-$machine" in
        Linux-x86_64) sha='@LINUX@' ;;
        Darwin-arm64) sha='@DARWIN@' ;;
        *) echo "KOVAN requires Linux x86-64 or Apple Silicon. See the source guide." >&2; exit 2 ;;
    esac
    # Decided when the release was assembled: a release with a key is never installed without its signature.
    signer='@SIGNER@'
    [ "${#sha}" = 64 ] || { echo "Use the generated release installer." >&2; exit 1; }
    if [ -z "$signer" ]; then
        echo "This release is NOT SIGNED. Only the checksum of the download is checked." >&2
    elif ! command -v ssh-keygen >/dev/null; then
        echo "ssh-keygen is needed to check the signature of the release (Ubuntu: openssh-client)." >&2; exit 1
    fi
    prefix=${KOVAN_PREFIX:-"$HOME/.local"}
    case "$prefix" in /*) ;; *) echo "An absolute KOVAN_PREFIX is required." >&2; exit 2 ;; esac
    name="kovan-$version-$(uname -s)-$machine"
    if [ -n "${KOVAN_ARCHIVE_DIR:-}" ]; then
        case "$KOVAN_ARCHIVE_DIR" in /*) ;; *) echo "Use an absolute archive directory." >&2; exit 2 ;; esac
    fi
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/kovan-install.XXXXXXXX")
    cd "$tmp"
    for file in ${signer:+SHA256SUMS SHA256SUMS.sig} "$name.tar.gz"; do
        if [ -n "${KOVAN_ARCHIVE_DIR:-}" ]; then
            cat "$KOVAN_ARCHIVE_DIR/$file" > "$file"
        else
            curl --proto '=https' --proto-redir '=https' --retry 2 --connect-timeout 15 --max-time 180 -fsSL \
                "https://github.com/umitkacar/kovan-z/releases/download/v$version/$file" -o "$file"
        fi || { echo "Cannot get $file. Nothing was installed." >&2; exit 1; }
    done
    if [ -n "$signer" ]; then
        # The owner signs the list of files, and the list has to name this archive with the hash above.
        printf '%s\n' "$signer" > signers
        ssh-keygen -Y verify -f signers -I kovan-release -n kovan-release -s SHA256SUMS.sig < SHA256SUMS || {
            echo "The signature of the release is wrong. Nothing was installed." >&2; exit 1; }
        grep -Fqx "$sha  $name.tar.gz" SHA256SUMS || {
            echo "The signed list belongs to another release. Nothing was installed." >&2; exit 1; }
    fi
    if command -v sha256sum >/dev/null; then
        printf '%s  %s\n' "$sha" "$name.tar.gz" | sha256sum -c -
    else
        printf '%s  %s\n' "$sha" "$name.tar.gz" | shasum -a 256 -c -
    fi
    tar -xzf "$name.tar.gz"
    # Without a prefix of the person the package decides, since another KOVAN may stand in the default place.
    if [ -n "${KOVAN_PREFIX:-}" ]; then set -- "$prefix"; else set --; fi
    bash "$name/Install.command" "$@" </dev/null
    printf 'Installer cache: %s\n' "$tmp"
)
kovan_install
