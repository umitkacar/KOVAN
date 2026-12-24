[KOVAN](../README.md) / [Install](install.md) / [Doctor](cli.md#doctor-and-check-up)

# Native distribution

A release contains the KOVAN client and its own tmux core. The native builds support Ubuntu 24.04 x86-64 with glibc and Apple Silicon macOS. Linux still uses system libraries including libtinfo. The Mac build links libevent into tmux and uses the system curses library. A signed Mac release is built for the oldest macOS that `scripts/macos-target` names, with a libevent from its pinned source. `scripts/check-macos-target.sh` stops the release when one part was built for a newer macOS or wants a function that Apple's headers give to a newer one only. That is no trial on that macOS: [Install](install.md) says on which one it was tried.

## Which path should I use?

| Method | Intended entry point | Availability |
| --- | --- | --- |
| Source | `bash Install.command` | Available in this checkout |
| Local archive | Extract and run `bash Install.command` inside | Requires the matching native archive |
| Ubuntu | Install the local amd64 `.deb` | Requires the Debian artifact |
| Mac | Open the arm64 `.dmg` and double-click `Install.command` | Requires the disk image. Check developer signing before distribution |
| npm | `npx kovan@latest` | Planned. Verify the npm publisher and repository before using the name |
| Homebrew | `brew install umitkacar/tap/kovan` | Planned. Requires the published tap and both hosted archives |
| Shell | Release-specific `install.sh` served over HTTPS | Requires the generated installer and both hosted archives |

Use the [release list](https://github.com/umitkacar/kovan-z/releases) to check what is actually published. An unpublished package name can be claimed by someone else. Do not run an unverified npm package, tap or domain. Until publication use the [source instructions](install.md#install-from-source).

## Check an installation

```sh
kovan doctor
kovan check-up --smoke
kovan doctor --json
```

The default check is offline. It reads the bundled core version and reports which tools are available on PATH. It never runs a provider, reads credentials or inspects your terminal contents. The JSON report omits local paths and is suitable for sharing after review. Use the human report locally to spot another copy of KOVAN taking precedence.

The optional smoke test opens a private, temporary tmux session, reads the pane status and closes it. It leaves existing sessions alone. A terminal is needed for the interactive workspace. The checks do not authenticate CLI accounts, prove model readiness, or test SSH connectivity.

## Build the native artifacts

Use a fresh checkout on each target and the same revision. Prepare the [build dependencies](install.md#install-from-source) and the Cargo cache on both hosts.

```sh
export KOVAN_BUILD_REVISION="$(git rev-parse HEAD)"
export KOVAN_BUILD_ID="2026.12.19-1"
cargo fetch --locked
```

`KOVAN_BUILD_ID` is optional. It tells two builds of one revision apart in `kovan --version`.

- Ubuntu builders need Python 3, jq, dpkg-dev and binutils. Run `make check-deb`. Set `KOVAN_LIBEVENT_NOTICE` if your system stores the matching libevent copyright file elsewhere.
- On Apple Silicon run `make check-package dmg`. The image uses the verified archive contents. The build refuses to replace an existing image. Verify with `hdiutil verify`, mount read-only and test a fresh prefix before approval.
- Assemble the two native archives, the disk image, the Debian package and their four adjacent `.sha256` files in one `target/dist` directory. Only accept inputs from the builders you control.

```sh
make distribution
bash scripts/sign-release.sh ~/.ssh/kovan-release target/distribution
bash tests/distribution.sh "$PWD/target/distribution"
```

Signing is for the owner of the release.

Use a fresh output folder for every assembly. The [assembler](../scripts/distribute.py) checks both native payload manifests, platform labels, notices, lockfiles, and outer checksums. It creates a self-contained npm tarball with both native pairs and no installation hooks, a Homebrew formula with archive hashes, a pinned shell installer, and a SHA-256 inventory. It never publishes or signs. With the public release key in `release-signers` the installer demands a signature; without one it says that the release is not signed. The test uses a local package with npm scripts and binary linking disabled, invokes its entry point, repeats the shell install, and refuses a corrupted archive. It requires Node 18+, npm and jq.

To install offline from a signed distribution directory with the installer, the native archive, `SHA256SUMS` and `SHA256SUMS.sig`, use an empty prefix:

```sh
KOVAN_ARCHIVE_DIR="$PWD" KOVAN_PREFIX="$HOME/.local/kovan-preview" sh ./install.sh
"$HOME/.local/kovan-preview/bin/kovan" check-up --smoke
```

## Release checklist

1. Confirm the candidate revision, binary versions and target architectures. Test clean hosts, including an Apple Silicon Mac without developer dependencies.
2. For public Mac distribution, sign the binaries with an authorized Developer ID identity before assembly (`bash scripts/sign-macos.sh "Developer ID Application: NAME (TEAMID)" NOTARY_PROFILE` on the release owner's Mac does this whole step in one run). Rebuild and verify the archive and DMG. Complete notarization and stapling, refresh the digest of the final image, then assemble again. A checksum alone does not establish publisher identity.
3. The release owner signs the final `SHA256SUMS` with `bash scripts/sign-release.sh ~/.ssh/kovan-release target/distribution`. The script first checks every file against the list, and it writes the signature only when it matches `release-signers`. Assemble and sign on one computer, one right after the other: the script cannot see that a folder was exchanged as a whole. Sign last: a file that changes afterwards needs a new assembly and a new signature. Then run `bash tests/distribution.sh "$PWD/target/distribution"`. Never place the private key in the source tree.
4. Publish only approved assets for the exact version. Check the package name and ownership on npm before setting a public tag. Verify the tap formula against the downloaded archives. Test the public commands again from fresh environments before marking them available.

## Release key

The key signs releases of KOVAN and nothing else. The owner makes it once, with a passphrase, and keeps the private half:

```sh
ssh-keygen -t ed25519 -C "KOVAN release" -f ~/.ssh/kovan-release
python3 -IB scripts/release-key.py set ~/.ssh/kovan-release.pub
```

The second command writes the public half into `release-signers`, the README and the install guide. `make check-signature` tests the whole chain with keys made for the test.

Homebrew and npm do not check this signature. Say so in the guide when one of them is published.

If the key is lost or stolen, make a new one, run the second command again and announce the new fingerprint. An SSH key has no revocation that reaches users by itself: a copy of the old installer goes on accepting the old key.
