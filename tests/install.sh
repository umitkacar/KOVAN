#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s\n' "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-inst.XXXXXX")
export HOME="$root" SHELL=/bin/sh TMUX_TMPDIR="$root"
prefix="$root/with spaces"
bash scripts/install.sh "$bin" "$prefix"
expected=$("$bin" --version)
version=${expected#kovan }
version=${version%% *}
doc="$prefix/share/doc/kovan/$version"
for file in LICENSE NOTICE THIRD_PARTY.md vendor/tmux/COPYING licenses/*; do
    cmp "$file" "$doc/$file"
    [[ -r "$doc/$file" && ! -x "$doc/$file" ]] || fail "install.sh:17"
done
installed="$prefix/bin/kovan"
[[ $("$installed" --version) == "$expected" ]] || fail "install.sh:20"
socket="$root/i.sock"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=studio"; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s studio /bin/cat
"$installed" -S "$socket" -t studio list | jq -e 'length==1' >/dev/null
bash scripts/install.sh "$bin" "$prefix" >/dev/null
"$installed" -S "$socket" -t studio list | jq -e 'length==1' >/dev/null
mkdir -p "$root/occupied/bin"
echo 'unrelated' > "$root/occupied/bin/kovan"
if bash scripts/install.sh "$bin" "$root/occupied" >/dev/null 2>&1; then exit 1; fi
[[ $(cat "$root/occupied/bin/kovan") == unrelated ]] || fail "install.sh:30"
# A conflict in the notices must fail before either executable is installed.
conflict="$root/conflict/share/doc/kovan/$version"
mkdir -p "$conflict/licenses"
printf 'preserve' > "$conflict/licenses/tmux-COPYING"
if bash scripts/install.sh "$bin" "$root/conflict" >/dev/null 2>&1; then exit 1; fi
[[ $(cat "$conflict/licenses/tmux-COPYING") == preserve ]] || fail "install.sh:36"
[[ ! -e "$root/conflict/bin/kovan" && ! -e "$root/conflict/lib/kovan/tmux" && ! -e "$conflict/LICENSE" ]] || fail "install.sh:37"
# Existing documentation for an unrelated version must survive.
mkdir -p "$root/older/share/doc/kovan/previous"
echo keep > "$root/older/share/doc/kovan/previous/NOTICE"
bash scripts/install.sh "$bin" "$root/older" >/dev/null
cmp NOTICE "$root/older/share/doc/kovan/$version/NOTICE"
[[ $(cat "$root/older/share/doc/kovan/previous/NOTICE") == keep ]] || fail "install.sh:43"
echo 'PASS  user install, core, versioned notices, spaces, repeat install and conflict preservation'
