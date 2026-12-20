#!/usr/bin/env bash
# Sourced by binary-bearing tests. Keep the lock open through the EXIT trap.
test_tmpdir() {
    printf '%s\n' "${TMPDIR:-$PWD/target}"
}

test_root() {
    local uid unsafe mode
    uid=$(id -u)
    root="$(test_tmpdir)/$1-$uid"
    [[ $root == /* && ! -L $root ]] || fail "unsafe test root $root"
    mkdir -p -m 0700 "$root"
    [[ -d $root && -O $root && ! -L $root ]] || fail "unsafe test root $root"
    mode=$(find "$root" -maxdepth 0 -perm 0700 -print)
    [[ $mode == "$root" ]] || fail "expected private test root $root"
    if [[ -L $root/lock || ( -e $root/lock && ( ! -f $root/lock || ! -O $root/lock ) ) ]]; then
        fail "unsafe lock in $root"
    fi
    # Do not truncate the lock file before checking the tree.
    exec 9>>"$root/lock"
    if command -v flock >/dev/null; then
        flock 9
    else
        # macOS has flock(2) but does not ship the command.
        python3 -c 'import fcntl; fcntl.flock(9, fcntl.LOCK_EX)'
    fi
    unsafe=$(find "$root" \( ! -user "$uid" -o -type l -o \( -type f -links +1 \) \
        -o \( ! -type d ! -type f ! -type s \) \) -print -quit)
    [[ -z $unsafe ]] || fail "unsafe fixture $unsafe"
}

# A different build can reuse the slot. Only refresh an existing test
# installation, never populate an absent file before the installer runs.
refresh_pair() {
    local source=$1 prefix=$2 core
    core="$(dirname "$source")/../core/tmux"
    if [[ -f $prefix/bin/kovan ]] && ! cmp -s "$source" "$prefix/bin/kovan"; then
        cat "$source" > "$prefix/bin/kovan"
    fi
    if [[ -f $prefix/lib/kovan/tmux ]] && ! cmp -s "$core" "$prefix/lib/kovan/tmux"; then
        cat "$core" > "$prefix/lib/kovan/tmux"
    fi
}
