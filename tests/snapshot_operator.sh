#!/usr/bin/env bash
# kovan snapshot --operator: an installed grant decides which sessions are in the document.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
dir=$(mktemp -d "${TMPDIR:-/tmp}/kv-snapop.XXXXXX")
export HOME="$dir" SHELL=/bin/sh
socket="$dir/s" other="$dir/o"
trap 'for s in "$socket" "$other"; do if [[ -S $s ]]; then for n in open closed; do tmux -S "$s" kill-session -t "=$n" 2>/dev/null || true; done; fi; done' EXIT
# A grant belongs to an installation, so the program needs one of its own.
built=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
bin="$dir/end/bin/kovan" grant="$dir/end/lib/kovan/machine-operator.toml"
mkdir -p "$dir/end/bin" "$dir/end/lib/kovan"
cp "$built" "$bin"
cp "$(dirname "$built")/../core/tmux" "$dir/end/lib/kovan/tmux"

tmux -S "$socket" -f /dev/null new-session -d -s open -n work -x 100 -y 30 /bin/cat
tmux -S "$socket" new-session -d -s closed -n planted-window -x 100 -y 30 /bin/cat
tmux -S "$socket" set-option -pt '=closed:' @kovan-name planted-name
tmux -S "$other" -f /dev/null new-session -d -s open -n work -x 100 -y 30 /bin/cat
# One client in each session. A control client needs no terminal, only an input that stays open.
mkfifo "$dir/hold"
exec 9<>"$dir/hold"
for s in open closed; do tmux -S "$socket" -C attach-session -t "=$s" <&9 >/dev/null 2>&1 9>&- & done
for _ in {1..100}; do
    [[ $(tmux -S "$socket" list-clients | wc -l) -eq 2 ]] && break
    sleep 0.05
done

# refuse WHY: exit 1, a reason, and not one byte of a document
refuse() {
    local rc=0
    "$bin" -S "$socket" snapshot --operator --names --clients > "$dir/out" 2> "$dir/err" || rc=$?
    [[ $rc -eq 1 && ! -s $dir/out && -s $dir/err ]] || fail "$1: exit $rc, $(cat "$dir/out" "$dir/err")"
}
allow() {
    printf 'socket="%s"\nkeyboard=%s\nsessions=["%s"]\n' "$1" "$2" "$3" > "$grant"
    chmod 600 "$grant"
}
refuse "no grant"
grep -qF "no grant file at $grant; each installation has its own" "$dir/err" || fail "which file: $(cat "$dir/err")"
allow "$socket" true open
chmod 644 "$grant"
refuse "a grant that others can read"
allow "$other" true open
refuse "a grant for another server with a session of the same name"
printf 'socket=' > "$grant"
refuse "a broken grant"
allow "$socket" true ''
refuse "an empty session name"

# The whole server without the option, and nothing says that something is missing.
allow "$socket" true open
"$bin" -S "$socket" snapshot --names --clients > "$dir/all.json"
jq -e '(.panes|length)==2 and (.clients|length)==2 and (has("limited")|not)' "$dir/all.json" >/dev/null || fail "$(cat "$dir/all.json")"
read -r pid client < <(jq -r '(.panes[]|select(.session=="closed").pin) as $p | "\($p.pid) \(.clients[]|select(.pin==$p).client_pid)"' "$dir/all.json")

# With it only the granted session is there. A grant without a keyboard shows the same.
for keyboard in true false; do
    allow "$socket" $keyboard open
    "$bin" -S "$socket" snapshot --operator --names --clients --json > "$dir/some.json"
    jq -e '.version==1 and .limited==true and .skipped==0 and (.panes|length)==1 and .panes[0].session=="open"
        and (.clients|length)==1 and .clients[0].pin==.panes[0].pin' "$dir/some.json" >/dev/null || fail "$(cat "$dir/some.json")"
    if grep -qE "planted|closed" "$dir/some.json"; then fail "a name of the other session"; fi
    jq -e --argjson pid "$pid" --argjson client "$client" '[..|numbers]|all(.!=$pid and .!=$client)' "$dir/some.json" >/dev/null || fail "a number of the other session"
done

# A window that both sessions show belongs to the answer only as the granted one.
tmux -S "$socket" link-window -s '=closed:planted-window' -t '=open:'
"$bin" -S "$socket" snapshot --operator --clients > "$dir/some.json"
jq -e '(.panes|length)==2 and ([.panes[].pin.session]|unique|length)==1 and (.clients|length)==1' "$dir/some.json" >/dev/null || fail "$(cat "$dir/some.json")"

# The grant counts at the moment of the call, also after a session got another name.
tmux -S "$socket" rename-session -t '=open' closed2
"$bin" -S "$socket" snapshot --operator --clients | jq -e '.limited==true and .panes==[] and .clients==[] and .skipped==0' >/dev/null || fail "a renamed session"
tmux -S "$socket" rename-session -t '=closed2' open

# A reader that stays reads the grant anew for each answer: another session, no keyboard, and then no grant at all.
mkfifo "$dir/ask"
allow "$socket" true open
"$bin" -S "$socket" snapshot --operator --names --follow < "$dir/ask" > "$dir/stays" 2> "$dir/err" 8>&- 9>&- &
stays=$!
exec 8> "$dir/ask"
hears() { # NUMBER: asks, and waits for that answer
    echo "now $1" >&8
    for _ in {1..100}; do [[ $(wc -l < "$dir/stays") -ge $1 ]] && return 0; sleep 0.05; done
    fail "no answer to $1: $(cat "$dir/err")"
}
hears 1
allow "$socket" false closed
hears 2
[[ $(jq -cs 'map([.limited, (.panes|map(.session)|unique)])' "$dir/stays") == '[[true,["open"]],[true,["closed"]]]' ]] || fail "$(cat "$dir/stays")"
mv "$grant" "$grant.taken"
echo "now 3" >&8
rc=0; wait "$stays" || rc=$?
exec 8>&-
[[ $rc -eq 1 && $(wc -l < "$dir/stays") -eq 2 ]] && grep -qF "no grant file" "$dir/err" || fail "an answer behind the grant: rc $rc, $(cat "$dir/stays" "$dir/err")"
mv "$grant.taken" "$grant"
allow "$socket" true open

# It also counts at the end of the pass: here the name changes just before the second look at the panes.
# A core that stands in front of the real one is asked only when questions go by a program (src/mux/wire.rs).
export KOVAN_ASK_BY_PROGRAM=1
mv "$dir/end/lib/kovan/tmux" "$dir/end/lib/kovan/real"
cat > "$dir/end/lib/kovan/tmux" <<EOF
#!/bin/sh
real="$dir/end/lib/kovan/real"
case " \$* " in *" list-panes "*)
    if [ -e "$dir/looked" ]; then "\$real" -S "$socket" rename-session -t "=open" elsewhere; fi
    : > "$dir/looked" ;;
esac
exec "\$real" "\$@"
EOF
chmod 755 "$dir/end/lib/kovan/tmux"
"$bin" -S "$socket" snapshot --operator --names --clients > "$dir/some.json"
[[ $(tmux -S "$socket" list-sessions -F '#{session_name}' | sort | xargs) == "closed elsewhere" ]] || fail "the name did not change"
jq -e '.limited==true and .panes==[] and .clients==[]' "$dir/some.json" >/dev/null || fail "$(cat "$dir/some.json")"
tmux -S "$socket" rename-session -t '=elsewhere' open

# And at every other look. A pass has six: sessions, clients, panes, panes, clients, sessions. The session
# that is not granted takes the granted name after one of them and gives it back after a later one.
cat > "$dir/end/lib/kovan/tmux" <<EOF
#!/bin/sh
real="$dir/end/lib/kovan/real"
"\$real" "\$@"
rc=\$?
[ -n "\$COUNT_LOOKS" ] || exit \$rc
case " \$* " in *" list-panes "*|*" list-clients "*|*" list-sessions "*)
    n=\$((\$(cat "$dir/n") + 1)); echo \$n > "$dir/n"
    [ \$n != "\$NAME_FROM" ] || "\$real" -S "$socket" rename-session -t "\$SESSION" open
    [ \$n != "\$NAME_TO" ] || "\$real" -S "$socket" rename-session -t "\$SESSION" closed ;;
esac
exit \$rc
EOF
look() {   # look FROM TO
    echo 0 > "$dir/n"
    COUNT_LOOKS=1 NAME_FROM=$1 NAME_TO=$2 "$bin" -S "$socket" snapshot --operator --names --clients --views > "$dir/some.json"
}
SESSION=$(tmux -S "$socket" display-message -p -t '=closed:' '#{session_id}')
export SESSION
# It also has a view of its own, which needs no client in that session.
export XDG_STATE_HOME="$dir/state"
pin=$(tmux -S "$socket" display-message -p -t '=closed:planted-window' '#{pid}.#{start_time}.#{session_id}.#{window_id}.#{pane_id}.#{pane_pid}' | tr -d '@$%')
tmux -S "$other" new-session -d -s closed -x 100 -y 30 /usr/bin/env -u TMUX -u TMUX_PANE XDG_STATE_HOME="$XDG_STATE_HOME" \
    "$bin" -S "$socket" machine-join "$pin" --interactive --own-window --view 0123456789abcdef0123456789abcdef
views=0
if [[ $(uname) == Linux || $(uname) == Darwin ]]; then
    for _ in {1..100}; do
        views=$("$bin" -S "$socket" snapshot --views | jq '.views|length')
        [[ $views -eq 1 ]] && break
        sleep 0.05
    done
    [[ $views -eq 1 ]] || fail "the view did not register"
fi
look 0 0
[[ $(cat "$dir/n") == 6 ]] || fail "the pass has $(cat "$dir/n") looks, not 6"
jq -e '(.clients|length)==1 and .panes[0].session=="open"' "$dir/some.json" >/dev/null || fail "$(cat "$dir/some.json")"
tmux -S "$socket" rename-session -t '=open' held
for from in 0 1 2 3 4 5; do
    for to in 1 2 3 4 5 never; do
        [[ $to == never || $to -gt $from ]] || continue
        [[ $from$to != 0never ]] || continue
        [[ $from != 0 ]] || tmux -S "$socket" rename-session -t "$SESSION" open
        look $from $to
        jq -e '.limited==true and .panes==[] and .clients==[] and (.views // [])==[]' "$dir/some.json" >/dev/null || fail "name after look $from, until look $to: $(cat "$dir/some.json")"
        tmux -S "$socket" rename-session -t "$SESSION" closed
    done
done
# The other way round: granted at the beginning and at the end, and another name in between. A member rests on
# its own looks: the clients on 2 and 5, the panes on 3 and 4.
for to in 1 2 3 4; do
    for from in 2 3 4 5; do
        [[ $from -gt $to ]] || continue
        tmux -S "$socket" rename-session -t "$SESSION" open
        look $from $to
        clients=1 panes=true
        if [[ $to -lt 2 || $from -ge 5 ]]; then clients=0; fi
        if [[ $to -lt 4 && $from -ge 3 ]]; then clients=0 panes=false; fi
        jq -e --argjson clients $clients --argjson panes $panes '.limited==true and (.clients|length)==$clients and ((.panes|length)>0)==$panes and ($panes or (.views // [])==[])' \
            "$dir/some.json" >/dev/null || fail "no name between look $to and look $((from + 1)): $(cat "$dir/some.json")"
    done
done
tmux -S "$socket" rename-session -t "$SESSION" closed
# With the name during the whole pass it is the granted one, and its view is there as well.
tmux -S "$socket" rename-session -t "$SESSION" open
look 0 never
jq -e --argjson views "$views" '(.panes|length)>=1 and (.clients|length)==1 and ((.views // [])|length)==$views' "$dir/some.json" >/dev/null || fail "$(cat "$dir/some.json")"
tmux -S "$socket" rename-session -t "$SESSION" closed
tmux -S "$socket" rename-session -t '=held' open
echo 'PASS  only granted sessions, no document without a grant, and no trace of the others'
