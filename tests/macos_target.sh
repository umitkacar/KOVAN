#!/usr/bin/env bash
# A Mac release promises an oldest macOS. Nothing in it may be built for a newer one or call what the older one does not have.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
[[ $(uname -s) == Darwin ]] || { echo 'SKIP  macos_target.sh: the programs of a Mac are read on a Mac'; exit 0; }
base=${TMPDIR:-/tmp}
if [[ $base != /* || $(printf '%s' "$base" | wc -c) -gt 64 ]]; then base=/tmp; fi
root=$(mktemp -d "$base/kv-mac.XXXXXX")
check() { MACOSX_DEPLOYMENT_TARGET=$1 bash scripts/check-macos-target.sh "${@:2}" 2> "$root/err"; }
printf 'int main(void) { return 0; }\n' > "$root/plain.c"
# strchrnul came with macOS 15.4.
printf '#include <string.h>\nint main(int n, char **v) { return *strchrnul(v[0], 47); }\n' > "$root/newer.c"
cc -mmacosx-version-min=14.0 -o "$root/old" "$root/plain.c"
cc -mmacosx-version-min=15.0 -o "$root/new" "$root/plain.c"
cc -mmacosx-version-min=14.0 -Wno-unguarded-availability-new -o "$root/call" "$root/newer.c"
# Declared by hand, as Rust does it: a strong call, and the program would not even start there.
printf 'extern char *strchrnul(const char *, int);\nint main(int n, char **v) { return *strchrnul(v[0], 47); }\n' > "$root/hand.c"
cc -mmacosx-version-min=14.0 -o "$root/hand" "$root/hand.c"
printf 'extern int no_header_names_it(void);\nint main(void) { return no_header_names_it(); }\n' > "$root/unknown.c"
cc -mmacosx-version-min=14.0 -Wl,-undefined,dynamic_lookup -o "$root/unknown" "$root/unknown.c" 2> /dev/null
cc -mmacosx-version-min=14.0 -c -o "$root/a.o" "$root/plain.c"
cc -mmacosx-version-min=15.0 -c -o "$root/b.o" "$root/plain.c"
ar -crs "$root/mixed.a" "$root/a.o" "$root/b.o" 2> /dev/null
check 14.0 "$root/old" "$root/a.o" || fail "$(cat "$root/err")"
check 15.0 "$root/old" "$root/new" "$root/mixed.a" || fail "$(cat "$root/err")"
if check 14.0 "$root/old" "$root/new"; then fail 'a program for macOS 15 passed for 14'; fi
grep -q 'built for macOS 15.0' "$root/err" || fail "$(cat "$root/err")"
if check 14.0 "$root/mixed.a"; then fail 'an archive with one newer part passed'; fi
for one in call hand; do
    if check 14.0 "$root/$one"; then fail "a call that macOS 14 does not have passed: $one"; fi
    grep -q "'strchrnul' is only available on macOS 15.4" "$root/err" || fail "$(cat "$root/err")"
    check 15.4 "$root/$one" || fail "$(cat "$root/err")"
done
if check 14.0 "$root/unknown"; then fail 'a function that no header names passed'; fi
grep -q no_header_names_it "$root/err" || fail "$(cat "$root/err")"
if command -v rustc > /dev/null; then
    printf '%s\n' 'extern "C" { fn strchrnul(s: *const u8, c: i32) -> *const u8; }' \
        'fn main() { unsafe { println!("{:?}", strchrnul(b"a/\0".as_ptr(), 47)) } }' > "$root/hand.rs"
    MACOSX_DEPLOYMENT_TARGET=14.0 rustc -o "$root/rust" "$root/hand.rs" 2> "$root/err" || fail "$(cat "$root/err")"
    if check 14.0 "$root/rust"; then fail 'a call of Rust that macOS 14 does not have passed'; fi
    grep -q "'strchrnul' is only available on macOS 15.4" "$root/err" || fail "$(cat "$root/err")"
fi
if check 14.0 "$root/plain.c"; then fail 'a file that is no program passed'; fi
grep -q 'does not say' "$root/err" || fail "$(cat "$root/err")"
[[ $(cat scripts/macos-target) =~ ^[0-9]+\.[0-9]+$ ]] || fail 'scripts/macos-target names no macOS'
echo 'PASS  a release for an older macOS holds nothing that was built for a newer one'
