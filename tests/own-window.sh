#!/usr/bin/env bash
# Exercise the opt-in pinned terminal with real clients and independent receipts.
set -euo pipefail
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
# A view that a program opened leaves at once only where nothing says that its keys come from another terminal.
unset SSH_CONNECTION SSH_TTY STY ZELLIJ
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
fail() { echo "own-window: $*" >&2; exit 1; }
source "$(dirname "$0")/test-root.sh"
test_root kv-own
export HOME="$root" TERM=xterm-256color SHELL=/bin/sh XDG_STATE_HOME="$root/state"
socket_dir=$(mktemp -d "$root/run.XXXXXX")
s="$socket_dir/source"
v="$socket_dir/views"
cleanup() {
    if [[ -n ${stopped:-} ]] && [[ $(ps -o ppid= -p "$stopped" | tr -d ' ') == "$parent" ]]; then
        kill -CONT "$stopped" 2>/dev/null || true
    fi
    for name in one two three four shared operator replaced client; do
        tmux -S "$v" kill-session -t "=$name" 2>/dev/null || true
    done
    tmux -S "$s" kill-session -t '=beside' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=prompt' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=wide' 2>/dev/null || true
    for name in "${ways[@]:-}"; do
        tmux -S "$s" kill-session -t "=way-$name" 2>/dev/null || true
    done
    for name in m1 m2 m3; do
        tmux -S "$socket_dir/$name" kill-session -t '=middle' 2>/dev/null || true
    done
    tmux -S "$s" kill-session -t '=short' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=alone' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=unseen' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=studio' 2>/dev/null || true
    tmux -S "$s" kill-session -t '=renamed' 2>/dev/null || true
}
trap cleanup EXIT
trap 'echo "own-window line $LINENO" >&2' ERR
seen() {
    for _ in {1..100}; do
        if tmux -S "$v" capture-pane -p -t "=$1:" 2>/dev/null | grep -F "$2" >/dev/null; then return 0; fi
        sleep .05
    done
    tmux -S "$v" capture-pane -p -t "=$1:" >&2 || true
    fail "view $1 did not show $2"
}
# The terminal echoes input before cat necessarily reads the line. Wait
# for the complete receipt without sending the input a second time.
received() {
    for _ in {1..100}; do
        if printf '%s\n' "$2" | cmp -s - "$root/$1"; then return 0; fi
        sleep .05
    done
    fail "wrong receipt for $1"
}
# The code that the view asks for when it cannot prove that nothing is on its way. It counts after a rest.
asked() {
    tmux -S "$v" capture-pane -p -t "=$1:" 2>/dev/null | sed -n 's/.*Type \([0-9]\{4\}\) to leave.*/\1/p'
}
code() {
    for _ in {1..100}; do
        if [[ -n $(asked "$1") ]]; then
            sleep .7
            tmux -S "$v" send-keys -t "=$1:" "$(asked "$1")"
            return 0
        fi
        sleep .05
    done
    fail "view $1 did not ask for a code"
}
# The view has ended. Behind text without paste marks it asks first.
gone() {
    local typed=
    for _ in {1..200}; do
        if ! tmux -S "$v" has-session -t "=$1" 2>/dev/null; then return 0; fi
        if [[ -z $typed && -n $(asked "$1") ]]; then
            typed=1
            sleep .7
            tmux -S "$v" send-keys -t "=$1:" "$(asked "$1")" 2>/dev/null || true
        fi
        sleep .05
    done
    fail "view $1 is still running"
}
pin() {
    tmux -S "$s" display-message -p -t "$1" '#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}' | tr -d '@$%'
}
tmux -S "$s" -f /dev/null new-session -d -s studio -n first -x 100 -y 30 -c "$root" 'echo FIRST; exec cat > first'
tmux -S "$s" new-window -d -t studio:1 -n second -c "$root" 'echo SECOND; exec cat > second'
first=$(pin %0)
second=$(pin %1)
tmux -S "$v" -f /dev/null new-session -d -s shared -x 100 -y 30 /usr/bin/env -u TMUX -u TMUX_PANE tmux -S "$s" attach-session -t studio
seen shared FIRST
# Let the shared client size both windows (including its status row)
# before any independent view starts.
tmux -S "$s" select-window -t studio:1
seen shared SECOND
tmux -S "$s" select-window -t studio:0
seen shared FIRST
sizes() { tmux -S "$s" list-windows -t studio -F '#{window_id} #{window_width} #{window_height}'; }
before=$(sizes)
# tmux continues a stopped direct child. Keep the view one level below
# the pane shell so the later split can be tested with pending input.
start_one() {
    tmux -S "$v" new-session -d -s one -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE /bin/bash -c \
        '"$1" -S "$2" machine-join "$3" --interactive --own-window </dev/tty & echo $! > "$4/reader-$$"; wait "$!"' \
        view "$bin" "$s" "$first" "$socket_dir"
    seen one "${1:-FIRST}"
}
pause_one() {
    parent=$(tmux -S "$v" display-message -p -t '=one:' '#{pane_pid}')
    # The view can stand on the screen before the shell behind it has written this file.
    for _ in {1..250}; do [[ -s $socket_dir/reader-$parent ]] && break; sleep 0.02; done
    reader=$(cat "$socket_dir/reader-$parent")
    actual=$(ps -o ppid= -p "$reader" | tr -d ' ')
    [[ $actual == "$parent" ]] || fail "view $reader parent $actual, expected $parent"
    stopped=$reader
    kill -STOP "$reader"
}
queue_and_resume() {
    tmux -S "$v" send-keys -t '=one:' lost Enter
    kill -CONT "$reader"
    stopped=
    gone one
    [[ $(cat "$root/first") == alpha ]] || fail "input after $1"
}
start_one
tmux -S "$v" new-session -d -s two -x 120 -y 36 /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$s" machine-join "$second" --interactive --own-window
seen two SECOND
seen shared FIRST
tmux -S "$s" select-window -t studio:1
seen shared SECOND
tmux -S "$v" send-keys -t '=one:' alpha Enter
tmux -S "$s" select-window -t studio:0
seen shared FIRST
tmux -S "$v" send-keys -t '=two:' beta Enter
seen one alpha
seen two beta
received first alpha
received second beta
tmux -S "$v" send-keys -t '=two:' -l 'İzmir; #{pane_id}'
tmux -S "$v" send-keys -t '=two:' Enter
seen two 'İzmir; #{pane_id}'
received second $'beta\nİzmir; #{pane_id}'
[[ $(sizes) == "$before" ]] || fail "view resized a source window: $before -> $(sizes)"
echo 'PASS  1,2,4 independent input, selection and size'
[[ $(tmux -S "$s" list-sessions -F '#{session_name}') == studio ]] || fail "extra session"
[[ $(tmux -S "$s" list-clients -F '#{client_width} #{client_height}') == '100 30' ]] || fail "extra or resized client"
"$bin" -S "$s" -t studio list | jq -e 'length==2' >/dev/null
"$bin" -S "$s" snapshot | jq -e '.panes|length==2' >/dev/null
"$bin" -S "$s" machine-inventory | jq -e '.panes|length==2' >/dev/null
"$bin" -S "$s" inbox --all --json | jq -e '.sessions | length==1' >/dev/null
"$bin" -S "$s" -t studio next
seen shared FIRST
echo 'PASS  7 no extra source session, window, pane or client'
# Queue input while the view is stopped so it cannot observe the split
# before the test sends the key. On resume it must fail closed.
pause_one
tmux -S "$s" split-window -h -t %0 -c "$root" 'echo NEIGHBOUR; exec cat > third'
seen shared NEIGHBOUR
queue_and_resume split
[[ ! -s $root/third ]] || fail "input reached neighbour after split"
if "$bin" -S "$s" machine-join "$first" --interactive --own-window 2>"$root/error"; then fail "split accepted"; else rc=$?; fi
[[ $rc == 1 ]] || fail "unexpected split refusal status"
grep -F 'single-pane' "$root/error"
echo 'PASS  3 refuse splits both before and during a view'
tmux -S "$s" kill-pane -t %2
# Exercise synchronization independently of the pane-count refusal.
reject_sync() {
    if "$bin" -S "$s" machine-join "$first" --interactive --own-window 2>"$root/error"; then
        fail "synchronized window accepted"
    else
        rc=$?
    fi
    [[ $rc == 1 ]] || fail "unexpected synchronization refusal status"
    grep -F 'synchronize-panes' "$root/error" || fail "wrong refusal: $(cat "$root/error")"
}
# An explicit pane override must not hide a synchronized window.
tmux -S "$s" set-option -p -t %0 synchronize-panes off
start_one
pause_one
tmux -S "$s" set-option -w -t studio:0 synchronize-panes on
queue_and_resume synchronization
reject_sync
tmux -S "$s" set-option -pu -t %0 synchronize-panes
reject_sync
tmux -S "$s" set-option -w -t studio:0 synchronize-panes off
# No keystroke should be needed to notice a synchronized window.
start_one
tmux -S "$s" set-option -w -t studio:0 synchronize-panes on
gone one
tmux -S "$s" set-option -w -t studio:0 synchronize-panes off
start_one
pause_one
tmux -S "$s" set-option -p -t %0 synchronize-panes on
queue_and_resume "pane synchronization"
reject_sync
tmux -S "$s" set-option -pu -t %0 synchronize-panes
echo 'PASS  10 reject synchronized windows and panes, including changes with queued input'
tmux -S "$s" kill-pane -t %1
code two
gone two
seen shared FIRST
if "$bin" -S "$s" machine-join "$second" --interactive --own-window 2>"$root/error"; then fail "dead pin"; fi
grep -F 'unavailable' "$root/error"
echo 'PASS  5,9 dead pin refused, removed pane ends its client'

# A stale process in a recycled pane must not inherit the view.
tmux -S "$v" new-session -d -s replaced /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$s" machine-join "$first" --interactive --own-window
seen replaced FIRST
tmux -S "$s" respawn-pane -k -t %0 -c "$root" 'echo FRESH; exec cat > fresh'
seen shared FRESH
gone replaced
[[ ! -s $root/fresh ]] || fail "typed into the replacement"
if "$bin" -S "$s" machine-join "$first" --interactive --own-window 2>"$root/error"; then fail "old process pin accepted"; else rc=$?; fi
[[ $rc == 1 ]] || fail "unexpected stale pin status"
grep -F 'unavailable' "$root/error"
first=$(pin %0)
echo 'PASS  5 process replacement ends the view and invalidates the pin'

refresh_pair "$bin" "$root/endpoint"
bash scripts/install.sh "$bin" "$root/endpoint" >/dev/null
endpoint="$root/endpoint/bin/kovan"
grant="$root/endpoint/lib/kovan/machine-operator.toml"
export KOVAN_ACTIVITY_FILE="$root/managed"
if "$bin" -S "$s" machine-join "$first" --interactive --own-window 2>"$root/error"; then fail "managed input"; fi
grep -F 'monitor only' "$root/error"
printf 'socket="%s"\nkeyboard=true\nsessions=["elsewhere"]\n' "$s" > "$grant"
chmod 600 "$grant"
if "$endpoint" -S "$s" machine-join "$first" --operator --own-window 2>"$root/error"; then fail "wrong session"; fi
grep -F 'not authorized' "$root/error"
printf 'socket="%s"\nkeyboard=true\nsessions=["studio"]\n' "$s" > "$grant"
tmux -S "$v" new-session -d -s operator /usr/bin/env -u TMUX -u TMUX_PANE KOVAN_ACTIVITY_FILE="$root/managed" "$endpoint" -S "$s" machine-join "$first" --operator --own-window
seen operator FRESH
tmux -S "$v" send-keys -t '=operator:' approved Enter
seen operator approved
received fresh approved
tmux -S "$s" rename-session -t '=studio' renamed
gone operator
tmux -S "$s" rename-session -t '=renamed' studio
unset KOVAN_ACTIVITY_FILE
echo 'PASS  8 managed refusal, original session grant and rename'

tmux -S "$v" new-session -d -s one /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$s" machine-join "$first" --interactive --own-window
seen one FRESH
pid=$(tmux -S "$v" display-message -p -t '=one:' '#{pane_pid}')
kill -KILL "$pid"
gone one
[[ $(tmux -S "$s" list-sessions -F '#{session_name}') == studio ]] || fail "left a session"
[[ $(tmux -S "$s" list-clients -F '#{client_width} #{client_height}') == '100 30' ]] || fail "left a client"
echo 'PASS  6 client killed without leaving source state'

tmux -S "$v" new-session -d -s one /usr/bin/env -u TMUX -u TMUX_PANE "$bin" -S "$s" machine-join "$first" --interactive --own-window
seen one FRESH
tmux -S "$v" send-keys -t '=one:' C-]
gone one
seen shared FRESH
echo 'PASS  6 normal detach leaves the shared terminal running'

# Queue input just before termination, with an inert reader as the caller.
for sig in TERM HUP INT QUIT; do
    tmux -S "$v" new-session -d -s one /usr/bin/env -u TMUX -u TMUX_PANE /bin/bash -c \
        'stty -g > "$4/before-$5"
         "$1" -S "$2" machine-join "$3" --interactive --own-window </dev/tty &
         echo $! > "$4/reader-$$"; wait "$!"
         stty -g > "$4/after-$5"
         if IFS= read -r -n 1 -t 1 byte; then echo leftover; else echo clear; fi > "$4/input-$5"' \
        view "$bin" "$s" "$first" "$socket_dir" "$sig"
    seen one FRESH
    pause_one
    printf 'probe-%03d\n' {1..390} | tmux -S "$v" load-buffer -
    tmux -S "$v" paste-buffer -d -t '=one:'
    kill -s "$sig" "$reader"
    kill -CONT "$reader"
    stopped=
    code one
    gone one
    [[ $(cat "$socket_dir/input-$sig") == clear ]] || fail "pending input after $sig"
    cmp "$socket_dir/before-$sig" "$socket_dir/after-$sig" || fail "raw mode after $sig"
    received fresh approved
    echo "PASS  13 $sig discarded pending input and restored terminal settings"
done

# The program exits after one line but remain-on-exit keeps the dead pane.
# An inert reader behind the view detects keys returned to the caller.
tmux -S "$s" set-option -w -t studio:0 remain-on-exit on
tmux -S "$s" respawn-pane -k -t %0 'echo ONELINE; IFS= read -r line'
seen shared ONELINE
first=$(pin %0)
tmux -S "$v" new-session -d -s one /usr/bin/env -u TMUX -u TMUX_PANE /bin/bash -c \
    '"$1" -S "$2" machine-join "$3" --interactive --own-window
     if IFS= read -r -n 1 -t 1 byte; then echo leftover; else echo clear; fi > "$4"' \
    view "$bin" "$s" "$first" "$socket_dir/input"
seen one ONELINE
printf 'probe-%03d\n' {1..800} | tmux -S "$v" load-buffer -
tmux -S "$v" paste-buffer -d -t '=one:'
code one
gone one
[[ $(tmux -S "$s" display-message -p -t %0 '#{pane_dead}') == 1 ]] || fail "expected retained dead pane"
[[ $(cat "$socket_dir/input") == clear ]] || fail "pending input returned to caller"
echo 'PASS  9 a retained dead pane also ends the view'

# A bracket-aware receiver must see a multiline paste as a single block,
# including when the bytes span multiple input batches.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
    'stty raw -echo; printf "PLAIN"; IFS= read -r line; printf "\033[?2004hPASTE"; exec cat > paste'
seen shared PLAIN
first=$(pin %0)
start_one PLAIN
[[ $(tmux -S "$v" display-message -pt '=one:' '#{bracket_paste_flag}') == 0 ]] || fail "early paste mode"
tmux -S "$v" send-keys -t '=one:' C-j
seen shared PASTE
seen one PASTE
[[ $(tmux -S "$v" display-message -pt '=one:' '#{bracket_paste_flag}') == 1 ]] || fail "missing paste mode"
printf 'part-%02d\n' {1..50} > "$socket_dir/prompt"
{ printf '\033[200~'; cat "$socket_dir/prompt"; printf '\033[201~'; } > "$socket_dir/expected"
tmux -S "$v" load-buffer "$socket_dir/prompt"
tmux -S "$v" paste-buffer -d -p -r -t '=one:'
for _ in {1..100}; do
    if cmp -s "$socket_dir/expected" "$socket_dir/paste"; then break; fi
    sleep .05
done
cmp "$socket_dir/expected" "$socket_dir/paste" || fail "missing bracketed paste boundary"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  12 multiline input arrived as one bracketed paste'

# The view shows the pane as the pane is: colours, line drawing, the cursor, and what the program
# asked of the keys and the mouse.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
    'stty raw -echo; printf "\033[31mRED\033[0m \033(0qx\033(B \033[1;44mBAR   \033[0m\033[?1h\033[?1000h\033[?1006h\033[3;7H"; exec cat > asked'
seen shared RED
first=$(pin %0)
start_one RED
state() { tmux -S "$v" display-message -pt '=one:' '#{cursor_x} #{cursor_y} #{cursor_flag} #{keypad_cursor_flag} #{mouse_standard_flag} #{mouse_sgr_flag}'; }
for _ in {1..100}; do
    if [[ $(state) == '6 2 1 1 1 1' ]]; then break; fi
    sleep .05
done
[[ $(state) == '6 2 1 1 1 1' ]] || fail "cursor and modes of the view: $(state)"
picture=$(tmux -S "$v" capture-pane -e -N -p -t '=one:' | head -n 1)
[[ $picture == *$'\033[31mRED\033['* && $picture == *' ─│ '* && $picture == *$'\033[44mBAR   \033['* ]] ||
    fail "picture of the view: $(printf %q "$picture")"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  14 colours, line drawing, cursor and modes'

# A prompt turns the paste mode off while it works and on again for the next line. Keys go on, at any speed.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
    'stty -echo -icanon; while printf "\033[?2004hREADY "; IFS= read -r line; do printf "\033[?2004l"; sleep .03; echo "$line" >> lines; done'
seen shared READY
first=$(pin %0)
start_one READY
for n in {1..12}; do
    for key in r o w "$n" Enter; do
        tmux -S "$v" send-keys -t '=one:' "$key"
        sleep .02
    done
done
printf 'row%s\n' {1..12} > "$socket_dir/rows"
for _ in {1..100}; do
    if cmp -s "$socket_dir/rows" "$socket_dir/lines"; then break; fi
    sleep .05
done
cmp "$socket_dir/rows" "$socket_dir/lines" || fail "lines typed into a prompt"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  15 typing goes on when a prompt changes the paste mode'

# What a receiver got, and nothing else. It is alive when it also gets the ! that comes last, from the source itself.
holds() {
    tmux -S "$s" send-keys -t %0 -l '!'
    for _ in {1..100}; do
        if cmp -s <(printf "$2") "$socket_dir/$1"; then return 0; fi
        sleep .05
    done
    fail "$3: $(od -c "$socket_dir/$1" | head -n 3)"
}

# The same change while a paste waits in the view: the paste must not arrive, a key must.
changes_mode() {
    : > "$socket_dir/$1"
    tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
        "stty raw -echo; printf '\\033[?2004hASK'; dd bs=1 count=1 of=/dev/null 2>/dev/null; printf '\\033[?2004lOFF'; exec cat > $1"
    seen shared ASK
    first=$(pin %0)
    start_one ASK
    pause_one
    tmux -S "$s" send-keys -t %0 x
    seen shared OFF
}
changes_mode late-paste
printf 'one\ntwo\n' | tmux -S "$v" load-buffer -
tmux -S "$v" paste-buffer -d -p -r -t '=one:'
kill -CONT "$reader"
stopped=
gone one
holds late-paste '!' "a paste arrived under another paste mode"
changes_mode late-key
tmux -S "$v" send-keys -t '=one:' k
kill -CONT "$reader"
stopped=
for _ in {1..100}; do
    if [[ $(cat "$socket_dir/late-key") == k ]]; then break; fi
    sleep .05
done
[[ $(cat "$socket_dir/late-key") == k ]] || fail "a key did not arrive under the new paste mode"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
# The bytes of a file with one space between two. od of macOS puts more there.
hexes() { od -An -tx1 "$1" | xargs; }
# `vi` changes the mode at each colon. The last letters and Enter come in one read, or even two lines. They arrive.
for typed in '71 0d' '61 0d 62'; do
    changes_mode late-typed
    # shellcheck disable=SC2086
    tmux -S "$v" send-keys -t '=one:' -H $typed
    kill -CONT "$reader"
    stopped=
    for _ in {1..100}; do
        if [[ $(hexes "$socket_dir/late-typed") == "$typed" ]]; then break; fi
        sleep .05
    done
    [[ $(hexes "$socket_dir/late-typed") == "$typed" ]] || fail "typed under another paste mode, and lost: $typed"
    tmux -S "$v" send-keys -t '=one:' C-]
    if [[ $typed == *62 ]]; then code one; fi
    gone one
done
# Where the program wants marks, a paste whose mark is cut in two arrives whole. Escape and an arrow arrive once each.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" 'stty raw -echo; printf "\033[?2004hASK"; exec cat > cut-good'
seen shared ASK
first=$(pin %0)
start_one ASK
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 32 30
sleep .2
tmux -S "$v" send-keys -t '=one:' -H 30 7e 6f 6e 65 0a 1b 5b 32 30 31 7e
sleep .1
tmux -S "$v" send-keys -t '=one:' -H 1b
sleep .2
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 41
printf '\033[200~one\n\033[201~\033\033[A' > "$socket_dir/expected"
for _ in {1..100}; do
    if cmp -s "$socket_dir/expected" "$socket_dir/cut-good"; then break; fi
    sleep .05
done
cmp "$socket_dir/expected" "$socket_dir/cut-good" || fail "a paste in two parts, Escape or an arrow"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  16 a waiting paste is refused under another paste mode, what was typed is not'

# Over a slow line our terminal hears of a new mode later than the view. What it sent until its answer was made under
# the old one. A program that begins to want marks must not get lines without them, and a program that leaves them must
# not get any part of a marked paste, wherever the mark is cut in two. The Escape key looks like the first part of one.
if command -v python3 >/dev/null; then
    slow() { # begins or leaves, what the terminal does, what has to arrive
        local before=l after=h
        if [[ $1 == leaves ]]; then before=h after=l; fi
        : > "$socket_dir/slow-$1-$2"
        tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
            "stty raw -echo; printf '\\033[?2004${before}ASK'; dd bs=1 count=1 of=/dev/null 2>/dev/null; printf '\\033[?2004${after}ON'; exec cat > slow-$1-$2"
        seen shared ASK
        first=$(pin %0)
        python3 -I "$(dirname "$0")/slow_terminal.py" "$bin" "$s" "$first" "$1" "$2"
        holds "slow-$1-$2" "$3!" "slow terminal, the program $1 marks, $2"
    }
    slow begins lines-before ''
    slow begins line-256 ''
    slow begins line-300 ''
    slow begins lines-after 'one\rtwo\r'
    for cut in 1 2 3 4 5; do slow leaves "cut-$cut" ''; done
    slow leaves escape '\033'
    slow begins hand 'q\r'
    slow leaves hand 'q\r'
    echo 'PASS  17 the answer of a slow terminal says under which paste mode its input was made'

    # The view ends in the middle of a large paste. A shell behind it would run the rest, line by line. Neither the next
    # program of the terminal nor a program that took the place in the pane may get a byte. Each way has its own session.
    here=$(cd "$(dirname "$0")" && pwd)
    ways=(key still lines signal gone mode display deaf between between-lines every slow-lines between-first-lines
        no-marks no-word first-lines opened-lines passed-lines last-lines)
    way() {
        local pane
        : > "$socket_dir/way-$1"
        pane=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s "way-$1" -x 72 -y 20 -c "$socket_dir" \
            "stty raw -echo; exec python3 -I '$here/way_out.py' program $1 way-$1")
        for _ in {1..100}; do
            if tmux -S "$s" capture-pane -p -t "$pane" | grep -q ASK; then break; fi
            sleep .05
        done
        sleep .3
        python3 -I "$here/way_out.py" "$bin" "$s" "$(pin "$pane")" "$1" "$socket_dir/way-$1"
    }
    running=()
    for how in "${ways[@]}"; do
        way "$how" > "$socket_dir/way-$how.log" 2>&1 &
        running+=($!)
    done
    failed=
    for n in "${!ways[@]}"; do
        wait "${running[$n]}" || failed+=" ${ways[$n]}"
        cat "$socket_dir/way-${ways[$n]}.log"
    done
    [[ -z $failed ]] || fail "the way out:$failed"
    echo "PASS  19 the rest of a paste goes to nobody when the view ends: ${ways[*]}"
else
    echo 'SKIP  17 python3 is missing'
fi

# A paste arrives as it is, also when it holds the bytes of a terminal's answer. Leaving the view in the middle of
# a paste closes it, or the program would take the next keys of anybody as text.
: > "$socket_dir/half"
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" 'stty raw -echo; printf "\033[?2004hASK"; exec cat > half'
seen shared ASK
first=$(pin %0)
start_one ASK
sleep .3
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 32 30 30 7e 61 1b 5b 30 6e 62 1b 5b 32 30 31 7e
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 32 30 30 7e 63
sleep .3
tmux -S "$v" send-keys -t '=one:' C-]
tmux -S "$v" send-keys -t '=one:' -H 64 1b 5b 32 30 31 7e
gone one
holds half '\033[200~a\033[0nb\033[201~\033[200~c\033[201~!' "a paste was changed or left open"
echo 'PASS  18 a paste arrives as it is, and is closed when the view is left in its middle'

# Typed by hand: where the program wants paste marks and the terminal has said that it makes them, the view leaves at once.
# Without marks one letter could be the first one of a paste, and it asks.
leaves() { # begins with marks or without, whether it has to ask
    tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" "stty raw -echo; printf '\\033[?2004$1ASK'; exec cat > typed"
    seen shared ASK
    first=$(pin %0)
    start_one ASK
    sleep .3
    for key in m a k e; do tmux -S "$v" send-keys -t '=one:' "$key"; done
    tmux -S "$v" send-keys -t '=one:' C-]
    if [[ $2 == asks ]]; then code one; fi
    for _ in {1..30}; do
        if [[ -n $(asked one) && $2 != asks ]]; then fail "a code after typing by hand"; fi
        if ! tmux -S "$v" has-session -t '=one' 2>/dev/null; then return 0; fi
        sleep .05
    done
    fail "view one is still running"
}
leaves h at-once
leaves l asks
echo 'PASS  23 typing by hand leaves at once where a paste would have marks, and asks where it would not'

# Shift and Page Up look back, for this view alone. The lines stand still while the pane writes on. Every other key only
# comes back to the present: it could answer something that is not on the screen. A paste comes back and is sent whole.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
    'stty raw -echo; for n in $(seq 1 300); do printf "\033[32mline-%03d\033[0m\r\n" "$n"; done; printf ASK; : > seen-back; while c=$(dd bs=1 count=1 2>/dev/null); do printf "%s" "$c" >> seen-back; if [ "$c" = w ]; then for n in $(seq 301 340); do printf "line-%03d\r\n" "$n"; done; fi; done'
seen shared ASK
first=$(pin %0)
start_one ASK
top() { tmux -S "$v" capture-pane -p -t '=one:' | head -n 1; }
present=$(top)
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e 1b 5b 35 3b 32 7e
seen one 'lines back'
past=$(top)
[[ $past == line-* && $present == line-* && $((10#${past#line-})) -lt $((10#${present#line-} - 20)) ]] || fail "looking back: $present, then $past"
[[ $(tmux -S "$v" capture-pane -e -p -t '=one:' | head -n 1) == *$'\033[32m'* ]] || fail "the past has no colours"
[[ $(tmux -S "$s" display-message -pt %0 '#{pane_in_mode}') == 0 ]] || fail "looking back moved the pane of everybody"
tmux -S "$s" send-keys -t %0 w
for _ in {1..100}; do
    if tmux -S "$s" capture-pane -p -t %0 | grep -q line-340; then break; fi
    sleep .05
done
sleep .6
[[ $(top) == "$past" ]] || fail "the past moved while the pane wrote on: $past, then $(top)"
tmux -S "$v" send-keys -t '=one:' -H 1b
seen one line-340
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e
seen one 'lines back'
tmux -S "$v" send-keys -t '=one:' k
seen one line-340
tmux -S "$v" send-keys -t '=one:' k
# The wheel comes as reports that no key can make, three lines each. Down at the present it does nothing.
for up in 6 9; do
    tmux -S "$v" send-keys -t '=one:' -H 1b 5b 3c 36 34 3b 35 3b 35 4d
    if [[ $up == 6 ]]; then tmux -S "$v" send-keys -t '=one:' -H 1b 5b 3c 36 34 3b 35 3b 35 4d; fi
    seen one "$up lines back"
done
for _ in 1 2 3 4 5; do tmux -S "$v" send-keys -t '=one:' -H 1b 5b 3c 36 35 3b 35 3b 35 4d; done
seen one line-340
for key in Enter Space Right y 1; do
    tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e
    seen one 'lines back'
    tmux -S "$v" send-keys -t '=one:' "$key"
    seen one line-340
done
# Three arrows of a hand that a slow line delivers in one piece, and Enter behind: a menu has to see each of them. The
# wheel down in the same read is not typed. The same out of the past, with the key that comes back in the same read. Then a paste
# without marks out of the past, in one read with more than a hand types.
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 42 1b 5b 3c 36 35 3b 35 3b 35 4d 1b 5b 42 1b 5b 42
tmux -S "$v" send-keys -t '=one:' -H 0d
for _ in {1..100}; do
    if [[ $(cat "$socket_dir/seen-back") == *$'\r' ]]; then break; fi
    sleep .05
done
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e
seen one 'lines back'
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 36 3b 32 7e 1b 5b 42 1b 5b 42
tmux -S "$v" send-keys -t '=one:' Enter
seen one line-340
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e
seen one 'lines back'
tmux -S "$v" send-keys -t '=one:' -l "do not begin in the middle of this line"
got=$'wk\033[B\033[B\033[B\r\033[B\033[B\rdo not begin in the middle of this line'
for _ in {1..100}; do
    if [[ $(cat "$socket_dir/seen-back") == "$got" ]]; then break; fi
    sleep .05
done
[[ $(cat "$socket_dir/seen-back") == "$got" ]] || fail "what the program got: $(od -c "$socket_dir/seen-back" | head -n 3)"
tmux -S "$v" send-keys -t '=one:' C-]
gone one

# The program clears its history while somebody looks back, as Claude Code does, or takes the other screen, and shows a menu.
# Enter was meant for the text that was there. It only comes back, and the second one answers.
# The file is empty before the menu shows: on a slow computer the key that opened the menu was still in it and looked like an answer.
for how in '\033[2J\033[3J\033[H' '\033[?1049h\033[2J\033[H'; do
    tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" \
        "stty raw -echo; for n in \$(seq 1 120); do printf 'line-%03d\r\n' \$n; done; printf ASK; head -c 1 > /dev/null; : > away; printf '${how}MENU'; exec cat > away"
    seen shared ASK
    first=$(pin %0)
    start_one ASK
    tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e
    seen one 'lines back'
    tmux -S "$s" send-keys -t %0 w
    seen one MENU
    seen one 'lines back'
    tmux -S "$v" send-keys -t '=one:' Enter
    for _ in {1..100}; do
        if ! tmux -S "$v" capture-pane -p -t '=one:' | grep -F 'lines back' >/dev/null; then break; fi
        sleep .05
    done
    [[ ! -s $socket_dir/away ]] || fail "a key for the past answered: $(od -c "$socket_dir/away" | head -n 1)"
    tmux -S "$v" send-keys -t '=one:' Enter
    for _ in {1..100}; do
        if [[ -s $socket_dir/away ]]; then break; fi
        sleep .05
    done
    [[ $(od -An -c "$socket_dir/away" | tr -d ' \n') == '\r' ]] || fail "the second Enter did not arrive"
    tmux -S "$v" send-keys -t '=one:' C-]
    gone one
done

# At its limit tmux drops a tenth of the history at once. The lines that somebody looks at stay where they are.
tmux -S "$s" set-option -g history-limit 100
short=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s short -x 72 -y 20 -c "$socket_dir" \
    'stty raw -echo; for n in $(seq 1 125); do printf "line-%03d\r\n" "$n"; done; printf ASK; head -c 1; for n in $(seq 126 160); do printf "line-%03d\r\n" "$n"; done; printf DONE; exec cat')
for _ in {1..100}; do
    if tmux -S "$s" capture-pane -p -t "$short" | grep -q ASK; then break; fi
    sleep .05
done
first=$(pin "$short")
start_one ASK
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 35 3b 32 7e 1b 5b 35 3b 32 7e
seen one 'lines back'
past=$(top)
tmux -S "$s" send-keys -t "$short" w
for _ in {1..100}; do
    if tmux -S "$s" capture-pane -p -t "$short" | grep -q DONE; then break; fi
    sleep .05
done
sleep .6
[[ $past == line-* && $(top) == "$past" ]] || fail "the past moved at the limit of the history: $past, then $(top)"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
tmux -S "$s" kill-session -t '=short'
echo 'PASS  20 looking back moves this view alone, and a key goes back to the present'

# The pane and its shell survive, but a foreground job exits with input
# pending in the view. The returning shell reads inert data, never commands.
tmux -S "$s" respawn-pane -k -t %0 -c "$socket_dir" /bin/bash -c \
    'set -m; echo JOB; cat > job; echo BACK; while IFS= read -r data; do echo "$data" >>caller; done'
seen shared JOB
first=$(pin %0)
for _ in {1..100}; do
    if [[ $(tmux -S "$s" display-message -p -t %0 '#{pane_current_command}') == cat ]]; then break; fi
    sleep .05
done
"$bin" -S "$s" snapshot > "$socket_dir/before"
jq -e '.panes[0] | .process.pid > 0 and .process.pid != .pin.pid' "$socket_dir/before" >/dev/null
start_one JOB
pause_one
tmux -S "$s" send-keys -t %0 C-d
seen shared BACK
[[ $(pin %0) == "$first" ]] || fail "shell changed"
"$bin" -S "$s" snapshot > "$socket_dir/after"
jq -es '.[0].panes[0].process != .[1].panes[0].process and
    .[1].panes[0].process.pid == .[1].panes[0].pin.pid' "$socket_dir/before" "$socket_dir/after" >/dev/null
queue_and_resume "job change"
[[ ! -s $socket_dir/caller ]] || fail "input reached the returning shell"
echo 'PASS  11 same pane and shell, changed foreground job refused'

# KOVAN's own sidebar is no neighbour. It is made first and marked a moment later, and it comes and goes while somebody
# types. A real neighbour still ends the view.
home=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s beside -x 100 -y 24 -c "$socket_dir" 'echo BESIDE; exec cat > beside')
tmux -S "$v" new-session -d -s three -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$home")" --interactive --own-window
seen three BESIDE
for n in 1 2 3 4 5 6; do
    side=$(tmux -S "$s" split-window -h -d -P -F '#{pane_id}' -t "$home" -l 20 -c "$socket_dir" 'exec cat > aside')
    tmux -S "$v" send-keys -t '=three:' "$n"
    sleep .02
    tmux -S "$s" set-option -p -t "$side" @kovan-sidebar 1
    tmux -S "$v" send-keys -t '=three:' "$n"
    seen three "$n$n"
    tmux -S "$s" kill-pane -t "$side"
done
tmux -S "$v" send-keys -t '=three:' Enter
for _ in {1..100}; do
    if [[ $(cat "$socket_dir/beside") == 112233445566 ]]; then break; fi
    sleep .05
done
[[ $(cat "$socket_dir/beside") == 112233445566 ]] || fail "keys beside the sidebar: $(cat "$socket_dir/beside")"
[[ ! -s $socket_dir/aside ]] || fail "a key reached the sidebar"
tmux -S "$s" split-window -h -d -t "$home" 'exec cat'
gone three
echo 'PASS  21 a view goes on beside the own sidebar of KOVAN, and ends with a real neighbour'

# A view for a shell stays with its pane while programs come and go there. One on the other screen gets the arrow keys that a
# terminal makes of the wheel, and its cursor keeps its shape. The view ends with the shell. An agent has no such view: what is typed for it would reach the
# shell behind it. This shell knows three words and gives each program a job of its own, as an interactive one does.
shell=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s prompt -x 72 -y 20 -c "$socket_dir" /bin/bash -c \
    'set -m; while printf "READY "; IFS= read -r line; do case $line in program) cat > inner ;; screen) (stty raw -echo; printf "\033[?1049h\033[2J\033[6 qOTHER"; head -c 12 > wheel; printf "\033[0 q\033[?1049l"; stty sane) ;; leave) exit ;; *) echo "GOT $line" ;; esac; done')
if "$bin" -S "$s" machine-join "$(pin "$shell")" --interactive --follow-pane 2>"$root/error"; then
    fail "accepted --follow-pane without a view of its own"
fi
grep -F 'need --own-window' "$root/error"
"$bin" -S "$s" snapshot --views | jq -e '.own_view == ["--own-window", "--follow-pane", "--fit", "--sight", "--present", "--last"]' >/dev/null || fail "the flags for a view are not named"
word=0123456789abcdef0123456789abcdef
tmux -S "$v" new-session -d -s four -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$shell")" --interactive --own-window --follow-pane --view "$word"
tmux -S "$v" set-option -w -t '=four:' remain-on-exit on
seen four READY
named() { "$bin" -S "$s" snapshot --views | jq -e --argjson pane "${shell#%}" '[.views[] | select(.pin.pane == $pane)] | length == 1' >/dev/null; }
runs() { "$bin" -S "$s" snapshot | jq -r --argjson pane "${shell#%}" '.panes[] | select(.pin.pane == $pane) | .process.pid'; }
types() { tmux -S "$v" send-keys -t '=four:' "$@"; }
named || fail "the view of the shell is not listed"
before=$(runs)
types program Enter
for _ in {1..100}; do
    if [[ $(tmux -S "$s" display-message -p -t "$shell" '#{pane_current_command}') == cat ]]; then break; fi
    sleep .05
done
types 'for the program' Enter
[[ $(runs) != "$before" ]] || fail "the program in the shell has no job of its own"
named || fail "the view is not listed while a program runs in the shell"
types C-d
types back Enter
seen four 'GOT back'
[[ $(cat "$socket_dir/inner") == 'for the program' ]] || fail "the program in the shell got: $(cat "$socket_dir/inner")"
types screen Enter
seen four OTHER
for _ in {1..100}; do
    if [[ $(tmux -S "$v" display-message -p -t '=four:' '#{cursor_shape}') == bar ]]; then break; fi
    sleep .05
done
[[ $(tmux -S "$v" display-message -p -t '=four:' '#{cursor_shape}') == bar ]] || fail "the cursor has lost its shape"
types -H 1b 5b 42 1b 5b 42 1b 5b 42 1b 5b 42
# Until the shell reads again its terminal is raw, and an Enter that comes now ends no line.
for _ in {1..100}; do
    if [[ $(tmux -S "$v" capture-pane -p -t '=four:' | grep -v '^ *$' | tail -n 1) == READY ]]; then break; fi
    sleep .05
done
types again Enter
seen four 'GOT again'
[[ $(od -An -c "$socket_dir/wheel" | tr -d ' \n') == '033[B033[B033[B033[B' ]] || fail "the wheel on the other screen: $(od -c "$socket_dir/wheel")"
# With this option tmux moves a client to another session when its own ends, and a shared one is refused. The next key
# is there before the view can know that the shell has ended.
tmux -S "$s" set-option -t '=prompt:' detach-on-destroy off
if "$bin" -S "$s" machine-join "$(pin "$shell")" --interactive 2>"$root/error"; then fail "joined a session that would let go of the terminal"; fi
grep -F 'detach-on-destroy off' "$root/error"
[[ $(tmux -S "$s" show-options -v -t '=prompt:' detach-on-destroy) == off ]] || fail "the user's option was changed"
types leave Enter s t r a y Enter
# tmux adds a row about the dead pane and pushes the sentence up into the history.
said() { tmux -S "$v" capture-pane -p -S - -t '=four:' | grep -cF 'kovan: the program in this pane has ended' || true; }
for _ in {1..100}; do
    if [[ $(said) == 1 ]]; then break; fi
    sleep .05
done
[[ $(said) == 1 ]] || fail "the end of the shell was told as: $(tmux -S "$v" capture-pane -p -S - -t '=four:' | grep -F kovan:)"
tmux -S "$v" kill-session -t '=four'
while read -r pane; do
    if tmux -S "$s" capture-pane -p -t "$pane" | grep -q stray; then fail "a key went to another session"; fi
done < <(tmux -S "$s" list-panes -a -F '#{pane_id}')
echo 'PASS  24 a view for a shell stays with its pane and ends with the shell'
# A view that is narrower than the pane moves to the side with the cursor, and back.
wide=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s wide -x 140 -y 24 -c "$socket_dir" 'printf WIDE; exec cat > wide')
tmux -S "$v" new-session -d -s four -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$wide")" --interactive --own-window
seen four WIDE
tmux -S "$v" send-keys -t '=four:' -l "$(printf 'n%03d' {1..30})"
seen four n030
if tmux -S "$v" capture-pane -p -t '=four:' | grep -q WIDE; then fail "the view did not move to the side"; fi
[[ $(tmux -S "$v" display-message -p -t '=four:' '#{cursor_x}') == $((124 - 68)) ]] ||
    fail "the cursor stands in column $(tmux -S "$v" display-message -p -t '=four:' '#{cursor_x}')"
tmux -S "$v" send-keys -t '=four:' C-u
seen four WIDE
tmux -S "$v" send-keys -t '=four:' C-]
gone four
echo 'PASS  22 a narrow view follows the cursor to the side'
# With --fit the pane has the size of the view that is used, while no client of tmux looks at it. Nothing is left behind.
alone=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s alone -x 80 -y 24 -c "$socket_dir" 'printf ALONE; exec cat > alone')
fits() { tmux -S "$s" display-message -p -t "$alone" '#{pane_width}x#{pane_height}'; }
becomes() {
    for _ in {1..60}; do
        if [[ $(fits) == "$1" ]]; then return 0; fi
        sleep .05
    done
    fail "$2: the pane has $(fits) and not $1"
}
stays() {
    sleep 1.5
    [[ $(fits) == "$1" ]] || fail "$2: the pane has $(fits) and not $1"
}
fitted() {
    tmux -S "$v" new-session -d -s "$1" -x "$2" -y "$3" /usr/bin/env -u TMUX -u TMUX_PANE \
        "$bin" -S "$s" machine-join "$(pin "$alone")" --interactive --own-window "${@:4}"
    tmux -S "$v" set-option -t "=$1:" status off
    seen "$1" ALONE
}
fitted one 72 20
stays 80x24 'without --fit'
tmux -S "$v" kill-session -t '=one'
fitted one 72 20 --fit
becomes 72x20 'a view'
fitted two 96 28 --fit
becomes 96x28 'a second view'
stays 96x28 'two views'
tmux -S "$v" send-keys -t '=one:' a
becomes 72x20 'somebody types in the first view'
tmux -S "$v" resize-window -t '=one:' -x 66 -y 18
becomes 66x18 'the first view gets another size'
[[ -z $(tmux -S "$s" show-options -w -t "$alone") ]] || fail "an option is left: $(tmux -S "$s" show-options -w -t "$alone")"
# A client of tmux looks at it. Its size counts, and nobody else's.
tmux -S "$v" new-session -d -s client -x 100 -y 31 /usr/bin/env -u TMUX -u TMUX_PANE tmux -S "$s" attach-session -t '=alone'
becomes 100x30 'a client'
tmux -S "$v" send-keys -t '=one:' b
stays 100x30 'somebody types while a client looks'
tmux -S "$s" detach-client -s '=alone'
gone client
stays 100x30 'the client has gone'
tmux -S "$v" send-keys -t '=one:' c
becomes 66x18 'somebody types when the client has gone'
[[ $(tmux -S "$v" display-message -p -t '=one:' '#{pane_dead}') == 0 ]] || fail "the view has ended"
# Somebody gives the window a size while the view is there. It stays, and so does their option.
tmux -S "$s" resize-window -t "$alone" -x 100 -y 26
tmux -S "$v" send-keys -t '=one:' d
stays 100x26 'a size that somebody gives later'
[[ $(tmux -S "$s" show-options -wv -t "$alone" window-size) == manual ]] || fail "the size that somebody gave later was let go"
tmux -S "$s" set-option -wu -t "$alone" window-size
# A hook of the user that fails does not end the view.
tmux -S "$s" set-hook -g after-resize-window 'select-window -t nobody:9'
tmux -S "$v" send-keys -t '=one:' e
becomes 66x18 'with a hook that fails'
tmux -S "$v" send-keys -t '=one:' f
seen one ALONEabcdef
tmux -S "$s" set-hook -gu after-resize-window
for name in one two; do
    tmux -S "$v" send-keys -t "=$name:" C-]
    gone "$name"
done
# The sidebar of KOVAN stands beside it, as after `kovan start`. It keeps its width.
side=$(tmux -S "$s" split-window -bfhdP -l 26 -t "$alone" -F '#{pane_id}' 'exec cat')
tmux -S "$s" set-option -p -t "$side" @kovan-sidebar 1
fitted one 90 25 --fit
becomes 90x25 'a view beside the sidebar'
tmux -S "$v" resize-window -t '=one:' -x 50 -y 18
becomes 50x18 'a smaller view beside the sidebar'
[[ $(tmux -S "$s" display-message -p -t "$side" '#{pane_width}') == 26 ]] || fail "the sidebar has $(tmux -S "$s" display-message -p -t "$side" '#{pane_width}') columns"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
tmux -S "$s" kill-pane -t "$side"
# Somebody has given the window a size of its own.
tmux -S "$s" resize-window -t "$alone" -x 60 -y 15
fitted one 72 20 --fit
tmux -S "$v" send-keys -t '=one:' d
stays 60x15 'a size that somebody has chosen'
[[ $(tmux -S "$s" show-options -wv -t "$alone" window-size) == manual ]] || fail "the user's size was let go"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  25 a pane gets the size of the view that is used, while nobody else looks at it'
# With --sight the terminal around the view says whether somebody sees it. Nobody: one look in five seconds, and nothing of
# the words reaches the pane. Somebody again: at once. With --fit, and the pane has the size already: it rests all the same.
dark=$(tmux -S "$s" new-session -d -P -F '#{pane_id}' -s unseen -x 72 -y 20 -c "$socket_dir" 'stty raw -echo; printf ASK; exec cat > unseen')
tty=$(tmux -S "$s" display-message -p -t "$dark" '#{pane_tty}')
tmux -S "$v" new-session -d -s one -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$dark")" --interactive --own-window --fit --sight --last
seen one ASK
tmux -S "$v" pipe-pane -t '=one:' "cat > '$socket_dir/quiet'"
says() { tmux -S "$v" send-keys -t '=one:' -H 1b 5b "$1" 74; }
shows() { tmux -S "$v" capture-pane -p -t '=one:' | grep -F "$1" >/dev/null; }
says 32
sleep .3
printf 'DARK' > "$tty"
sleep 1.2
if shows DARK; then fail "a view that nobody sees looked at the pane"; fi
says 31
for _ in {1..20}; do
    if shows DARK; then break; fi
    sleep .05
done
shows DARK || fail "a view that is seen again shows the old picture"
# A window may forget the word. Who types is there: when something has changed meanwhile the first key shows it and does
# nothing else, because it could answer what was not on the screen. Otherwise it is for the program, as always.
says 32
sleep .3
printf 'MENU' > "$tty"
tmux -S "$v" send-keys -t '=one:' k
for _ in {1..20}; do
    if shows MENU; then break; fi
    sleep .05
done
shows MENU || fail "a key did not wake a view that nobody sees"
tmux -S "$v" send-keys -t '=one:' a
says 32
sleep .3
tmux -S "$v" send-keys -t '=one:' b
for _ in {1..20}; do
    if [[ $(cat "$socket_dir/unseen") == ab ]]; then break; fi
    sleep .05
done
[[ $(cat "$socket_dir/unseen") == ab ]] || fail "the pane got $(od -c "$socket_dir/unseen" | head -n 2)"
# The wish to stop does not wait for the next look.
says 32
sleep .3
view=$(tmux -S "$v" display-message -p -t '=one:' '#{pane_pid}')
kill -s TERM "$view"
for _ in {1..20}; do
    if ! kill -s 0 "$view" 2>/dev/null; then break; fi
    sleep .05
done
if kill -s 0 "$view" 2>/dev/null; then fail "a view that nobody sees goes on after TERM"; fi
gone one
# A terminal that is too small to work in asks for no size, and rests as well.
tmux -S "$v" new-session -d -s one -x 36 -y 9 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$dark")" --interactive --own-window --fit --sight --last
seen one MENU
says 32
sleep .3
printf 'THIN' > "$tty"
sleep 1
if shows THIN; then fail "a small view that nobody sees looked at the pane"; fi
says 31
seen one THIN
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  26 a view that nobody sees rests, and is there at once when it is seen again'
# With --present it says when the picture of now is there: once for each word, also when nothing has changed, and behind the
# picture. Without the flag it says nothing.
answers() { LC_ALL=C grep -a -o ']5682;present' "$socket_dir/$1" | wc -l | tr -d ' '; }
[[ $(answers quiet) == 0 ]] || fail "a view that nobody asked says when it shows the present"
tmux -S "$v" new-session -d -s one -x 72 -y 20 /usr/bin/env -u TMUX -u TMUX_PANE \
    "$bin" -S "$s" machine-join "$(pin "$dark")" --interactive --own-window --sight --present --last
seen one MENU
tmux -S "$v" pipe-pane -t '=one:' "cat > '$socket_dir/raw'"
answered() {
    for _ in {1..30}; do
        if [[ $(answers raw) == "$1" ]]; then return 0; fi
        sleep .05
    done
    fail "$(answers raw) answers and not $1"
}
for n in 1 2; do
    says 32
    sleep .1
    says 31
    answered "$n"
done
last() { LC_ALL=C grep -a -b -o "$1" "$socket_dir/raw" | tail -n 1 | cut -d: -f1; }
for n in 3 4; do
    says 32
    sleep .3
    printf 'NEWS%s' "$n" > "$tty"
    # Another size draws the old picture anew. That is no answer.
    if [[ $n == 4 ]]; then tmux -S "$v" resize-window -t '=one:' -x 60 -y 18; fi
    says 31
    answered "$n"
    (( $(last "NEWS$n") < $(last ']5682;present') )) || fail "the answer came before the picture"
done
# Two words in one write are two answers, and there are no others.
tmux -S "$v" send-keys -t '=one:' -H 1b 5b 31 74 1b 5b 31 74
answered 6
sleep .3
answered 6
if "$bin" -S "$s" machine-join "$(pin "$dark")" --interactive --own-window --present 2>"$socket_dir/needs"; then fail "--present alone"; fi
[[ $(cat "$socket_dir/needs") == 'kovan: --present needs --sight' ]] || fail "$(cat "$socket_dir/needs")"
tmux -S "$v" send-keys -t '=one:' C-]
gone one
echo 'PASS  27 a view says when the picture of now is there'
