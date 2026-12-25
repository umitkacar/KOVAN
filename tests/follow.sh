#!/usr/bin/env bash
# `kovan snapshot --follow`: one program that stays, one answer for each request, and the reasons for which it goes.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
dir=$(mktemp -d "$base/kv-follow.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$dir" KOVAN_TEST_HOME="$dir" SHELL=/bin/sh
socket="$dir/s.sock"
trap 'exec 7>&- 2>/dev/null || true; if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=snap" 2>/dev/null || true; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s snap -n work -x 100 -y 30 /bin/cat
mkfifo "$dir/ask"
ms() { local t; t=$(date +%s%N); if [[ $t == *N ]]; then echo $((${t%N} * 1000)); else echo $((t / 1000000)); fi; }

begin() { # PROGRAM FLAG...: it listens to 7 and writes to the file `said`
  local program=$1; shift
  : > "$dir/said"
  "$program" -S "$socket" snapshot --follow "$@" < "$dir/ask" > "$dir/said" 2> "$dir/err" 7>&- &
  follower=$!
  exec 7> "$dir/ask"
}
lines() { wc -l < "$dir/said" | tr -d ' '; }
answers() { # COUNT: waits until so many documents are there
  local i
  for i in {1..100}; do [[ $(lines) -ge $1 ]] && return 0; sleep 0.05; done
  fail "$1 answers expected, $(lines) there: $(cat "$dir/err")"
}
gone() { # RC: it has ended by itself
  local i rc=0
  for i in {1..100}; do kill -0 "$follower" 2>/dev/null || break; sleep 0.05; done
  kill -0 "$follower" 2>/dev/null && fail "it still runs"
  wait "$follower" || rc=$?
  exec 7>&-
  [[ $rc == "$1" ]] || fail "rc $rc and not $1: $(cat "$dir/err")"
}

echo "1 one document for each request, with its number, and none before the first"
begin "$bin" --names --clients --views
sleep 1.3
[[ $(lines) == 0 ]] || fail "it spoke first"
from=$(ms); echo "now 7" >&7; answers 1; took=$(($(ms) - from))
jq -es '.[0] | .version==1 and .request==7 and (.panes|length)==1 and .captured_ms>0 and has("clients") and has("views")' "$dir/said" > /dev/null || fail "$(cat "$dir/said")"
[[ $took -lt 900 ]] || fail "now took $took ms"
from=$(ms); echo "wait 8" >&7; answers 2; took=$(($(ms) - from))
[[ $took -ge 800 && $took -lt 3000 ]] || fail "wait took $took ms"
[[ $(jq -s '.[1].request' "$dir/said") == 8 ]] || fail
"$bin" -S "$socket" snapshot --names --clients --views | jq -e 'has("request") | not' > /dev/null || fail "a number that nobody gave"
[[ $("$bin" -S "$socket" snapshot --names --clients --views | jq -cS 'del(.captured_ms,.finished_ms,.panes[].captured_ms,.panes[].evidence_ms)') == \
   "$(jq -cSs '.[1] | del(.request,.captured_ms,.finished_ms,.panes[].captured_ms,.panes[].evidence_ms)' "$dir/said")" ]] || fail "another document than without --follow: $("$bin" -S "$socket" snapshot --names --clients --views) $(tail -n 1 "$dir/said")"

echo "2 now does not wait for a wait, and the older request has no answer any more"
echo "wait 9" >&7; sleep 0.2
from=$(ms); echo "now 10" >&7; answers 3; took=$(($(ms) - from))
[[ $took -lt 700 ]] || fail "now took $took ms behind a wait"
sleep 1.4
[[ $(jq -cs 'map(.request)' "$dir/said") == "[7,8,10]" ]] || fail "$(jq -cs 'map(.request)' "$dir/said")"

echo "3 each answer is read behind its request"
tmux -S "$socket" set-option -pt %0 @kovan-name Garden
echo "now 11" >&7; answers 4
[[ $(jq -rs '.[3].panes[0].name' "$dir/said") == Garden ]] || fail "an old answer"
before=$(($(date +%s) * 1000)); echo "now 12" >&7; answers 5
[[ $(jq -s '.[4].captured_ms' "$dir/said") -ge $before ]] || fail "read before it was asked"

echo "4 it goes when nobody listens or asks"
exec 7>&-; gone 0
begin "$bin"; echo "wait 1" >&7; sleep 0.2; exec 7>&-
from=$(ms); gone 0; [[ $(($(ms) - from)) -lt 700 ]] || fail "it held on to a wait"
[[ $(lines) == 0 ]] || fail "an answer for nobody"
if KOVAN_TEST_ALONE_MS=1 "$bin" --version > /dev/null && [[ $bin == *debug* ]]; then
  export KOVAN_TEST_ALONE_MS=600; begin "$bin"; unset KOVAN_TEST_ALONE_MS
  echo "now 1" >&7; answers 1; gone 0
fi

echo "5 what is no request ends it, with a reason"
for wrong in "later 3" "now 1" "now" "now 02" "now 99999999999999999999999999999999999999999"; do
  begin "$bin"; echo "now 1" >&7; answers 1; echo "$wrong" >&7; gone 1
  grep -q "expected .now N. or .wait N." "$dir/err" || fail "$wrong: $(cat "$dir/err")"
  [[ $(lines) == 1 ]] || fail "$wrong was answered"
done

echo "6 another program under its name, another server under its socket"
mkdir -p "$dir/k/bin" "$dir/k/lib/kovan"
cp "$bin" "$dir/k/bin/kovan"; cp "$(command -v tmux)" "$dir/k/lib/kovan/tmux"
begin "$dir/k/bin/kovan"; echo "now 1" >&7; answers 1
cp "$bin" "$dir/k/bin/new"; mv "$dir/k/bin/new" "$dir/k/bin/kovan"
echo "now 2" >&7; gone 0; [[ $(lines) == 1 ]] || fail "the old program answered behind an update"
begin "$bin"; echo "now 1" >&7; answers 1
tmux -S "$socket" kill-session -t "=snap"
for _ in {1..60}; do tmux -S "$socket" list-sessions > /dev/null 2>&1 || break; sleep 0.05; done
tmux -S "$socket" -f /dev/null new-session -d -s snap -n work -x 100 -y 30 /bin/cat
echo "now 2" >&7; gone 3
grep -q "another server" "$dir/err" || fail "$(cat "$dir/err")"
[[ $(lines) == 1 ]] || fail "one document of two servers"
begin "$bin"; echo "now 1" >&7; answers 1
tmux -S "$socket" kill-session -t "=snap"
echo "now 2" >&7; gone 1
[[ $(lines) == 1 ]] || fail "an answer without a server"
if "$bin" -S "$socket" snapshot --follow --follow < /dev/null 2> /dev/null; then fail "a flag twice"; fi
echo "PASS  follow: numbers, newest request alone, fresh answers, five ways to end"
