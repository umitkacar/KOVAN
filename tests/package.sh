#!/usr/bin/env bash
# Only disposable homes, files and tmux sessions. Never install into the host.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
out=${1:?build directory}
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
machine=$(uname -m)
# A shell under Rosetta calls an Apple Silicon Mac x86_64.
if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then machine=arm64; fi
name="kovan-$version-$(uname -s)-$machine"
testroot=$(mktemp -d "${TMPDIR:-/tmp}/kv-pkg.XXXXXX")
builder=$HOME
export HOME="$testroot" XDG_STATE_HOME="$testroot/state" SHELL=/bin/sh
socket="$testroot/t"
core="$out/core/tmux"
trap 'if [[ -S $socket ]]; then "$core" -S "$socket" kill-session -t "=lab"; fi' EXIT
verify() {
    if command -v sha256sum >/dev/null; then sha256sum -c "$1"; else shasum -a 256 -c "$1"; fi
}
check_pair() {
    local prefix=$1
    cmp "$out/release/kovan" "$prefix/bin/kovan"
    cmp "$core" "$prefix/lib/kovan/tmux"
    [[ $("$prefix/lib/kovan/tmux" -V) == 'tmux 3.8a' ]] || fail
    [[ $("$prefix/bin/kovan" --version) == "$("$out/release/kovan" --version)" ]] || fail
    "$prefix/bin/kovan" -S "$socket" -t lab list | jq -e 'length == 1' >/dev/null
    cmp LICENSE "$prefix/share/doc/kovan/$version/LICENSE"
    cmp vendor/tmux/COPYING "$prefix/share/doc/kovan/$version/vendor/tmux/COPYING"
}
"$core" -S "$socket" -f /dev/null new-session -d -s lab /bin/cat
(cd "$out/dist" && verify "$name.tar.gz.sha256")
tar -xzf "$out/dist/$name.tar.gz" -C "$testroot"
bundle="$testroot/$name"
prefix="$testroot/with spaces"
"$bundle/Install.command" "$prefix"
"$bundle/Install.command" "$prefix" >/dev/null
check_pair "$prefix"
"$bundle/Install.command" >/dev/null
check_pair "$HOME/.local"
grep -q '=== crossterm ' "$prefix/share/doc/kovan/$version/licenses/Cargo-notices.txt"
# Another KOVAN in the default place stays, and this one goes beside it. Twice, since a person may run it again.
older="$testroot/older"
mkdir -p "$older/.local/bin"
printf '#!/bin/sh\necho older\n' > "$older/.local/bin/kovan"
chmod 755 "$older/.local/bin/kovan"
for _ in 1 2; do HOME="$older" "$bundle/Install.command" > "$testroot/log"; done
grep -Fq "Installing alongside it in $older/.local/kovan-$version" "$testroot/log" || fail
[[ $("$older/.local/bin/kovan") == older && ! -e $older/.local/lib ]] || fail
check_pair "$older/.local/kovan-$version"
# A prefix that the person names is taken by its word.
if HOME="$older" "$bundle/Install.command" "$older/.local" > "$testroot/log" 2>&1; then fail; fi
grep -q 'Installation conflict' "$testroot/log"
echo 'PASS another installation is kept'
if [[ $name == *-Darwin-arm64 ]] && arch -x86_64 /usr/bin/true 2>/dev/null; then
    arch -x86_64 /bin/bash "$bundle/Install.command" "$testroot/rosetta" >/dev/null
    check_pair "$testroot/rosetta"
    echo 'PASS the shell runs under Rosetta'
fi
printf 'changed' >> "$bundle/release/kovan"
if "$bundle/Install.command" "$testroot/bad" > "$testroot/log" 2>&1; then exit 1; fi
[[ ! -e $testroot/bad ]] || fail
printf 'unsupported-architecture\n' > "$bundle/PLATFORM"
if "$bundle/Install.command" "$testroot/wrong" > "$testroot/log" 2>&1; then exit 1; fi
grep -q 'unsupported-architecture' "$testroot/log"
[[ ! -e $testroot/wrong ]] || fail
echo 'PASS archive, notices, installed client, repeat installation and corrupt payload refusal'
# Whoever builds the same commit again gets the same file, also a second later and in another folder.
twice="$testroot/twice"
mkdir -p "$twice/release" "$twice/core"
cp "$out/release/kovan" "$twice/release/"
cp "$core" "$out/core/libevent-COPYING" "$twice/core/"
sleep 1.1
again() { HOME=$builder python3 -IB scripts/package.py "$twice" "$1" >"$testroot/log" 2>&1 && cmp "$out/dist/$2" "$twice/dist/$2"; }
(umask 077; again package "$name.tar.gz") || fail 'a second archive differs'
echo 'PASS a second archive is the same file'
if [[ ${2:-} == deb ]]; then
    file="kovan_${version}-1_$(dpkg --print-architecture).deb"
    (cd "$out/dist" && verify "$file.sha256")
    dpkg-deb --extract "$out/dist/$file" "$testroot/deb"
    dpkg-deb -f "$out/dist/$file" Depends | grep -q libc6
    grep -qi libevent "$testroot/deb/usr/share/doc/kovan/copyright"
    check_pair "$testroot/deb/usr"
    grep -q '=== crossterm ' "$testroot/deb/usr/share/doc/kovan/copyright"
    [[ -z $(find "$testroot/deb" -perm -0022 -print -quit) ]] || fail
    echo 'PASS deb metadata, extracted executable pair and directory permissions'
    (umask 077; again deb "$file") || fail 'a second Debian package differs'
    echo 'PASS a second Debian package is the same file'
fi
