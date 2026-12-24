#!/usr/bin/env bash
# Build only the source shipped in vendor/tmux. No installation into system paths.
set -euo pipefail
base=$(cd "$(dirname "$0")/.." && pwd -P)
dest=${CARGO_TARGET_DIR:-"$base/target"}
for path in "$dest/core" "$dest/core/tmux" "$dest/core/libevent-COPYING"; do
    [[ ! -L $path ]] || { echo "Use a non-linked core directory" >&2; exit 1; }
done
mkdir -p "$dest/core"
dest=$(cd "$dest" && pwd -P)
build=$(mktemp -d "$dest/tmux-build.XXXXXX")
# autoconf probes `ln -s` and `ln` by creating a link in the build directory. A copy of the
# shipped configure takes its own documented fallback (cp -pR) instead, so the build makes
# no symbolic or hard link anywhere.
sed -e 's/^  if ln -s conf\$\$\.file conf\$\$ 2>\/dev\/null; then$/  if false; then/' \
    -e 's/^  elif ln conf\$\$\.file conf\$\$ 2>\/dev\/null; then$/  elif false; then/' \
    "$base/vendor/tmux/configure" > "$build/configure.nolink"
chmod 755 "$build/configure.nolink"
# Exactly the four probe lines (two probes, two sites) change; anything else means the shipped
# configure changed shape and the build stops rather than probe silently.
changed=$(diff "$base/vendor/tmux/configure" "$build/configure.nolink" | grep -c '^>' || true)
if [[ $changed != 4 ]] || grep -qE '^ *(if|elif) ln (-s )?conf\$\$\.file' "$build/configure.nolink"; then
    echo "configure link probes not neutralised ($changed of 4 lines)" >&2
    exit 1
fi
(
    cd "$build"
    if [[ $(uname -s) == Darwin ]]; then
        # A release names a libevent that was built for the macOS it promises (scripts/build-libevent.sh).
        event=${KOVAN_LIBEVENT:-$(brew --prefix libevent)}
        export LIBEVENT_CORE_LIBS="$event/lib/libevent_core.a"
        export LIBEVENT_CORE_CFLAGS="-I$event/include"
        export LIBTINFOW_LIBS="-lncurses" LIBTINFOW_CFLAGS="-D_DARWIN_C_SOURCE"
        ./configure.nolink --srcdir="$base/vendor/tmux" --disable-jemalloc --disable-utf8proc
        notice="$event/LICENSE"
    else
        libdir=$(pkg-config --variable=libdir libevent_core) ||
            { echo "Missing libevent_core or pkg-config. On Ubuntu install libevent-dev and pkg-config." >&2; exit 1; }
        export LIBEVENT_CORE_LIBS="$libdir/libevent_core.a"
        ./configure.nolink --srcdir="$base/vendor/tmux"
        notice=/usr/share/doc/libevent-core-2.1-7t64/copyright
        if [[ ! -r $notice ]]; then notice=/usr/share/doc/libevent-core-2.1-7/copyright; fi
    fi
    [[ -r $LIBEVENT_CORE_LIBS ]] || { echo "Missing static libevent_core" >&2; exit 1; }
    cat "${KOVAN_LIBEVENT_NOTICE:-$notice}" > "$dest/core/libevent-COPYING"
    # Git does not preserve release archive timestamps. Always use the
    # shipped configure inputs; a C-only build needs no maintainer Automake.
    make -j "${JOBS:-2}" -o "$base/vendor/tmux/aclocal.m4" \
        -o "$base/vendor/tmux/configure" -o "$base/vendor/tmux/Makefile.in" -o "$base/vendor/tmux/cmd-parse.c" tmux
    # The parser is the shipped one, too. Made anew by the bison of this computer it would be another program.
    [[ ! -e cmd-parse.c ]] || { echo "The build made a parser of its own" >&2; exit 1; }
)
# Intended hard stop: a toolchain that leaves a symlink or a hard-linked file (for example a
# compiler cache in hard-link mode) fails the build before the core is copied out.
links=$(find "$build" \( -type l -o \( -type f -links +1 \) \) -print | head -5)
[[ -z $links ]] || { echo "The core build left links: $links" >&2; exit 1; }
cat "$build/tmux" > "$dest/core/tmux"
chmod 755 "$dest/core/tmux"
cmp "$build/tmux" "$dest/core/tmux"
if [[ $(uname -s) == Darwin ]]; then
    otool -L "$dest/core/tmux" | awk 'NR>1 && $1 !~ /^\/(usr\/lib|System\/Library)\// {print "Unbundled dependency", $1; exit 1}'
fi
# Whoever builds for the own computer names no macOS, and then there is nothing to promise.
if [[ $(uname -s) == Darwin && -n ${MACOSX_DEPLOYMENT_TARGET:-} ]]; then
    bash "$base/scripts/check-macos-target.sh" "$dest/core/tmux"
fi
"$dest/core/tmux" -V
