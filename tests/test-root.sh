#!/usr/bin/env bash
# Sourced by binary-bearing tests. Keep the lock open through the EXIT trap.
test_tmpdir() {
    printf '%s\n' "${TMPDIR:-$PWD/target}"
}

# A desk opens a server of its own below the root NAME. A socket has room for 103 letters on macOS and 107 on Linux.
# Below a deep folder there is none left and the desk ends at once, so the root goes into /tmp then: the same slot
# for each run, with the same checks and lock.
room_for_desk() {
    local uid path
    uid=$(id -u)
    path="$(test_tmpdir)/$1-$uid/tmux-$uid/kovan-desk-9999999-9999999999999999999"
    if (( ${#path} > 103 )); then export TMPDIR=/tmp; fi
    # A stand-in for ssh is a program inside the repository when the root lies in the clone, and KOVAN takes none from there.
    if [[ $(test_tmpdir) == "$PWD"/* ]]; then export TMPDIR=/tmp; fi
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
# installation (binaries and shipped notices), never populate an absent file
# before the installer runs.
refresh_pair() {
    # Optional third argument: the directory holding the notices to compare (default: the checkout).
    local source=$1 prefix=$2 base=${3:-.} core
    core="$(dirname "$source")/../core/tmux"
    if [[ -f $prefix/bin/kovan ]] && ! cmp -s "$source" "$prefix/bin/kovan"; then
        cat "$source" > "$prefix/bin/kovan"
    fi
    if [[ -f $prefix/lib/kovan/tmux ]] && ! cmp -s "$core" "$prefix/lib/kovan/tmux"; then
        cat "$core" > "$prefix/lib/kovan/tmux"
    fi
    # The installer refuses a notice that differs from the checkout (a fair check for users). A slot left by an
    # earlier build must not make every later change to a shipped notice fail, so refresh those that exist too.
    local version doc file path
    version=$("$source" --version)
    version=${version#kovan }
    version=${version%% *}
    doc="$prefix/share/doc/kovan/$version"
    for path in "$base"/LICENSE "$base"/NOTICE "$base"/THIRD_PARTY.md "$base"/vendor/tmux/COPYING "$base"/licenses/*; do
        file=${path#"$base"/}
        if [[ -f $doc/$file && ! -L $doc/$file ]]; then
            refresh_notice "$path" "$doc/$file"
        fi
    done
    file="$(dirname "$source")/../core/libevent-COPYING"
    if [[ -f $doc/licenses/libevent-COPYING && ! -L $doc/licenses/libevent-COPYING && -f $file ]]; then
        refresh_notice "$file" "$doc/licenses/libevent-COPYING"
    fi
}

# Rewrite only when cmp says the files differ (rc 1). A failed comparison (rc 2) stops the test.
refresh_notice() {
    local rc=0
    cmp -s "$1" "$2" || rc=$?
    case $rc in
        0) ;;
        1) cat "$1" > "$2" ;;
        *) fail "cannot compare $1 with $2 (cmp rc $rc)" ;;
    esac
}
