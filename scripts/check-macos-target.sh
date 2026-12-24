#!/usr/bin/env bash
# Stop when a program or a library archive needs a newer macOS than the one named in MACOSX_DEPLOYMENT_TARGET.
#   MACOSX_DEPLOYMENT_TARGET=14.0 bash scripts/check-macos-target.sh FILE...
# Two questions for each FILE: for which macOS was each part of it built, and does it call a function that the named macOS does
# not have? The linker marks such a call as weak: the program starts there, and ends at the call.
set -euo pipefail
export LC_ALL=C
target=${MACOSX_DEPLOYMENT_TARGET:?name the oldest macOS, for example 14.0}
[[ $target =~ ^[0-9]+\.[0-9]+$ ]] || { echo "Not a macOS version: $target" >&2; exit 2; }
(( $# )) || { echo 'usage: check-macos-target.sh FILE...' >&2; exit 2; }
for file; do
    built=$(otool -l "$file" | awk '$1 == "cmd" {old = $2 == "LC_VERSION_MIN_MACOSX"} $1 == "minos" || (old && $1 == "version") {print $2}' |
        sort -u -t. -k1,1n -k2,2n)
    [[ -n $built ]] || { echo "$file does not say for which macOS it was built" >&2; exit 1; }
    newest=$(tail -n 1 <<< "$built")
    if [[ $(printf '%s\n' "$target" "$newest" | sort -t. -k1,1n -k2,2n | tail -n 1) != "$target" ]]; then
        echo "$file was built for macOS $newest, and the release promises $target" >&2
        exit 1
    fi
    weak=$(nm -m "$file" 2>/dev/null | awk '/\(undefined\) weak external/ {print $4}' | sort -u | head -n 5)
    [[ -z $weak ]] || { echo "$file calls what macOS $target does not have:" $weak >&2; exit 1; }
done
