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
(
    cd "$build"
    if [[ $(uname -s) == Darwin ]]; then
        event=$(brew --prefix libevent)
        export LIBEVENT_CORE_LIBS="$event/lib/libevent_core.a"
        export LIBEVENT_CORE_CFLAGS="-I$event/include"
        export LIBTINFOW_LIBS="-lncurses" LIBTINFOW_CFLAGS="-D_DARWIN_C_SOURCE"
        "$base/vendor/tmux/configure" --disable-jemalloc --disable-utf8proc
        notice="$event/LICENSE"
    else
        libdir=$(pkg-config --variable=libdir libevent_core)
        export LIBEVENT_CORE_LIBS="$libdir/libevent_core.a"
        "$base/vendor/tmux/configure"
        notice=/usr/share/doc/libevent-core-2.1-7t64/copyright
        if [[ ! -r $notice ]]; then notice=/usr/share/doc/libevent-core-2.1-7/copyright; fi
    fi
    [[ -r $LIBEVENT_CORE_LIBS ]] || { echo "Missing static libevent_core" >&2; exit 1; }
    cat "${KOVAN_LIBEVENT_NOTICE:-$notice}" > "$dest/core/libevent-COPYING"
    # Git does not preserve release archive timestamps. Always use the
    # shipped configure inputs; a C-only build needs no maintainer Automake.
    make -j "${JOBS:-2}" -o "$base/vendor/tmux/aclocal.m4" \
        -o "$base/vendor/tmux/configure" -o "$base/vendor/tmux/Makefile.in" tmux
)
cat "$build/tmux" > "$dest/core/tmux"
chmod 755 "$dest/core/tmux"
cmp "$build/tmux" "$dest/core/tmux"
if [[ $(uname -s) == Darwin ]]; then
    otool -L "$dest/core/tmux" | awk 'NR>1 && $1 !~ /^\/(usr\/lib|System\/Library)\// {print "Unbundled dependency", $1; exit 1}'
fi
"$dest/core/tmux" -V
