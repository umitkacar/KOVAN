#!/usr/bin/env bash
# Sign the list of files of one assembled release (docs/distribution.md, release checklist step 3).
# Only the release owner runs it, on the computer that holds the key, from a checkout of the release commit:
#   bash scripts/sign-release.sh ~/.ssh/kovan-release target/distribution
# ssh-keygen gets the path of the key and asks for its passphrase. This script never reads, copies or prints the key.
# It publishes nothing. Its only output is SHA256SUMS.sig beside the list. A working folder with a copy of the list and
# of the signature stays in the temporary folder.
set -euo pipefail
die() { printf 'sign-release: %s\n' "$*" >&2; exit 1; }
[[ $# -eq 2 ]] || { sed -n '2,6p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd -P)
[[ -f $1 ]] || die "no such key file: $1"
key="$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")"
folder=$(cd "$2" && pwd -P) || die "no such folder: $2"
[[ $key != "$root"/* && $key != "$folder"/* ]] || die "keep the key outside of the source tree and of the release"
[[ -f $root/release-signers ]] || die "no release key yet: see scripts/release-key.py"
# Exactly one line, and the guides show the same key. A shell alone does not see an empty line at the end.
python3 -IB "$root/scripts/release-key.py" check || die "release-signers is not as scripts/release-key.py writes it"
signer=$(cat "$root/release-signers")
version=$(awk -F '"' '/^version = "/ {print $2; exit}' "$root/Cargo.toml")

cd "$folder"
[[ -f SHA256SUMS && ! -L SHA256SUMS ]] || die "no SHA256SUMS here: run make distribution first"
[[ ! -e SHA256SUMS.sig && ! -L SHA256SUMS.sig ]] || die "already signed: assemble into a fresh folder"
grep -Fqx "    version='$version'" install.sh || die "install.sh belongs to another version than this checkout ($version)"
grep -Fqx "    signer='$signer'" install.sh || die "install.sh does not hold the key of release-signers"

work=$(mktemp -d "${TMPDIR:-/tmp}/kovan-sign.XXXXXXXX")
cat SHA256SUMS > "$work/SHA256SUMS"
# The list is made by the assembler. A file that was changed, added or lost after it stops here. A folder that was changed
# as a whole, list and installer included, does not: assemble and sign on one computer, one right after the other.
listed=$(sed -E 's/^[0-9a-f]{64}  //' "$work/SHA256SUMS" | LC_ALL=C sort)
present=$(find . -mindepth 1 -maxdepth 1 ! -name SHA256SUMS | sed 's#^\./##' | LC_ALL=C sort)
[[ $listed == "$present" ]] || die "the list and the folder do not name the same files"
[[ -z $(find . -mindepth 1 -maxdepth 1 ! -type f) ]] || die "only regular files belong into a release"
if command -v sha256sum >/dev/null; then
    sha256sum --strict -c "$work/SHA256SUMS" || die "a file is not the one of the list"
else
    shasum -a 256 -c "$work/SHA256SUMS" || die "a file is not the one of the list"
fi

for target in Linux-x86_64 Darwin-arm64; do
    hash=$(awk -v name="kovan-$version-$target.tar.gz" '$2 == name {print $1}' "$work/SHA256SUMS")
    [[ $hash =~ ^[0-9a-f]{64}$ ]] && grep -Fqx "        $target) sha='$hash' ;;" install.sh \
        || die "install.sh and the list do not name the same archive for $target"
done

printf '\nSigning KOVAN %s, %s files\n' "$version" "$(wc -l < "$work/SHA256SUMS" | tr -d ' ')"
ssh-keygen -Y sign -f "$key" -n kovan-release "$work/SHA256SUMS" || die "not signed"
# The signature gets its place only when a user with the published key would accept it.
ssh-keygen -Y verify -f "$root/release-signers" -I kovan-release -n kovan-release \
    -s "$work/SHA256SUMS.sig" < SHA256SUMS || die "this is not the key of release-signers; nothing was written"
(set -o noclobber; umask 022; cat "$work/SHA256SUMS.sig" > SHA256SUMS.sig) || die "SHA256SUMS.sig is there already"
echo "Signed: $folder/SHA256SUMS.sig"
