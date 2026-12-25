#!/usr/bin/env bash
# tmux fills in a format for 100 ms, leaves the rest of it empty and says nothing. A list and a look take such an answer again,
# and nothing that does more than read is ever asked twice. The answers here are cut as a server that stood still cuts them.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
test_root kv-cut
dir=$root
export HOME="$dir" SHELL=/bin/sh TERM=xterm-256color XDG_STATE_HOME="$dir/state"
one="$dir/s"
core=$(cd "$(dirname "$bin")/.." && pwd)/core/tmux
[[ -x $core ]] || core=$(command -v tmux)
over() {
    if [[ -S $one ]]; then
        "$core" -S "$one" kill-session -t =busy 2>/dev/null || true
        "$core" -S "$one" kill-session -t =cut 2>/dev/null || true
    fi
    if [[ -f $dir/app/bin/kovan ]]; then : > "$dir/app/bin/kovan"; fi
}
trap over EXIT
"$core" -S "$one" -f /dev/null new-session -d -s cut -n plain -x 100 -y 30 /bin/cat

# Our own core in front of the real one. As long as "cuts" holds a number above 0 it takes the parts out of a format that tmux
# would have left empty. A word in "at" keeps the cuts for the requests that hold it.
mkdir -p "$dir/app/bin" "$dir/app/lib/kovan"
cp -p "$bin" "$dir/app/bin/kovan"
# A core that stands in front of the real one is asked only when questions go by a program (src/mux/wire.rs).
export KOVAN_ASK_BY_PROGRAM=1
cat > "$dir/app/lib/kovan/tmux" <<CORE
#!/usr/bin/env bash
printf '%s\n' "\$*" >> '$dir/requests'
left=\$(cat '$dir/cuts')
words=("\$@")
if (( left > 0 )) && [[ "\$*" == *"\$(cat '$dir/at')"* ]] && [[ "\$*" == *'#{?'* || " \$* " == *' source-file - '* ]]; then
    echo \$(( left - 1 )) > '$dir/cuts'
    for i in "\${!words[@]}"; do
        words[i]=\$(printf '%s' "\${words[i]}" | sed -E 's/#\{\?[^#{}]*,[^#{}]*,[^#{}]*\}//g')
        # A filter that is cut leaves out whom it should show.
        if (( i > 0 )) && [[ \${words[i-1]} == -f && \${words[i]} == *'#{'* ]]; then words[i]=; fi
    done
    # The own view asks on standard input, for a picture some times in a second.
    if [[ " \$* " == *' source-file - '* ]]; then
        ask=\$(cat)
        if [[ \$ask == *capture-pane* ]]; then
            # Twice in the condition, then twice in the words of the picture.
            if (( left < 3 )); then
                ask=\$(printf '%s' "\$ask" | sed -E 's/#\{\?(cursor_flag|alternate_on|pid),[^#{}]*\}//g')
            else
                ask=\$(printf '%s' "\$ask" | sed -E "s/'#\{==:[^']*'/''/; s/#\{\?pid,1,\}//")
            fi
            echo cut >> '$dir/looks'
        fi
        printf '%s\n' "\$ask" | '$core' "\${words[@]}"
        exit
    fi
fi
exec '$core' "\${words[@]}"
CORE
chmod +x "$dir/app/lib/kovan/tmux"
kovan="$dir/app/bin/kovan"
: > "$dir/at"
run() { : > "$dir/requests"; echo "$1" > "$dir/cuts"; shift; "$kovan" -S "$one" "$@"; }
asked() { wc -l < "$dir/requests" | tr -d ' '; }

run 0 -t cut list > "$dir/whole"
usual=$(asked)
[[ $(jq -r '.[0].name' "$dir/whole") != null ]] || fail "no pane in the list"
run 2 -t cut list > "$dir/again"
cmp -s <(jq -S 'del(.. | .captured_ms?, .age_ms?)' "$dir/whole") <(jq -S 'del(.. | .captured_ms?, .age_ms?)' "$dir/again") \
    || fail "a cut list was believed"
(( $(asked) == usual + 2 )) || fail "asked $(asked) times, $usual without a cut"
[[ $(cat "$dir/cuts") == 0 ]] || fail "nothing was cut"
echo 'PASS  a cut list is taken again'

run 0 snapshot > "$dir/whole"
run 2 snapshot > "$dir/again"
[[ $(jq -c '[.panes[].pin]' "$dir/whole") == "$(jq -c '[.panes[].pin]' "$dir/again")" ]] || fail "a cut snapshot was believed"
echo 'PASS  a cut snapshot is taken again'

# The view of one agent stands while four answers in a row are cut, and again four.
# A view of a quiet pane hardly looks, so this one has a program that writes.
"$core" -S "$one" new-session -d -s busy -x 100 -y 30 'while :; do date; sleep 0.1; done'
pane=$("$core" -S "$one" display-message -p -t =busy: '#{pane_id}')
run 0 snapshot > "$dir/busy"
pin=$(jq -r --argjson pane "${pane#%}" '.panes[] | select(.pin.pane == $pane).pin | "\(.server).\(.started).\(.session).\(.window).\(.pane).\(.pid)"' "$dir/busy")
: > "$dir/requests"; : > "$dir/looks"; echo 0 > "$dir/cuts"
python3 - "$kovan" "$one" "$pin" "$dir/cuts" "$dir/looks" <<'VIEW' || fail "the view ended by itself"
import os, pty, select, subprocess, sys, time
kovan, socket, pin, cuts, looks = sys.argv[1:]
master, slave = pty.openpty()
view = subprocess.Popen([kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window"], stdin=slave, stdout=slave,
                        stderr=subprocess.PIPE)
os.close(slave)
# Four seconds, and as long as it takes on a busy computer until eight looks were cut.
start = time.monotonic()
next_cut = start + 1
def enough():
    with open(looks) as file:
        return time.monotonic() > start + 4 and sum(1 for _ in file) >= 8
while not enough() and time.monotonic() < start + 40 and view.poll() is None:
    if select.select([master], [], [], 0.05)[0]:
        try:
            if not os.read(master, 65536):
                view.wait(5)
        except OSError:   # Linux says the end of the view so
            view.wait(5)
    if time.monotonic() > next_cut:
        next_cut += 1
        with open(cuts, "w") as file:
            file.write("4")
stands = view.poll() is None
if not stands:
    sys.exit(view.stderr.read().decode().strip())
view.terminate()
os.close(master)   # else its last picture could wait for a reader
view.wait(10)
VIEW
(( $(wc -l < "$dir/looks") >= 8 )) || fail "only $(wc -l < "$dir/looks") looks were cut"
"$core" -S "$one" kill-session -t =busy
echo 'PASS  a view stands when its looks are cut'

# A wait has a time of its own. Answers that are cut for a while, more of them than one question is asked for, do not end it.
plain=$("$core" -S "$one" display-message -p -t =cut: '#{pane_id}')
run 20 wait "$plain" --until unknown --timeout-ms 60000 > "$dir/out" 2> "$dir/err" || fail "the wait ended: $(cat "$dir/err")"
[[ $(cat "$dir/cuts") == 0 ]] || fail "$(cat "$dir/cuts") answers were not cut"
echo 'PASS  a wait goes on while answers are cut'

# One pane of several is looked at: a cut answer is not that it is gone, and the pane beside it is not in the answer.
for side in -db -d; do "$core" -S "$one" split-window "$side" -t "$plain" /bin/cat; done
echo list-panes > "$dir/at"
"$core" -S "$one" set-option -pt "$plain" @kovan-task 'a, b} #{pid} #{?x,y'
"$core" -S "$one" send-keys -t "$plain" -l 'only here'
# The program has to write it first.
for _ in {1..100}; do [[ $(run 0 -t cut preview "$plain" --json) != *'only here'* ]] || break; sleep 0.05; done
run 0 -t cut preview "$plain" --json > "$dir/whole"
grep -q 'only here' "$dir/whole" || fail "the preview: $(cat "$dir/whole")"
run 3 -t cut preview "$plain" --json > "$dir/again" 2> "$dir/err" || fail "the preview ended: $(cat "$dir/err")"
[[ $(cat "$dir/cuts") == 0 ]] || fail "$(cat "$dir/cuts") answers were not cut"
cmp -s "$dir/whole" "$dir/again" || fail "another preview: $(cat "$dir/again")"
run 3 -t cut wait "$plain" --until unknown --timeout-ms 5000 > "$dir/out" || fail "no wait beside another pane"
[[ $(cat "$dir/cuts") == 0 ]] || fail "$(cat "$dir/cuts") answers were not cut"
: > "$dir/at"
for ask in "preview %99 --json" "wait %99 --until unknown --timeout-ms 5000"; do
    read -ra words <<< "$ask"
    if run 0 -t cut "${words[@]}" > "$dir/out" 2> "$dir/err"; then fail "a pane that is not there: $ask"; fi
done
grep -q 'wait target is no longer available' "$dir/err" || fail "said: $(cat "$dir/err")"
echo 'PASS  a look at one pane of several is taken again, too'

# A mark is ours alone: nobody sees it.
if grep -q '~whole~' "$dir/whole" "$dir/again"; then fail "the mark is in an answer"; fi

# An answer that never comes to its end is no answer: it is refused in plain words, after eight questions and no more.
if run 99 -t cut list > "$dir/out" 2> "$dir/err"; then fail "a cut list was believed at last: $(cat "$dir/out")"; fi
# On a very busy computer the time is over before the eighth question.
grep -Eq 'tmux did not answer to its end|tmux client timed out' "$dir/err" || fail "said: $(cat "$dir/err")"
(( $(asked) <= 8 * usual )) || fail "asked $(asked) times, $usual without a cut"
echo 'PASS  it gives up after some tries, and says so'
