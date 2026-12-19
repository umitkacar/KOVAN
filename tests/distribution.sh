#!/usr/bin/env bash
# Exercise the generated assets without publishing, changing shell files or contacting a registry.
set -euo pipefail
fail() { printf 'FAIL %s:%s %s\n' "${0##*/}" "${BASH_LINENO[0]}" "$*" >&2; exit 1; }
unset TMUX TMUX_PANE KOVAN_ACTIVITY_FILE
assets=$(cd "${1:?pass the assembled distribution directory}" && pwd -P)
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
root=$(mktemp -d /tmp/kovan-assets.XXXXXX)
export TMPDIR="$root" XDG_STATE_HOME="$root/state"
if command -v sha256sum >/dev/null; then
    (cd "$assets" && sha256sum -c SHA256SUMS)
else
    (cd "$assets" && shasum -a 256 -c SHA256SUMS)
fi
export KOVAN_ARCHIVE_DIR="$assets" KOVAN_PREFIX="$root/local install"
sh "$assets/install.sh" > "$root/first.log"
sh "$assets/install.sh" > "$root/repeat.log"
"$KOVAN_PREFIX/bin/kovan" check-up --smoke --json | jq -e '.ready' >/dev/null
echo 'PASS  pinned local bootstrap, repeat, smoke'
mkdir "$root/bad"
printf 'corrupted' > "$root/bad/kovan-$version-$(uname -s)-$(uname -m).tar.gz"
if KOVAN_ARCHIVE_DIR="$root/bad" KOVAN_PREFIX="$root/rejected" sh "$assets/install.sh" > "$root/bad.log" 2>&1; then
    echo 'Unexpected success with wrong digest' >&2
    exit 1
fi
[[ ! -e $root/rejected ]] || fail
echo 'PASS  corrupted archive refused before installation'
mkdir "$root/npm"
npm install --prefix "$root/npm" --no-audit --no-fund --ignore-scripts --no-bin-links --offline "$assets/kovan-$version.tgz"
cd "$root/npm"
node -e 'const p=require("./node_modules/kovan/package.json"); if (p.name!=="kovan" || p.bin.kovan!=="kovan.cjs") process.exit(1)'
node node_modules/kovan/kovan.cjs doctor --json --smoke | jq -e --arg v "$version" '.ready and .version==$v' >/dev/null
node node_modules/kovan/kovan.cjs --version
if node node_modules/kovan/kovan.cjs doctor --bad-option >/dev/null 2>&1; then exit 1; fi
echo 'PASS  offline npm package, native doctor and error propagation'
if command -v ruby >/dev/null; then ruby -c "$assets/kovan.rb"; fi
