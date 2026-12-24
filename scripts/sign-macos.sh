#!/usr/bin/env bash
# Build signed, notarized and stapled macOS assets for a release (docs/distribution.md, release checklist step 2).
# Run it on the release owner's Mac, from a clean checkout of the release commit:
#   bash scripts/sign-macos.sh "Developer ID Application: NAME (TEAMID)" NOTARY_PROFILE
# The identity must be in the login keychain (security find-identity -v -p codesigning). NOTARY_PROFILE is a name saved
# once with: xcrun notarytool store-credentials NOTARY_PROFILE. No credential is read, printed or stored by this script.
# Output: a fresh build directory whose dist/ holds the signed archive, the signed, notarized and stapled DMG and their
# .sha256 files. Copy those four files to the assembly host. The DMG goes to Apple's notary service; no release asset
# is published from here. The libevent of the release is built from its pinned source: LIBEVENT_ARCHIVE names the file, or it is
# downloaded. Its SHA-256 stands in scripts/build-libevent.sh.
set -euo pipefail
[[ $(uname -s) == Darwin ]] || { echo 'Run this on the Mac that holds the Developer ID identity.' >&2; exit 2; }
identity=${1:?pass the Developer ID Application identity}
profile=${2:?pass the notarytool keychain profile name}
# Standalone assignments: under set -e a failing Git call stops the script here (inside [[ ]] or echo it would not).
changes=$(git status --porcelain)
commit=$(git rev-parse HEAD)
[[ -z $changes ]] || { echo 'Use a clean checkout of the release commit.' >&2; exit 2; }
security find-identity -v -p codesigning | grep -F -- "\"$identity\"" >/dev/null \
    || { echo "Signing identity not found in the keychain: $identity" >&2; exit 2; }
xcrun notarytool history --keychain-profile "$profile" >/dev/null \
    || { echo "Notary profile does not work: $profile (see xcrun notarytool store-credentials)" >&2; exit 2; }

# A short TMPDIR: the package test starts tmux, whose socket path must stay under the macOS length limit.
export TMPDIR=/private/tmp CARGO_TARGET_DIR
CARGO_TARGET_DIR=$(mktemp -d "$TMPDIR/kovan-sign.XXXXXX")
out=$CARGO_TARGET_DIR
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
arch=$(uname -m)
# A shell under Rosetta calls an Apple Silicon Mac x86_64.
if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then arch=arm64; fi
name="kovan-$version-Darwin-$arch"
echo "Release commit $commit, version $version, build directory $out"

# One oldest macOS for both programs and for the libevent in them, and nobody has to remember it.
MACOSX_DEPLOYMENT_TARGET=$(cat scripts/macos-target)
export MACOSX_DEPLOYMENT_TARGET
libevent=${LIBEVENT_ARCHIVE:-}
if [[ -z $libevent ]]; then
    libevent="$out/libevent.tar.gz"
    echo "Downloading the source of libevent from github.com, about 1 MB. To give the file yourself, stop here and set LIBEVENT_ARCHIVE."
    curl -fsSL --proto '=https' -o "$libevent" "$(sed -n 's/^# \(https:.*libevent.*\.tar\.gz\)$/\1/p' scripts/build-libevent.sh)"
fi
bash scripts/build-libevent.sh "$libevent" "$out/libevent"
export KOVAN_LIBEVENT="$out/libevent"
make rust
bash scripts/check-macos-target.sh "$out/release/kovan" "$out/core/tmux"
for exe in "$out/release/kovan" "$out/core/tmux"; do
    codesign --force --options runtime --timestamp --sign "$identity" "$exe"
    codesign --verify --strict --verbose=2 "$exe"
done
# Package the signed binaries directly: make package would run the build step again.
python3 -IB scripts/package.py "$out" package
bash tests/package.sh "$out"
for exe in "$out/release/kovan" "$out/core/tmux"; do
    codesign --verify --strict "$exe"
done

bash scripts/dmg.sh "$out"
dmg="$out/dist/$name.dmg"
codesign --force --timestamp --sign "$identity" "$dmg"
xcrun notarytool submit "$dmg" --keychain-profile "$profile" --wait
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
hdiutil verify "$dmg"
(cd "$out/dist" && shasum -a 256 "$name.dmg" > "$name.dmg.sha256" \
    && shasum -a 256 -c "$name.dmg.sha256" "$name.tar.gz.sha256")
echo "Signed assets in $out/dist:"
(cd "$out/dist" && shasum -a 256 "$name.tar.gz" "$name.dmg")
