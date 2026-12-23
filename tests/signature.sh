#!/usr/bin/env bash
# The signed release from end to end: assemble, sign, install. All files are made up and all keys are made here.
# Needs no build, no network and no release key.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
source=$(cd "$(dirname "$0")/.." && pwd -P)
root=$(mktemp -d "${TMPDIR:-/tmp}/kv-sig.XXXXXX")
root=$(cd "$root" && pwd -P)
export HOME="$root/home" TMPDIR="$root/tmp"
unset KOVAN_PREFIX KOVAN_ARCHIVE_DIR SSH_AUTH_SOCK
mkdir "$HOME" "$TMPDIR" "$root/keys"
for name in release other; do ssh-keygen -q -t ed25519 -N '' -C "made up" -f "$root/keys/$name"; done

# A small source tree with the real scripts, and two archives whose installer only leaves a mark.
repo="$root/repo"
mkdir -p "$repo/scripts" "$repo/docs/tr"
for file in Cargo.toml Cargo.lock LICENSE NOTICE README.md README.tr.md docs/install.md docs/tr/install.md scripts/bootstrap.sh scripts/distribute.py \
            scripts/kovan.cjs scripts/install.sh scripts/release-key.py scripts/sign-release.sh; do
    cat "$source/$file" > "$repo/$file"
done
printf '%s\n' '#!/usr/bin/env bash' 'mkdir -p "$1" && echo installed > "$1/mark"' > "$repo/Install.command"
python3 -IB "$repo/scripts/release-key.py" set "$root/keys/release.pub"
python3 -IB "$repo/scripts/release-key.py" check
python3 -IB - "$repo" "$root/dist" <<'PY'
import hashlib, io, re, sys, tarfile
from pathlib import Path
repo, dist = map(Path, sys.argv[1:])
dist.mkdir()
version = re.search(r'^version = "(.*)"$', (repo / "Cargo.toml").read_text(), re.M)[1]
sha = lambda data: hashlib.sha256(data).hexdigest()
def put(name, data):
    (dist / name).write_bytes(data)
    (dist / (name + ".sha256")).write_text(f"{sha(data)}  {name}\n")
for target in ("Linux-x86_64", "Darwin-arm64"):
    files = {n: (repo / n).read_bytes() for n in ("Cargo.toml", "Cargo.lock", "LICENSE", "NOTICE", "Install.command", "scripts/install.sh")}
    files |= {n: b"made up\n" for n in ("release/kovan", "core/tmux", "core/libevent-COPYING", "licenses/Cargo-notices.txt")}
    files["PLATFORM"] = target.encode()
    files["SHA256SUMS"] = "".join(f"{sha(v)}  {k}\n" for k, v in files.items()).encode()
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:gz") as tar:
        for name, data in files.items():
            entry = tarfile.TarInfo(f"kovan-{version}-{target}/{name}")
            entry.size = len(data)
            tar.addfile(entry, io.BytesIO(data))
    put(f"kovan-{version}-{target}.tar.gz", out.getvalue())
put(f"kovan-{version}-Darwin-arm64.dmg", b"koly".ljust(512, b"\0"))
put(f"kovan_{version}-1_amd64.deb", b"!<arch>\n")
PY
version=$(awk -F '"' '/^version = "/ {print $2; exit}' "$repo/Cargo.toml")
machine=$(uname -m)
# A shell under Rosetta calls an Apple Silicon Mac x86_64.
if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then machine=arm64; fi
case "$(uname -s)-$machine" in
    Linux-x86_64 | Darwin-arm64) archive="kovan-$version-$(uname -s)-$machine.tar.gz" ;;
    *) fail "no release for this computer" ;;
esac

assemble() { python3 -IB "$repo/scripts/distribute.py" "$root/dist" "$1" >/dev/null; }
sign() { bash "$repo/scripts/sign-release.sh" "$1" "$2" > "$root/sign.log" 2>&1; }
copy() { mkdir "$root/$1" && cp -p "$root/good/"* "$root/$1/"; }
# refused NAME TEXT: the installer of the folder NAME stops with TEXT, and nothing is installed.
refused() {
    local path=${3:-$PATH}
    if PATH=$path KOVAN_ARCHIVE_DIR="$root/$1" KOVAN_PREFIX="$root/prefix-$1" /bin/sh "$root/$1/install.sh" > "$root/$1.log" 2>&1; then
        fail "$1 was installed"
    fi
    grep -Fq "$2" "$root/$1.log" || { cat "$root/$1.log" >&2; fail "$1: expected '$2'"; }
    [[ ! -e $root/prefix-$1 ]] || fail "$1 left something behind"
    printf 'PASS  refused: %s\n' "$1"
}

assemble "$root/good"
sign "$root/keys/release" "$root/good" || { cat "$root/sign.log" >&2; fail "not signed"; }
KOVAN_ARCHIVE_DIR="$root/good" KOVAN_PREFIX="$root/prefix" /bin/sh "$root/good/install.sh" > "$root/good.log" 2>&1 \
    || { cat "$root/good.log" >&2; fail "the signed release was refused"; }
[[ $(cat "$root/prefix/mark") == installed ]] || fail
echo 'PASS  assembled, signed and installed'
# The commands of the guide, as a user would copy them.
mkdir "$root/reader"
cp -p "$root/good/SHA256SUMS" "$root/good/SHA256SUMS.sig" "$root/good/$archive" "$root/reader/"
awk '/^<!-- release-key -->$/ {on=1} /^<!-- \/release-key -->$/ {on=0} on && /^```$/ {code=0} on && code {print} on && /^```sh$/ {code=1}' \
    "$repo/docs/install.md" > "$root/guide.sh"
[[ -s $root/guide.sh ]] || fail "no commands in the guide"
(cd "$root/reader" && /bin/sh "$root/guide.sh") > "$root/guide.log" 2>&1 || { cat "$root/guide.log" >&2; fail "guide"; }
grep -Fq "$archive: OK" "$root/guide.log" || fail "the guide did not check the archive"
printf 'x' >> "$root/reader/$archive"
if (cd "$root/reader" && /bin/sh "$root/guide.sh") > /dev/null 2>&1; then fail "the guide accepted a changed archive"; fi
echo 'PASS  the commands of the guide'

copy unsigned && mv "$root/unsigned/SHA256SUMS.sig" "$root/set-aside.sig"
refused unsigned 'Cannot get SHA256SUMS.sig'
copy empty-signature && : > "$root/empty-signature/SHA256SUMS.sig"
refused empty-signature 'The signature of the release is wrong'
copy changed-list && sed -i.before 's/^0/1/; s/^[2-9a-f]/0/' "$root/changed-list/SHA256SUMS"
refused changed-list 'The signature of the release is wrong'
for case in other:kovan-release release:file; do
    name="signed-by-${case%:*}-for-${case#*:}"
    copy "$name" && mv "$root/$name/SHA256SUMS.sig" "$root/set-aside.sig"
    ssh-keygen -q -Y sign -f "$root/keys/${case%:*}" -n "${case#*:}" "$root/$name/SHA256SUMS" 2>/dev/null
    refused "$name" 'The signature of the release is wrong'
done
copy changed-archive && printf 'x' >> "$root/changed-archive/$archive"
refused changed-archive 'FAILED'
# An older list has a good signature, too. It names another archive.
copy older-list
grep -Fv "  $archive" "$root/good/SHA256SUMS" > "$root/older-list/SHA256SUMS"
mv "$root/older-list/SHA256SUMS.sig" "$root/set-aside.sig"
ssh-keygen -q -Y sign -f "$root/keys/release" -n kovan-release "$root/older-list/SHA256SUMS" 2>/dev/null
refused older-list 'belongs to another release'
# A computer without ssh-keygen: only the programs that the installer names before it.
mkdir "$root/few"
for tool in uname mktemp cat; do
    printf '#!/bin/sh\nexec "%s" "$@"\n' "$(command -v "$tool")" > "$root/few/$tool"   # macOS stops a copied program
    chmod 755 "$root/few/$tool"
done
copy no-ssh-keygen
refused no-ssh-keygen 'ssh-keygen is needed' "$root/few"

# stays NAME KEY TEXT: sign-release.sh stops with TEXT and writes no signature.
stays() {
    if sign "$2" "$root/$1"; then fail "$1 was signed"; fi
    grep -Fq "$3" "$root/sign.log" || { cat "$root/sign.log" >&2; fail "$1: expected '$3'"; }
    [[ ! -e $root/$1/SHA256SUMS.sig ]] || fail "$1 has a signature"
    printf 'PASS  not signed: %s\n' "$1"
}
key="$root/keys/release"
if sign "$key" "$root/good"; then fail "signed twice"; fi
grep -Fq 'already signed' "$root/sign.log" || fail
for name in wrong-key changed-file added-file lost-file folder-inside key-in-tree other-version other-installer other-archive empty-line with-passphrase; do assemble "$root/$name"; done
stays wrong-key "$root/keys/other" 'not the key of release-signers'
printf 'x' >> "$root/changed-file/kovan.rb"
stays changed-file "$key" 'a file is not the one of the list'
echo extra > "$root/added-file/extra"
stays added-file "$key" 'do not name the same files'
mv "$root/lost-file/kovan.rb" "$root/set-aside.rb"
stays lost-file "$key" 'do not name the same files'
mkdir "$root/folder-inside/folder"
stays folder-inside "$key" 'do not name the same files'
cp -p "$key" "$repo/kovan-release"
stays key-in-tree "$repo/kovan-release" 'keep the key outside'
sed "s/version='$version'/version='0.0.1'/" "$root/good/install.sh" > "$root/other-version/install.sh"
stays other-version "$key" 'another version'
sed 's/ssh-ed25519 ..../ssh-ed25519 BBBB/' "$root/good/install.sh" > "$root/other-installer/install.sh"
stays other-installer "$key" 'does not hold the key'
# The archive and the list changed together, but not the installer.
printf 'x' >> "$root/other-archive/$archive"
python3 -I - "$root/other-archive" "$archive" <<'PY'
import hashlib, sys
from pathlib import Path
folder, name = Path(sys.argv[1]), sys.argv[2]
sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
(folder / (name + ".sha256")).write_text(f"{sha(folder / name)}  {name}\n")
(folder / "SHA256SUMS").write_text("".join(f"{sha(p)}  {p.name}\n" for p in sorted(folder.iterdir()) if p.name != "SHA256SUMS"))
PY
stays other-archive "$key" 'do not name the same archive'
cat "$repo/release-signers" > "$root/set-aside.signers"
for extra in '' "$(cat "$repo/release-signers")"; do
    printf '%s\n' "$extra" >> "$repo/release-signers"
    stays empty-line "$key" 'release-signers is not as'
    cat "$root/set-aside.signers" > "$repo/release-signers"
done
# As the owner does it: ssh-keygen asks for the passphrase on the terminal.
cp -p "$key" "$root/keys/locked"
ssh-keygen -q -p -P '' -N 'made up words' -f "$root/keys/locked" >/dev/null
python3 -I - "$repo/scripts/sign-release.sh" "$root/keys/locked" "$root/with-passphrase" > "$root/sign.log" 2>&1 <<'PY' || { cat "$root/sign.log" >&2; fail "passphrase"; }
import os, pty, sys
pid, terminal = pty.fork()
if pid == 0:
    os.execvp("bash", ["bash", *sys.argv[1:]])
seen, asked = b"", False
while True:
    try:
        data = os.read(terminal, 4096)
    except OSError:
        break
    if not data:
        break
    seen += data
    if not asked and b"passphrase" in seen:
        os.write(terminal, b"made up words\n")
        asked = True
print(seen.decode(errors="replace"))
sys.exit(not asked or os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
PY
[[ -s $root/with-passphrase/SHA256SUMS.sig ]] || fail "no signature"
if grep -Fq 'made up words' "$root/sign.log"; then fail "the passphrase was shown"; fi
echo 'PASS  signed with a passphrase from the terminal'

# The assembler and the guides.
if python3 -IB "$repo/scripts/release-key.py" set "$key" > "$root/key.log" 2>&1; then fail "took a private key"; fi
if grep -q 'PRIVATE' "$root/key.log" "$repo/release-signers" "$repo/README.md" "$repo/README.tr.md" "$repo/docs/install.md" "$repo/docs/tr/install.md"; then fail "a key was printed"; fi
python3 -IB "$repo/scripts/release-key.py" check >/dev/null
cat "$repo/README.tr.md" > "$root/README.tr.kept"
sed 's/`SHA256:./`SHA256:?/' "$root/README.tr.kept" > "$repo/README.tr.md"
if python3 -IB "$repo/scripts/release-key.py" check >/dev/null 2>&1; then fail "a wrong fingerprint in the Turkish README"; fi
cat "$root/README.tr.kept" > "$repo/README.tr.md"
sed 's/`SHA256:./`SHA256:?/' "$repo/README.md" > "$root/README.changed"
cat "$root/README.changed" > "$repo/README.md"
if python3 -IB "$repo/scripts/release-key.py" check >/dev/null 2>&1; then fail "a wrong fingerprint in the README"; fi
mv "$repo/release-signers" "$root/set-aside.signers"
echo 'PASS  private key refused, wrong fingerprint found'

# Before the owner has chosen a key: the release installs, and it says what it is.
python3 -IB "$repo/scripts/distribute.py" "$root/dist" "$root/no-key" > "$root/key.log"
grep -Fq 'NOT SIGNED' "$root/key.log" || fail
KOVAN_ARCHIVE_DIR="$root/no-key" KOVAN_PREFIX="$root/prefix-no-key" /bin/sh "$root/no-key/install.sh" > "$root/no-key.log" 2>&1 \
    || { cat "$root/no-key.log" >&2; fail "no key"; }
[[ $(cat "$root/prefix-no-key/mark") == installed ]] || fail
grep -Fq 'NOT SIGNED' "$root/no-key.log" || fail "an unsigned release did not say so"
if grep -Fq 'NOT SIGNED' "$root/good.log"; then fail "a signed release was called unsigned"; fi
stays no-key "$key" 'no release key yet'
printf 'x' >> "$root/no-key/$archive"
if KOVAN_ARCHIVE_DIR="$root/no-key" KOVAN_PREFIX="$root/prefix-changed" /bin/sh "$root/no-key/install.sh" > "$root/no-key.log" 2>&1; then
    fail "an unsigned release with a changed archive was installed"
fi
[[ ! -e $root/prefix-changed ]] || fail
echo 'PASS  a release without a key installs, and says that it is not signed'
python3 -IB "$source/scripts/release-key.py" check
