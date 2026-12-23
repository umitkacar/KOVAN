#!/usr/bin/env bash
# A read-only disk image carrying exactly the verified native archive.
set -euo pipefail
[[ $(uname -s) == Darwin ]] || { echo 'Build the DMG on a Mac.' >&2; exit 2; }
out=${1:?build directory}
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
machine=$(uname -m)
# A shell under Rosetta calls an Apple Silicon Mac x86_64.
if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then machine=arm64; fi
name="kovan-$version-Darwin-$machine"
work=$(mktemp -d "$out/dmg.XXXXXX")
(cd "$out/dist" && shasum -a 256 -c "$name.tar.gz.sha256")
tar -xzf "$out/dist/$name.tar.gz" -C "$work"
root="$work/$name"
(cd "$root" && shasum -a 256 -c SHA256SUMS >/dev/null)
printf '%s\n' "KOVAN $version" "" "Open Install.command to install for your account." \
    "No administrator access is required." \
    "Then run ~/.local/bin/kovan doctor in Terminal." \
    "If macOS blocks this build, use the source installation instead." \
    "https://github.com/umitkacar/kovan-z/blob/main/docs/install.md" > "$root/Read me.txt"
[[ ! -e $out/dist/$name.dmg && ! -L $out/dist/$name.dmg ]] || {
    echo "Choose a fresh output directory for a new DMG." >&2
    exit 1
}
hdiutil create -quiet -format UDZO -fs HFS+ -volname "KOVAN $version" -srcfolder "$root" "$out/dist/$name.dmg"
hdiutil verify "$out/dist/$name.dmg"
(cd "$out/dist" && shasum -a 256 "$name.dmg" > "$name.dmg.sha256")
