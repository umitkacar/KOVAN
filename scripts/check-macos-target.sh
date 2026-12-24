#!/usr/bin/env bash
# Stop when a program or a library archive needs a newer macOS than the one named in MACOSX_DEPLOYMENT_TARGET.
#   MACOSX_DEPLOYMENT_TARGET=14.0 bash scripts/check-macos-target.sh FILE...
# Two questions for each FILE. For which macOS was each part of it built? And since when does macOS have each function that it
# wants from the system? The second is put to the compiler with Apple's own headers, for each name in FILE. So it does not matter
# whether the source took the function from a header or declared it by hand, as Rust does. What the headers say wrong or not at
# all stays unseen: only a start on that macOS is a proof.
set -euo pipefail
export LC_ALL=C
target=${MACOSX_DEPLOYMENT_TARGET:?name the oldest macOS, for example 14.0}
[[ $target =~ ^[0-9]+\.[0-9]+$ ]] || { echo "Not a macOS version: $target" >&2; exit 2; }
(( $# )) || { echo 'usage: check-macos-target.sh FILE...' >&2; exit 2; }
# The compiler puts most of these in by itself, and no header has them. The two of _Unwind stand in unwind.h as not to be used, and
# Rust names them all the same. Each one was in the oldest SDK that could be looked into, the one of macOS 15.2.
known='^(__chkstk_darwin|__(memcpy|memset|strlcpy|strlcat)_chk|__stack_chk_(fail|guard)|environ|_Unwind_Get(Data|Text)RelBase|bootstrap_(get_root|look_up_per_user))$'
headers='aio arpa/inet assert CommonCrypto/CommonRandom copyfile crt_externs ctype curses dirent dispatch/dispatch dlfcn err errno
    execinfo fcntl fnmatch getopt glob grp iconv ifaddrs inttypes langinfo libgen libkern/OSCacheControl libproc limits locale
    mach-o/dyld mach/mach mach/mach_time malloc/malloc math net/if netdb netinet/in netinet/tcp os/lock os/os_sync_wait_on_address
    poll pthread pwd regex resolv sandbox sched semaphore setjmp signal spawn stdio stdlib string strings sys/attr sys/clonefile
    sys/event sys/file sys/ioctl sys/mman sys/mount sys/param sys/random sys/resource sys/select sys/socket sys/stat sys/sysctl
    sys/time sys/times sys/types sys/uio sys/un sys/utsname sys/wait sys/xattr syslog term termios time unistd unwind util utime
    uuid/uuid wchar wctype xlocale'
# One line of C for each name: the compiler has to know it, and says when the target is too old for it.
question() {
    local name
    echo '#define _DARWIN_C_SOURCE 1'
    for name in $headers; do printf '#if __has_include(<%s.h>)\n#include <%s.h>\n#endif\n' "$name" "$name"; done
    while IFS= read -r name; do printf '#undef %s\nstatic void *ask_%s(void) { return (void *)&%s; }\n' "$name" "$name" "$name"; done
}
for file; do
    built=$(otool -l "$file" | awk '$1 == "cmd" {old = $2 == "LC_VERSION_MIN_MACOSX"} $1 == "minos" || (old && $1 == "version") {print $2}' |
        sort -u -t. -k1,1n -k2,2n)
    [[ -n $built ]] || { echo "$file does not say for which macOS it was built" >&2; exit 1; }
    newest=$(tail -n 1 <<< "$built")
    if [[ $(printf '%s\n' "$target" "$newest" | sort -t. -k1,1n -k2,2n | tail -n 1) != "$target" ]]; then
        echo "$file was built for macOS $newest, and the release promises $target" >&2
        exit 1
    fi
    undefined=$(nm -uj "$file") && defined=$(nm -gUj "$file") || { echo "nm cannot read $file" >&2; exit 1; }
    # An archive wants some of its names from itself. '$' begins a variant of the same function.
    wanted=$(awk 'NR == FNR {have[$1]; next} /^_/ && !($1 in have) {sub(/^_/, ""); sub(/\$.*/, ""); print}' \
        <(printf '%s\n' "$defined") <(printf '%s\n' "$undefined") | sort -u | grep -vE "$known" || true)
    [[ -n $wanted ]] || continue
    if ! said=$(question <<< "$wanted" | cc -x c -fsyntax-only -ferror-limit=0 -Wno-everything -Werror=unguarded-availability \
        -Werror=unguarded-availability-new "-mmacosx-version-min=$target" - 2>&1); then
        echo "$file wants what macOS $target does not have, or what no header names:" >&2
        grep -oE "error: .*" <<< "$said" | sort -u | head -n 10 >&2 || printf '%s\n' "$said" | head -n 10 >&2
        exit 1
    fi
done
