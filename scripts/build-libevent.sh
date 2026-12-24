#!/usr/bin/env bash
# Build the static libevent_core of a Mac release from its pinned source, for the macOS that the release promises. Homebrew's own
# archive is built for the macOS of the computer that it lies on, so it cannot go into a program for an older one.
#   MACOSX_DEPLOYMENT_TARGET=14.0 bash scripts/build-libevent.sh ARCHIVE FOLDER
# ARCHIVE is the release file named below; FOLDER must not exist. It gets lib/, include/ and LICENSE, as scripts/build-core.sh
# reads them when KOVAN_LIBEVENT names it. No network, nothing outside of FOLDER.
set -euo pipefail
export LC_ALL=C
# https://github.com/libevent/libevent/releases/download/release-2.1.13-stable/libevent-2.1.13-stable.tar.gz
version=2.1.13-stable
sum=f7e9383b8c0baa81b687e5b5eecc01beefaf1b19b64151d95ed61647fe7a315c
[[ $# -eq 2 ]] || { echo 'usage: build-libevent.sh ARCHIVE FOLDER' >&2; exit 2; }
: "${MACOSX_DEPLOYMENT_TARGET:?name the oldest macOS, for example 14.0}"
base=$(cd "$(dirname "$0")/.." && pwd -P)
[[ $(shasum -a 256 "$1" | cut -d ' ' -f 1) == "$sum" ]] || { echo "That is not libevent $version: $1" >&2; exit 1; }
[[ ! -e $2 && ! -L $2 ]] || { echo "Already there: $2" >&2; exit 1; }
archive=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
mkdir -p "$2/build"
out=$(cd "$2" && pwd -P)
tar -xzf "$archive" -C "$out/build"
source="$out/build/libevent-$version"
# As in build-core.sh: configure must not try links. It copies instead.
sed -e 's/^  if ln -s conf\$\$\.file conf\$\$ 2>\/dev\/null; then$/  if false; then/' \
    -e 's/^  elif ln conf\$\$\.file conf\$\$ 2>\/dev\/null; then$/  elif false; then/' \
    "$source/configure" > "$source/configure.nolink"
changed=$(diff "$source/configure" "$source/configure.nolink" | grep -c '^>' || true)
[[ $changed == 4 ]] || { echo "configure link probes not neutralised ($changed of 4 lines)" >&2; exit 1; }
(
    cd "$source"
    # configure asks whether the SDK knows a function, and not since which macOS. pipe2 is newer than the oldest one that is
    # promised; without it libevent takes pipe and fcntl. check-macos-target.sh finds the next one of this kind.
    ac_cv_func_pipe2=no bash ./configure.nolink --disable-shared --enable-static --disable-openssl --disable-samples \
        --disable-libevent-regress --disable-dependency-tracking > ../configure.log 2>&1 ||
        { tail -n 20 ../configure.log >&2; exit 1; }
    # The one header that is made here; a make with a single goal does not make it by itself.
    make include/event2/event-config.h > ../make.log 2>&1 || { tail -n 20 ../make.log >&2; exit 1; }
    make -j "${JOBS:-2}" libevent_core.la >> ../make.log 2>&1 || { tail -n 20 ../make.log >&2; exit 1; }
)
mkdir -p "$out/lib" "$out/include/event2"
cat "$source/.libs/libevent_core.a" > "$out/lib/libevent_core.a"
ranlib "$out/lib/libevent_core.a"
for header in "$source"/include/*.h; do cat "$header" > "$out/include/${header##*/}"; done
for header in "$source"/include/event2/*.h; do cat "$header" > "$out/include/event2/${header##*/}"; done
cat "$source/LICENSE" > "$out/LICENSE"
bash "$base/scripts/check-macos-target.sh" "$out/lib/libevent_core.a"
echo "libevent $version for macOS $MACOSX_DEPLOYMENT_TARGET: $out"
