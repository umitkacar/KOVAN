#!/usr/bin/env bash
# The settings as a screen, by keys: out of Home and back, a yes, a held Enter, a file that changes behind it, a lock.
# A home and an /etc of its own come from two variables that only a debug build knows.
set -euo pipefail
# KOVAN takes no settings that others may write, and many accounts begin with 002.
umask 022
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; screen >&2 || true; exit 1; }
source "$(dirname "$0")/stand-in.sh"
unset TMUX TMUX_PANE KOVAN_LANGUAGE KOVAN_WORKTREES KOVAN_LINKS XDG_CONFIG_HOME
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
[[ $bin == /* ]] || bin="$PWD/$bin"
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 50 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-scr.XXXXXX")
root=$(cd "$root" && pwd -P)
mkdir -p "$root/home" "$root/etc/kovan"
export KOVAN_TEST_HOME="$root/home" KOVAN_TEST_ETC="$root/etc" LC_ALL=C.UTF-8 SHELL=/bin/sh TMUX_TMPDIR="$root" XDG_STATE_HOME="$root" XDG_RUNTIME_DIR="$root"
file="$root/home/.config/kovan/settings.toml"
sock="$root/s"
trap 'if [[ -S $sock ]]; then for s in en tr alone; do tmux -S "$sock" kill-session -t "=$s" 2>/dev/null || true; done; fi' EXIT
if [[ $("$bin" settings --json | jq -r .path) != "$file" ]]; then echo "SKIP  a release build has no home for tests"; exit 0; fi

at=en
screen() { tmux -S "$sock" capture-pane -p -t "=$at:"; }
press() { tmux -S "$sock" send-keys -t "=$at:" "$@"; }
sees() { # WORDS: wait until they stand on the screen
    for _ in $(seq 200); do
        if screen | grep -qF -- "$1"; then return 0; fi
        sleep 0.05
    done
    fail "never seen: $1"
}
gone() {
    for _ in $(seq 200); do
        if ! screen | grep -qF -- "$1"; then return 0; fi
        sleep 0.05
    done
    fail "still there: $1"
}
says() { # WORKTREES LINKS
    local got
    got=$("$bin" settings --json | jq -r '[.switches[].state] | join(" ")')
    [[ $got == "$1 $2" ]] || fail "expected '$1 $2', got '$got'"
}
open() { # LANGUAGE COLUMNS ROWS
    at=$1
    tmux -S "$sock" -f /dev/null new-session -d -s "$1" -x "$2" -y "$3" "env -u TMUX -u TMUX_PANE KOVAN_LANGUAGE=$1 '$bin'; exec cat"
}

open en 80 24
sees 'No local sessions yet'
press '?'
sees 'Settings'
press x
sees 'No local sessions yet'
press ,
sees 'Worktrees'
sees '● Forbidden   ○ Use'
[[ ! -e $root/home/.config ]] || fail "a look has written something"
echo 'PASS  Home opens it, and a look writes nothing'

press Escape
sees 'No local sessions yet'
# A paste that comes while Home stands there has no marks: these are three keys at once.
press , Enter y
sees 'Worktrees'
sleep 0.8
if screen | grep -qF 'allow it?'; then fail "what came behind the comma has reached a switch"; fi
for words in 'Hi, yes please' $'a,\nyes' $'Tamam, evet\ny'; do
    press Escape
    sees 'No local sessions yet'
    tmux -S "$sock" set-buffer -- "$words"
    tmux -S "$sock" paste-buffer -p -t '=en:'
    sees 'Worktrees'
    sleep 0.8
    [[ ! -e $file ]] || fail "a sentence has said yes: $words"
done
# The same inside the settings: the yes comes in one go with the Enter that asks.
press x
press Enter y
sees 'Worktrees: allow it?'
sleep 0.5
[[ ! -e $file ]] || fail "a yes from before the question has counted"
says forbidden forbidden
press n
gone 'allow it?'
echo 'PASS  what was typed before the question is no answer'

press Enter
sees 'Worktrees: allow it?'
press n
gone 'allow it?'
# A held Enter is many of them, and none of them may be a yes.
for _ in $(seq 25); do press Enter; done
sleep 0.5
[[ ! -e $file ]] || fail "Enter has answered its own question"
says forbidden forbidden
press n
gone 'allow it?'
press Enter
sees 'Worktrees: allow it?'
press y
sees '○ Forbidden   ● Use'
says use forbidden
press y Enter
sees '● Forbidden   ○ Use'
gone '● Use'
says forbidden forbidden
echo 'PASS  a yes allows, one key forbids, and a held Enter does neither'

press Down Enter
sees 'Links to heavy folders: allow it?'
printf '# mine\nworktrees = "use"\nlater = 1\n' > "$file"
sees 'the file has changed since it was read'
press y
says use forbidden
sees 'does not know these keys'
press Enter
sees 'Links to heavy folders: allow it?'
press y
gone 'allow it?'
says use use
grep -q '^# mine$' "$file" && grep -q '^later = 1$' "$file" || fail "$(cat "$file")"
echo 'PASS  a question falls when the file has changed, and notes stay'

printf 'worktrees = "forbidden"\n' > "$root/etc/kovan/settings.toml"
sees 'held by the owner of this computer'
says forbidden use
sees 'No effect while worktrees are forbidden.'
press Up Enter
sleep 0.3
if screen | grep -qF 'allow it?'; then fail "it asks although the owner holds it"; fi
press y
says forbidden use
echo 'PASS  the lock of the owner comes at once and does not move'

# The window gets small and large again while KOVAN does not look. The terminal has cut the picture meanwhile.
kid=$(pgrep -P "$(tmux -S "$sock" display-message -p -t '=en:' '#{pane_pid}')")
kill -STOP "$kid"
tmux -S "$sock" resize-window -t '=en:' -x 40 -y 9
sleep 0.6
tmux -S "$sock" resize-window -t '=en:' -x 80 -y 24
sleep 0.6
kill -CONT "$kid"
sees 'An agent that types git itself is not held back.'
sees 'Esc Back'
echo 'PASS  the picture is whole again after a change of size'

press Escape
sees 'No local sessions yet'
press q
for _ in $(seq 100); do
    if [[ $(tmux -S "$sock" display-message -p -t '=en:' '#{pane_current_command}') == cat ]]; then break; fi
    sleep 0.05
done
[[ $(tmux -S "$sock" display-message -p -t '=en:' '#{pane_current_command}') == cat ]] || fail "q does not end Home"

# The smallest window that Home takes, in Turkish.
open tr 40 9
sees 'Henüz yerel oturum yok'
press ,
sees 'Ayarlar'
sees 'Esc Geri'
sees '● Kullan'
press Down Enter
gone '● Kullan'
says forbidden forbidden
press Enter
# The question stands whole, over more than one line.
sees 'verilsin mi? e: evet'
sees 'hayır'
press e
gone 'verilsin mi?'
says forbidden use
"$bin" settings --json | jq -e '.switches[1].held_by == "person"' > /dev/null || fail "the Turkish yes was not taken"
press Escape
sees 'Henüz yerel oturum yok'
press q
echo 'PASS  the same in Turkish in the smallest window'

# The screen alone, for a window that has a terminal for it: no Home before it and none behind it.
printf 'worktrees = "forbidden"\n' > "$file"
at=alone
tmux -S "$sock" new-session -d -s alone -x 80 -y 24 "env -u TMUX -u TMUX_PANE KOVAN_LANGUAGE=en '$bin' settings --screen; echo \"it ended with \$?\"; exec cat"
sees '● Forbidden   ○ Use'
press Enter
sees 'held by the owner of this computer'
if screen | grep -qF 'No local sessions yet'; then fail "Home stands behind it"; fi
press Escape
sees 'it ended with 0'
if "$bin" settings --screen < /dev/null > /dev/null 2> "$root/why"; then fail "a screen without a terminal"; fi
grep -qF 'requires a terminal' "$root/why" || fail "$(cat "$root/why")"
echo 'PASS  the screen alone, and none without a terminal'
