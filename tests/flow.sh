#!/usr/bin/env bash
# End-to-end tests against a private tmux server. No live agents or prompts.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-flow.XXXXXX")
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
export HOME="$root" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$root/state"
socket="$root/a"
t() { tmux -S "$socket" "$@"; }
trap 'if [[ -S $socket ]]; then t kill-session -t "=review"; fi' EXIT
t -f /dev/null new-session -d -s review -x 120 -y 28 /bin/sh -c '
    printf "• Working (1m 4s • esc to interrupt)\n"
    while [ ! -f "$1/idle" ]; do sleep 0.05; done
    printf "\033[2J\033[H› Ask Codex to do anything\nGPT-6.x Astra · demo · medium\n← to return · ? for shortcuts"
    exec /bin/cat
' demo "$root"
t set-option -pt %0 @kovan-agent codex
f() { "$bin" -S "$socket" flow studio "$@"; }
reject() { if "$@" >"$root/out" 2>&1; then echo "unexpected success $*"; exit 1; fi; }
f enroll alice verify %0 >/dev/null
f submit job1 owner verify "Review docs" |jq -e '.state=="waiting"' >/dev/null
f tick |jq -e '.workers[0].state=="working" and .jobs[0].state=="waiting"' >/dev/null
start=$(python3 -c 'import time; print(time.monotonic_ns()//1000000)')
touch "$root/idle"
for i in {1..50}; do
    if f tick |jq -e '.jobs[0].state=="recorded"' >/dev/null; then break; fi
    sleep .05
done
f status |jq -e '.workers[0].state=="idle" and .workers[0].age_ms>=0 and .jobs[0].worker=="alice"' >/dev/null
echo "PASS  observed transition and assignment in $(($(python3 -c 'import time; print(time.monotonic_ns()//1000000)')-start)) ms"
f submit job1 owner verify "Review docs" |jq -e '.state=="recorded"' >/dev/null
reject f submit job1 owner verify "Conflict"
reject f started job1 alice 1
reject f seen job1 bob 1
reject f seen job1 alice 2
for _ in 1 2; do f mail alice | jq -e '.unread==1' >/dev/null; done
f mail alice | jq -e 'has("quiet_window") and .quiet_window == null' >/dev/null
f quiet alice 22 7 | jq -e '. == [22,7]' >/dev/null
for _ in 1 2; do
    f mail alice | jq -e '.quiet_window == [22,7] and (.quiet | type) == "boolean" and .unread == 1' >/dev/null
done
f quiet alice 0 0 | jq -e '. == [0,0]' >/dev/null
f mail alice | jq -e 'has("quiet_window") and .quiet_window == null and .quiet == false' >/dev/null
f seen job1 alice 1 >/dev/null
f mail alice | jq -e '.unread==0' >/dev/null
f accept job1 alice 1 |jq -e '.state=="accepted"' >/dev/null
f submit job2 owner verify "Review tests" |jq -e '.state=="waiting"' >/dev/null
f started job1 alice 1 >"$root/a1" 2>"$root/e1" & one=$!
f started job1 alice 1 >"$root/a2" 2>"$root/e2" & two=$!
wins=0
if wait "$one"; then wins=$((wins+1)); fi
if wait "$two"; then wins=$((wins+1)); fi
[[ $wins == 1 ]] || fail
f heartbeat job1 alice 1 >/dev/null
f status | jq -e '[.waiting[].id]==["job2"]' >/dev/null || fail "running work waits for nobody: $(f status)"
f ask job1 alice 1 "Which scope?" >/dev/null
f status | jq -e '(.waiting|map({id,role,name}))==[{id:"job2",role:"worker",name:null},{id:"job1",role:"origin",name:"owner"}] and (.waiting|all(.for_ms>=0))' >/dev/null || fail "$(f status)"
f desk | grep -E '^  origin owner +[0-9]+ s +job1 +Review docs' >/dev/null || fail "$(f desk)"
reject f answer job1 stranger 1 "All"
f answer job1 owner 1 "Docs" >/dev/null
f result job1 alice 1 ok "Reviewed" "docs.md" --subject tree-1 >/dev/null
f result job1 alice 1 ok "Reviewed" "docs.md" --subject tree-1 | jq -e '.subject=="tree-1" and .review=="none"' >/dev/null
reject f result job1 alice 1 ok "Reviewed" "docs.md" --subject tree-2
reject f result job1 alice 1 ok "Reviewed" "docs.md"
reject f result job1 alice 1 ok "Changed" "docs.md"
f show job1 | jq -e '[.events[].kind]==["submitted","recorded","seen","accepted","started","question","answer","result","subject"]' >/dev/null
reject f verify job1 alice 1
reject "$bin" -S "$socket" flow other show job1
# Verification requires an independent enrolled pane. Exercise the real
# tmux-exported identity and keep the outside caller as a negative control.
reject f verify job1 supervisor 1
t new-window -d -t review: -n verifier /bin/sh -c '
    set -eu
    "$1" -S "$2" flow studio enroll supervisor check "$TMUX_PANE" >/dev/null
    # Not for another version than the one of the result, and not without saying which.
    if "$1" -S "$2" flow studio verify job1 supervisor 1 --subject tree-2; then touch "$3/wrong"; fi
    if "$1" -S "$2" flow studio verify job1 supervisor 1; then touch "$3/wrong"; fi
    "$1" -S "$2" flow studio verify job1 supervisor 1 --subject tree-1 >"$3/verified.json"
    touch "$3/verified.ready"
' verify "$bin" "$socket" "$root"
for i in {1..160}; do
    if [[ -f $root/verified.ready ]]; then break; fi
    sleep .05
done
jq -e '.state=="verified" and .subject=="tree-1" and .review=="subject"' "$root/verified.json" >/dev/null
[[ ! -e $root/wrong ]] || fail "a review for another version, or for none"
f desk | grep -E '^  job1 +verified ' >/dev/null || fail "$(f desk)"
# An older KOVAN writes back only the fields that it knows. The version is in the thread and stays.
journal="$root/state/kovan/flow-v1.json"
rewrite() { jq -c "$1" "$journal" >"$root/old.json" && cat "$root/old.json" >"$journal"; }
rewrite '.jobs |= map({project,id,origin,skill,title,worker,pin,attempt,previous,state,events:[.events[]|{seq,at_ms,kind,actor,to,body}],read,heartbeat_ms,outcome,evidence,summary})'
f show job1 | jq -e '.subject=="tree-1" and .review=="subject"' >/dev/null || fail "$(f show job1)"
# Its own review names no version, and neither does a journal from before. Nobody takes them for checked.
rewrite '(.jobs[]|select(.id=="job1").events[]|select(.kind=="verified")).body = ""'
f show job1 | jq -e '.subject=="tree-1" and .review=="no version given"' >/dev/null || fail "$(f show job1)"
rewrite '(.jobs[]|select(.id=="job1").events) |= [.[]|select(.kind!="subject")]'
f show job1 | jq -e '.state=="verified" and .subject==null and .review=="no version given"' >/dev/null
f desk | grep -E '^  job1 +reviewed ' >/dev/null || fail "$(f desk)"
f tick | jq -e '.jobs[1].state=="recorded"' >/dev/null
f cancel job2 owner 1 >/dev/null
echo 'PASS  capacity, scoped inbox, single start, conversation, result replay, review'
f retry job2 owner 1 job2b |jq -e '.attempt==2 and .previous=="job2"' >/dev/null
reject f seen job2b alice 1
reject f retry job2 owner 1 different
f decline job2b alice 2 >/dev/null
f pause alice >/dev/null
f submit paused owner verify Test |jq -e '.state=="waiting"' >/dev/null
f resume alice >/dev/null
reject f serve alice 1
f show paused |jq -e '.state=="waiting"' >/dev/null
t set-option -pt %0 @kovan-task occupied
f tick |jq -e '.jobs[-1].state=="waiting"' >/dev/null
t set-option -pu -t %0 @kovan-task
f tick |jq -e '.jobs[-1].state=="recorded"' >/dev/null
f cancel paused owner 1 >/dev/null
printf '[[machine]]\nname="test"\nsocket="%s"\n' "$socket" >"$root/hosts.toml"
via() { "$bin" flow --via "$root/hosts.toml" test demo "$@"; }
via enroll audit inventory %0 >/dev/null
via submit once lead inventory Inspect >/dev/null & first=$!
via submit once lead inventory Inspect >"$root/retry" & second=$!
wait "$first"
wait "$second"
via status | jq -e '.jobs|length==1' >/dev/null
reject via submit once lead inventory Different
"$bin" -S "$socket" flow demo serve audit 2 >"$root/workerA" & first=$!
"$bin" -S "$socket" flow demo serve audit 2 >"$root/workerB" & second=$!
wait "$first"
wait "$second"
via show once | jq -e '.outcome=="ok" and .state=="result" and ([.events[]|select(.kind=="started")]|length)==1' >/dev/null
via mail lead |jq -e '[.items[].event.kind]|map(select(.=="result"))|length==1' >/dev/null
via read once lead 6 >/dev/null
via mail lead | jq -e '.unread==0' >/dev/null
echo 'PASS  paused worker, retries, duplicate requests, competing workers and result acknowledgement'
export KOVAN_ACTIVITY_FILE="$root/activity.json"
stamp=$(date +%s)
printf '{"observed_at":%s,"socket":"%s","seats":[{"session":"review","window":"reader","jobs":1}]}\n' "$stamp" "$socket" >"$KOVAN_ACTIVITY_FILE"
t rename-window -t review: reader
"$bin" -S "$socket" -t review list |jq -e '.[0]|.pane_state=="idle" and .state=="working" and .work_mode=="background" and .job_count==1 and .activity_status=="fresh"' >/dev/null
"$bin" -S "$socket" -t review board --print |grep -F '[background]'
"$bin" -S "$socket" -t review wait %0 --until working --timeout-ms 3000 --json | jq -e '.matched' >/dev/null
"$bin" -S "$socket" -t review wait %0 --until background,waiting --timeout-ms 3000 --json | jq -e '.matched and .state=="background"' >/dev/null
f submit background owner verify Busy | jq -e '.state=="waiting"' >/dev/null
printf '{"observed_at":1,"socket":"%s","seats":[]}\n' "$socket" >"$KOVAN_ACTIVITY_FILE"
"$bin" -S "$socket" -t review wait %0 --until unknown --timeout-ms 3000 --json |jq -e '.state=="unknown" and .matched' >/dev/null
f tick |jq -e '.jobs[-1].state=="waiting" and (.workers[0].eligible|not)' >/dev/null
unset KOVAN_ACTIVITY_FILE
echo 'PASS  list, board, wait, activity expiry and dispatch agree'

t kill-session -t '=review'
trap - EXIT
f status |jq -e '.workers[0].stale and (.workers[0].eligible|not)' >/dev/null
f submit job3 owner verify Offline | jq -e '.state=="waiting"' >/dev/null
echo 'PASS  disconnected pane is stale and ineligible'
