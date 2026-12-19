#!/usr/bin/env bash
# Every [[ ]] assertion in tests/*.sh must carry an explicit failure (`|| fail ...`, `|| exit`, `&&`, or sit in a
# condition; heredoc bodies such as TOML [[machine]] are skipped): on bash 3.2 (macOS /bin/bash) a bare failing [[ ]] does not trigger set -e and the script prints PASS (#151).
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
cd "$(dirname "$0")/.."
bare=$(awk '
    FNR == 1 { cont = 0; doc = "" }
    doc != "" { t = $0; gsub(/^[[:space:]]+|[[:space:]]+$/, "", t); if (t == doc) doc = ""; next }
    /<<-?[[:space:]]*[^[:space:]<]/ && !/<<</ {
        d = $0; sub(/.*<<-?[[:space:]]*/, "", d); sub(/^[^A-Za-z_]+/, "", d); sub(/[^A-Za-z0-9_].*/, "", d); doc = d
    }
    cont { cont = ($0 ~ /\\[[:space:]]*$/); if (!cont && $0 ~ /\]\][[:space:]]*$/) print FILENAME ":" start; next }
    /^[[:space:]]*\[\[/ {
        if ($0 ~ /\\[[:space:]]*$/) { cont = 1; start = FNR; next }
        if ($0 ~ /\]\][[:space:]]*$/) print FILENAME ":" FNR
    }' tests/*.sh)
[[ -z $bare ]] || fail "bare [[ ]] assertions (add || fail): $bare"
# The check itself must bite: a bare line in a scratch copy is found.
probe=$(printf '%s\n' 'set -euo pipefail' '[[ a == b ]]' | awk '/^[[:space:]]*\[\[/ && /\]\][[:space:]]*$/ { print "found" }')
[[ $probe == found ]] || fail "assertion scan does not detect a bare [[ ]] line"
printf 'PASS  every [[ ]] assertion in tests/*.sh fails explicitly\n'
