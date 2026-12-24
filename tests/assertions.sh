#!/usr/bin/env bash
# Every [[ ]] or (( )) test used as a statement in tests/*.sh must fail explicitly (`|| fail`, `|| exit`, or sit in a
# condition): on bash 3.2 (macOS /bin/bash) a failing bare [[ ]] or (( )) does not trigger set -e, so a script would print
# PASS after a failed check (#151). Heredoc bodies (for example TOML [[machine]]) are skipped; an unterminated heredoc fails.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
cd "$(dirname "$0")/.."
scan='
function report(what, at, file) { print (file == "" ? FILENAME : file) ":" at ": " what }
FNR == 1 { if (doc != "") report("unterminated heredoc", docat, docfile); cont = 0; doc = "" }
doc != "" { t = $0; gsub(/^[[:space:]]+|[[:space:]]+$/, "", t); if (t == doc) doc = ""; next }
{
    line = $0
    if (line ~ /<<-?[[:space:]]*[A-Za-z_"\047]/ && line !~ /<<</ && line !~ /\$\(\(/) {
        d = line; sub(/.*<<-?[[:space:]]*/, "", d); gsub(/["\047]/, "", d); sub(/[^A-Za-z0-9_].*/, "", d)
        if (d != "") { doc = d; docat = FNR; docfile = FILENAME }
    }
    if (cont) { cont = (line ~ /\\[[:space:]]*$/); if (!cont && line ~ /(\]\]|\)\))[[:space:]]*;?[[:space:]]*$/) report("bare test", start); next }
    sub(/[[:space:]]+#[^"\047]*$/, "", line)
    n = split(line, seg, ";")
    last = seg[n]; if (last ~ /^[[:space:]]*$/ && n > 1) last = seg[n - 1]
    sub(/^[[:space:]]*(do|then|else)[[:space:]]+/, "", last)
    if (last ~ /^[[:space:]]*(\[\[|\(\()/) {
        if (last ~ /\\[[:space:]]*$/) { cont = 1; start = FNR; next }
        if (last ~ /(\]\]|\)\))[[:space:]]*$/) report("bare test", FNR)
    }
}
END { if (doc != "") report("unterminated heredoc", docat, docfile) }'
# This file is left out: its own fixture text would be read as code; the self-test below covers the scanner.
bare=$(awk "$scan" $(ls tests/*.sh | grep -v "^tests/assertions.sh$"))
[[ -z $bare ]] || fail "add || fail to: $bare"
# macOS wc pads its count with blanks ("       1"), so a string test of its output never matches there.
wc_text='wc -[lcw][^|)]*\)[[:space:]]*(==|!=)'
padded=$(grep -nE "$wc_text" $(ls tests/*.sh | grep -v "^tests/assertions.sh$") || true)
[[ -z $padded ]] || fail "compare wc counts with -eq, not ==: $padded"
[[ $(printf '%s\n' '[[ $(ls | wc -l) == 1 ]]' '[[ $(ls|wc -l) -eq 1 ]]' '[[ $(wc -c <f) != 3 ]]' | grep -cE "$wc_text") == 2 ]] ||
    fail "wc self-test: expected 2 string tests"
# The same program must find every bare shape in a fixture and nothing else.
fixture=$(cat <<'FIXTURE'
[[ a == b ]]
[[ a == b ]];
[[ a == b ]] # a note
true; [[ a == b ]]
(( 1 == 2 ))
[[ $(printf x) \
    == y ]]
[[ a == b ]] || fail
if [[ a == b ]]; then :; fi
while [[ a == b ]]; do :; done
[[ a == b ]] && echo yes
x=$(( 1 + 2 ))
cat <<EOF
[[machine]]
EOF
FIXTURE
)
hits=$(printf '%s\n' "$fixture" | awk "$scan" | sed 's/.*:\([0-9]*\): .*/\1/' | tr '\n' ' ')
[[ $hits == "1 2 3 4 5 6 " ]] || fail "scanner self-test: expected lines 1-6, got '$hits'"
[[ $(printf '%s\n' 'cat <<EOF' '[[ a == b ]]' | awk "$scan") == *"unterminated heredoc"* ]] ||
    fail "scanner self-test: unterminated heredoc not reported"
printf 'PASS  every [[ ]] and (( )) test in tests/*.sh fails explicitly; no wc count is compared as text\n'

# A script that nobody runs shows nothing. `make check` names each one, or another script runs it or reads it in, or it is a step
# of a release. By hand alone, since they compare with other programs or want a second computer: docs/testing.md, docs/network-test.md.
by_hand=' compare.py flow_race.py network.py '
lines=$(grep -hvE '^[[:space:]]*#' tests/*.sh)
for script in tests/*.sh tests/*.py; do
    name=${script##*/}
    [[ $by_hand != *" $name "* ]] || continue
    grep -qF "$script" Makefile docs/distribution.md && continue
    grep -qE "(source|\.|python3) .*/${name//./\\.}(\"|[[:space:]]|\$)" <<< "$lines" && continue
    fail "nothing runs $script: name it in the Makefile"
done
printf 'PASS  each script in tests is run, but for three that are run by hand\n'
