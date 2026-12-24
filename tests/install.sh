#!/usr/bin/env bash
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE
bin=${KOVAN_BIN:-"$PWD/target/debug/kovan"}
source "$(dirname "$0")/test-root.sh"
test_root kv-inst
export HOME="$root" SHELL=/bin/sh TMUX_TMPDIR="$root"
prefix="$root/with spaces"
refresh_pair "$bin" "$prefix"
bash scripts/install.sh "$bin" "$prefix"
expected=$("$bin" --version)
version=${expected#kovan }
version=${version%% *}
doc="$prefix/share/doc/kovan/$version"
for file in LICENSE NOTICE THIRD_PARTY.md vendor/tmux/COPYING licenses/*; do
    cmp "$file" "$doc/$file"
    [[ -r "$doc/$file" && ! -x "$doc/$file" ]] || fail
done
installed="$prefix/bin/kovan"
[[ $("$installed" --version) == "$expected" ]] || fail
# Model an interrupted copy of both a notice and a not-yet-executable binary.
head -c 1024 LICENSE > "$doc/LICENSE"
head -c 4096 "$bin" > "$installed"
chmod 600 "$installed"
# A later conflict must prevent even the earlier partial file from changing.
printf 'extra' >> "$doc/NOTICE"
if bash scripts/install.sh "$bin" "$prefix" >/dev/null 2>&1; then fail "accepted longer notice"; fi
[[ $(wc -c < "$doc/LICENSE") -eq 1024 ]] || fail "repair before preflight"
cat NOTICE > "$doc/NOTICE"
bash scripts/install.sh "$bin" "$prefix" >/dev/null
cmp LICENSE "$doc/LICENSE"
cmp "$bin" "$installed"
[[ -x $installed ]] || fail "resumed executable has the wrong mode"
echo 'PASS  strict prefix repair and complete preflight'
socket="$root/i.sock"
trap 'if [[ -S $socket ]]; then tmux -S "$socket" kill-session -t "=studio"; fi' EXIT
tmux -S "$socket" -f /dev/null new-session -d -s studio /bin/cat
"$installed" -S "$socket" -t studio list | jq -e 'length==1' >/dev/null
bash scripts/install.sh "$bin" "$prefix" >/dev/null
"$installed" -S "$socket" -t studio list | jq -e 'length==1' >/dev/null
mkdir -p "$root/occupied/bin"
echo 'unrelated' > "$root/occupied/bin/kovan"
if bash scripts/install.sh "$bin" "$root/occupied" >/dev/null 2>&1; then exit 1; fi
[[ $(cat "$root/occupied/bin/kovan") == unrelated ]] || fail
# A conflict in the notices must fail before either executable is installed.
conflict="$root/conflict/share/doc/kovan/$version"
mkdir -p "$conflict/licenses"
printf 'preserve' > "$conflict/licenses/tmux-COPYING"
if bash scripts/install.sh "$bin" "$root/conflict" >/dev/null 2>&1; then exit 1; fi
[[ $(cat "$conflict/licenses/tmux-COPYING") == preserve ]] || fail
[[ ! -e "$root/conflict/bin/kovan" && ! -e "$root/conflict/lib/kovan/tmux" && ! -e "$conflict/LICENSE" ]] || fail
# Existing documentation for an unrelated version must survive.
mkdir -p "$root/older/share/doc/kovan/previous"
echo keep > "$root/older/share/doc/kovan/previous/NOTICE"
refresh_pair "$bin" "$root/older"
bash scripts/install.sh "$bin" "$root/older" >/dev/null
cmp NOTICE "$root/older/share/doc/kovan/$version/NOTICE"
[[ $(cat "$root/older/share/doc/kovan/previous/NOTICE") == keep ]] || fail
echo 'PASS  user install, core, versioned notices, spaces, repeat install and conflict preservation'
# Beside another installation: the grant files that stay there are named, once, and nothing is copied.
# The root is used again by the next run, so the files of the last one step aside first.
for old in "$root/.local/lib/kovan" "$root/beside/lib/kovan"; do
    for file in operator.toml machine-operator.toml; do
        if [[ -f $old/$file ]]; then mv "$old/$file" "$old/last-$file"; fi
    done
done
refresh_pair "$bin" "$root/.local"
bash scripts/install.sh "$bin" "$root/.local" >"$root/first.txt"
if grep -q 'Not taken along' "$root/first.txt"; then fail "nothing was left behind"; fi
touch "$root/.local/lib/kovan/operator.toml" "$root/.local/lib/kovan/machine-operator.toml"
beside() { PATH="$root/.local/bin:$PATH" bash scripts/install.sh "$bin" "$root/beside" >"$root/beside.txt"; }
refresh_pair "$bin" "$root/beside"
beside
[[ $(grep -c '^Not taken along from .*/\.local/lib/kovan: operator\.toml machine-operator\.toml$' "$root/beside.txt") -eq 1 ]] || fail "$(cat "$root/beside.txt")"
[[ ! -e "$root/beside/lib/kovan/operator.toml" && ! -e "$root/beside/lib/kovan/machine-operator.toml" ]] || fail "copied a grant"
touch "$root/beside/lib/kovan/operator.toml"
beside
grep -q '/lib/kovan: machine-operator\.toml$' "$root/beside.txt" || fail "$(cat "$root/beside.txt")"
echo 'PASS  names the grant files that stay with another installation'
