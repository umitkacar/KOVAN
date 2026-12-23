#!/usr/bin/env bash
# Exercise the generated assets without publishing, changing shell files or contacting a registry.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
assets=$(cd "${1:?pass the assembled distribution directory}" && pwd -P)
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
source "$(dirname "$0")/test-root.sh"
test_root kovan-assets
export TMPDIR="$root" HOME="$root" XDG_STATE_HOME="$root/state"
if command -v sha256sum >/dev/null; then
    (cd "$assets" && sha256sum -c SHA256SUMS)
else
    (cd "$assets" && shasum -a 256 -c SHA256SUMS)
fi
export KOVAN_ARCHIVE_DIR="$assets" KOVAN_PREFIX="$root/local install"
# The bootstrap deliberately makes a fresh extraction directory. Keep
# the installed pair, but overwrite its bulky test-only duplicates with
# receipts once each bootstrap has verified and installed the archive.
machine=$(uname -m)
# A shell under Rosetta calls an Apple Silicon Mac x86_64.
if [[ $(uname -s) == Darwin && $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]]; then machine=arm64; fi
bundle="kovan-$version-$(uname -s)-$machine"
bootstrap() {
    local log=$1 cache item
    sh "$assets/install.sh" > "$log"
    cache=$(tail -1 "$log")
    cache=${cache#Installer cache: }
    [[ $cache == "$root"/kovan-install.???????? && ${cache%/*} == "$root" ]] || fail "unexpected cache"
    [[ -d $cache && ! -L $cache && -O $cache ]] || fail "unsafe installer cache"
    cmp "$cache/$bundle.tar.gz" "$assets/$bundle.tar.gz"
    cmp "$cache/$bundle/release/kovan" "$KOVAN_PREFIX/bin/kovan"
    cmp "$cache/$bundle/core/tmux" "$KOVAN_PREFIX/lib/kovan/tmux"
    for item in "$cache/$bundle.tar.gz" "$cache/$bundle/release/kovan" \
                "$cache/$bundle/core/tmux" "$cache/$bundle/licenses/Cargo-notices.txt"; do
        [[ -f $item && ! -L $item ]] || fail "unexpected fixture"
        printf 'Verified by %s\n' "$log" > "$item"
    done
}
# The slot keeps the last run's installation. Assets from a newer build would meet a conflict there, so refresh the
# pair and the notices that already exist from this archive first (refresh_pair never creates a file).
# A fresh extraction per run, so no file of an earlier archive can be compared; its bulky copies become receipts after.
if [[ -d $KOVAN_PREFIX ]]; then
    fresh=$(mktemp -d "$root/refresh.XXXXXXXX")
    tar -xzf "$assets/$bundle.tar.gz" -C "$fresh"
    refresh_pair "$fresh/$bundle/release/kovan" "$KOVAN_PREFIX" "$fresh/$bundle"
    for item in "$fresh/$bundle/release/kovan" "$fresh/$bundle/core/tmux"; do
        [[ -f $item && ! -L $item ]] || fail "unexpected fixture"
        printf 'Used to refresh the slot by %s\n' "${0##*/}" > "$item"
    done
fi
bootstrap "$root/first.log"
bootstrap "$root/repeat.log"
"$KOVAN_PREFIX/bin/kovan" check-up --smoke --json | jq -e '.ready' >/dev/null
echo 'PASS  pinned local bootstrap, repeat, smoke'
mkdir -p "$root/bad"
if [[ -e $assets/SHA256SUMS.sig ]]; then
    cat "$assets/SHA256SUMS" > "$root/bad/SHA256SUMS"
    cat "$assets/SHA256SUMS.sig" > "$root/bad/SHA256SUMS.sig"
fi
printf 'corrupted' > "$root/bad/kovan-$version-$(uname -s)-$machine.tar.gz"
if KOVAN_ARCHIVE_DIR="$root/bad" KOVAN_PREFIX="$root/rejected" sh "$assets/install.sh" > "$root/bad.log" 2>&1; then
    echo 'Unexpected success with wrong digest' >&2
    exit 1
fi
grep -q FAILED "$root/bad.log" || fail "refused for another reason than the digest"
[[ ! -e $root/rejected ]] || fail
echo 'PASS  corrupted archive refused before installation'
mkdir -p "$root/npm"
npm install --prefix "$root/npm" --no-audit --no-fund --ignore-scripts --no-bin-links --offline "$assets/kovan-$version.tgz"
cd "$root/npm"
node -e 'const p=require("./node_modules/kovan/package.json"); if (p.name!=="kovan" || p.bin.kovan!=="kovan.cjs") process.exit(1)'
node node_modules/kovan/kovan.cjs doctor --json --smoke | jq -e --arg v "$version" '.ready and .version==$v' >/dev/null
node node_modules/kovan/kovan.cjs --version
if node node_modules/kovan/kovan.cjs doctor --bad-option >/dev/null 2>&1; then exit 1; fi
echo 'PASS  offline npm package, native doctor and error propagation'
if command -v ruby >/dev/null; then ruby -c "$assets/kovan.rb"; fi
