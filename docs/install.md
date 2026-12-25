[KOVAN](../README.md) / [Getting started](getting-started.md) · [Türkçe](tr/install.md)

Installing for the first time? [From zero](from-zero.md) takes you there line by line. This page has every way and every detail.

# Install KOVAN

Use a regular terminal outside tmux. You can try the demo without a model account.

| What you have | How to install | What you need |
| --- | --- | --- |
| A source checkout on Ubuntu or macOS | `bash Install.command` | Rust and native build tools |
| macOS checkout with [iTerm2 preview](iterm2.md#install-with-one-command) | `KOVAN_ITERM2=1 bash Install.command` | Also installs an iTerm2 AutoLaunch entry and Python dependencies |
| A matching native archive | Extract it and run `bash Install.command` | Runtime libraries for the build host |
| A local Ubuntu package | Install the `.deb` with APT | Administrator access on the target machine |

The source installer is available in this repository. The package targets below build local artifacts. Check [GitHub Releases](https://github.com/umitkacar/kovan-z/releases) for published files before relying on a downloadable binary.

[Native package availability](distribution.md) · [Run a check-up](cli.md#doctor-and-check-up)

## Install from source

After installing the prerequisites below, run `bash Install.command` in your checkout or use the [source bootstrap](../install.sh). The bootstrap downloads [0.9.0-alpha.9 at 802b4fec](https://github.com/umitkacar/kovan-z/commit/802b4fec48e156c25094ff74d7e460621f41ab31), checks the archive SHA-256 and installs under `~/.local`. This path requires the build toolchain. It runs a script fetched from the repository, so inspect the script first if you prefer. The installer never edits your shell profile or overwrites an unrelated installation.

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
```

The command checks the toolchain before downloading, then runs `doctor --smoke`
on the installed binary. On a fresh account the executable is
`~/.local/bin/kovan`. If the default client or bundled core is already present,
the installer selects `~/.local/kovan-<revision>/bin/kovan` instead. Use the
absolute path printed at the end. The old command, operator permissions and
shell profile stay unchanged. To choose a specific location, set
`KOVAN_PREFIX` for `sh` on the right side of the pipe. The installer stops on
a checksum mismatch or conflicting files in an explicit prefix.

**Ubuntu 24.04.** Install Git, Rust 1.89+ with Cargo, and the build dependencies. The Rust of Ubuntu 24.04 is older than 1.89; the [Rust installer](https://rustup.rs/) gives a current one.

```sh
sudo apt update && sudo apt install git curl build-essential pkg-config bison libevent-dev libncurses-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

Press Enter when it asks.

**macOS.** Use Xcode Command Line Tools and a native toolchain. If `brew` is missing, install [Homebrew](https://brew.sh) first. Skip `rust` if a compatible toolchain is already installed.

```sh
xcode-select --install
brew install rust pkgconf bison libevent
```

On a Mac that has these packages already, `brew install` also upgrades them and everything that depends on them. If you would rather not, skip the second line: the installer names any tool that is missing, and you add only that one.

**Both platforms.** From a clean directory, run the following commands. For an existing checkout, start with the installer.

If the shell cannot find Cargo or rustc, the installer checks `$CARGO_HOME/bin` (by default `~/.cargo/bin`). This adjustment lasts only for the installer. On macOS the source build uses the static libevent archive supplied by Homebrew. The packaged core uses system libraries at runtime.

```sh
git clone --depth 1 https://github.com/umitkacar/kovan-z.git
cd kovan-z
bash Install.command
"$HOME/.local/bin/kovan" demo
```

The [installer](../Install.command) checks the bundled tmux sources, fetches locked Rust dependencies, builds the pair and installs it under `~/.local`. With a populated cache, use `CARGO_NET_OFFLINE=true bash Install.command`. If you want the short command in the current shell, run `export PATH="$HOME/.local/bin:$PATH"`. No shell files are edited.

To keep another version intact, specify a fresh absolute prefix, for example `bash Install.command "$HOME/.local/kovan-09"`. The 0.9.0-alpha.10 checkout installer can continue an interrupted copy. Run the same installer again: it completes a file at its own target path when all bytes of that file equal the start of the file that belongs there. Every other different file is refused, an empty one too. Use `"$HOME/.local/kovan-09/bin/kovan" --version` to check which copy you are running.

## Check the signature

A release has a list of its files, `SHA256SUMS`, and the owner's signature of that list, `SHA256SUMS.sig`. Together they show that the files are the ones the owner released. Take the key from this repository and not from the place of the download. `ssh-keygen` is part of macOS; on Ubuntu it comes with `openssh-client`.

<!-- release-key -->
The key has the fingerprint `SHA256:Dbc3BOto8JBui3lET8jj9AwXvwK+PLCUwjLO1ZLzh+o`. In the folder with the downloaded files:

```sh
printf '%s\n' 'kovan-release namespaces="kovan-release" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHnFabB+ffgSQRfL9tstxwWZcJf+cxfQBt/PCAbAYR34' > kovan-signers
ssh-keygen -Y verify -f kovan-signers -I kovan-release -n kovan-release -s SHA256SUMS.sig < SHA256SUMS &&
  shasum -a 256 --ignore-missing -c SHA256SUMS
```

Expected: `Good "kovan-release" signature`, and `OK` behind each file that you downloaded. Anything else: do not install. A file without a line of its own is not part of the release. Look at the version in the file names, too: an older release has a good signature as well.
<!-- /release-key -->

The `install.sh` of a release makes the same check before it installs anything. It cannot vouch for itself, so check it here first if you did not get it from this repository. The [source bootstrap](../install.sh) builds from a pinned revision and does not use the signature.

## Install a native archive

Match the OS, processor and runtime libraries. The Mac package is for Apple Silicon. Since 0.9.0-alpha.9 it is built for macOS 14 or newer, and it was tried on 26 only; 0.9.0-alpha.8 needs macOS 26. Keep the archive and its matching SHA-256 file together. Verify the checksum against a trusted source. The checksum detects corruption and does not authenticate the publisher.

```sh
name="kovan-0.9.0-alpha.10-$(uname -s)-$(uname -m)"
shasum -a 256 -c "$name.tar.gz.sha256" &&
  tar -xzf "$name.tar.gz" &&
  bash "$name/Install.command"
```

If another KOVAN stands in `~/.local` already, it stays as it is, and its open sessions go on. The new one goes to `~/.local/kovan-VERSION`, and the last line of the installer names it.

**On a Mac, after a download with a browser,** macOS may ask whether `tmux` and `kovan` may be opened, once for each. Choose **Open**. The installer waits for that answer. A download with `curl` carries no such mark, and nothing is asked.

On Linux, `sha256sum -c` also works. The archive installer verifies the platform and file hashes before installing. It requires no compiler, Rust, Cargo or network. The binaries dynamically link to system libraries. On macOS use the Apple Silicon archive. On Ubuntu install the runtime packages matching the build host, or use the Debian package to resolve dependencies automatically. To run in place, keep the extracted folder together and use `"$name/release/kovan" demo`.

## Install a local Ubuntu package

For the amd64 alpha build on Ubuntu 24.04, run these commands in the package directory. Use the actual filenames for other builds.

```sh
file=kovan_0.9.0-alpha.10-1_amd64.deb
sha256sum -c "$file.sha256" &&
  sudo apt install "./$file"
/usr/bin/kovan --version
/usr/bin/kovan demo
```

APT manages `/usr/bin/kovan`, `/usr/lib/kovan/tmux` and notices in `/usr/share/doc/kovan`. A previous user install earlier on PATH can take precedence. Check with `command -v kovan`. The package leaves the system tmux command alone.

## Update from an older version

The one command and `Install.command` never replace a program that is there. The one command puts the new version beside it, and the word `kovan` goes on starting the older one. To change over, put the older program aside and the new one in its place. Nothing has to be closed: agents, shells and the tmux server run on, and your records in `~/.local/state/kovan/` stay where they are.

1. Run the [one command](#install-from-source). Its last line names the new folder, `~/.local/kovan-REVISION`. Put it into the first line here. Both files are copied before anything is moved, so a wrong name or a full disk leaves the older version as it is, and a second run changes nothing:

   ```sh
   new="$HOME/.local/kovan-REVISION"
   old="$HOME/.local/kovan-before"
   bin="$HOME/.local/bin" lib="$HOME/.local/lib/kovan"
   "$new/bin/kovan" --version && ! cmp -s "$new/bin/kovan" "$bin/kovan" && mkdir -p "$old/bin" "$old/lib/kovan" &&
     cp "$new/bin/kovan" "$bin/kovan.new" && cp "$new/lib/kovan/tmux" "$lib/tmux.new" &&
     mv "$lib/tmux" "$old/lib/kovan/tmux" && mv "$lib/tmux.new" "$lib/tmux" &&
     mv "$bin/kovan" "$old/bin/kovan" && mv "$bin/kovan.new" "$bin/kovan"
   "$bin/kovan" --version
   ```

   The last line has to show the new version. If it shows the older one, nothing was changed, and a message above it says why.

2. A sidebar or desk that is open is still the older program. Press **q** in it and open it again, for a sidebar with `kovan open`.
3. To go back, start `~/.local/kovan-before/bin/kovan`, or move its two files back in the same way. That folder holds one version, the last one that you put aside. When you no longer want it, delete `~/.local/kovan-before/`, and `~/.local/kovan-REVISION/` too.

`machine-operator.toml` and `activity.toml` lie in `~/.local/lib/kovan/`. They stay there, and only a program in `~/.local` reads them. With the Ubuntu package, install the newer `.deb` over the older one instead.

### The Ubuntu package and a copy of your own

The one command does not look for the package. With both on the computer, `kovan` starts the one that comes first on PATH, and on Ubuntu that is `~/.local/bin`. An update of the package then changes nothing that you see. Ask which ones are there:

```sh
type -a kovan
/usr/bin/kovan --version
```

- `type -a kovan`: the first line is the one that starts

Both work on the same sessions and the same records, so you can change over with a session open. To use the package, put your own copy aside:

```sh
old="$HOME/.local/kovan-before"
mkdir -p "$old/bin" "$old/lib/kovan" &&
  mv "$HOME/.local/bin/kovan" "$old/bin/kovan" &&
  mv "$HOME/.local/lib/kovan/tmux" "$old/lib/kovan/tmux"
hash -r
kovan --version
```

- `hash -r`: a terminal that is open still looks in the old place

The package does not read `~/.local/lib/kovan/machine-operator.toml` or `activity.toml` there. To use your own copy instead, run `sudo apt remove kovan`.

## Remove KOVAN

KOVAN has no background service and does not edit your shell profile. Removing it means closing its sessions and deleting its files.

1. **Finish your work.** Closing a session ends the agents and shells in it. `kovan start` and `kovan demo` each use a tmux server of their own, named `kovan` and `kovan-demo`. See what is still open:

   ```sh
   core="$HOME/.local/lib/kovan/tmux"
   "$core" -L kovan list-sessions
   "$core" -L kovan-demo list-sessions
   ```

   With the Ubuntu package the first line is `core=/usr/lib/kovan/tmux`.

   `error connecting to` or `no server running on` means that nothing is open there. A demo that you left with **Ctrl-b d** is still open.

   The next lines end every session on the servers named `kovan` and `kovan-demo`, also those of another KOVAN on this computer. Look at `list-sessions` first. Then close what is listed:

   ```sh
   "$core" -L kovan kill-server
   "$core" -L kovan-demo kill-server
   ```

   Do this before step 2, because step 2 deletes the program it needs. Sessions you opened with your own tmux are not affected. Close a KOVAN sidebar there with **q**.

2. **Delete the program.** For the default prefix these are all its files. With another prefix, replace `~/.local`.

   | Path | Contents |
   | --- | --- |
   | `~/.local/bin/kovan` | The client |
   | `~/.local/lib/kovan/` | The tmux core, and `machine-operator.toml` or `activity.toml` if you created them |
   | `~/.local/share/doc/kovan/` | Licenses and notices |

   The source installer keeps an existing copy and may have added `~/.local/kovan-REVISION/`. That folder holds one complete installation. For the Ubuntu package run `sudo apt remove kovan` instead. On macOS with the iTerm2 preview, first run its own [uninstall command](iterm2.md). It takes the AutoLaunch entry away.

3. **Decide about your records.** `~/.local/state/kovan/` (or `$XDG_STATE_HOME/kovan/`) holds handoff notes, Flow records and saved workspace layouts with folder paths and window names. An upgrade needs them. Delete the folder only if you no longer want them.

4. **Clear what is left over.** The installers keep their download in a folder named `kovan-install.*` or `kovan-source.*` in your temporary directory. `~/.cache/kovan/` holds only empty lock folders.

## Build and verify packages

Run on the target OS and CPU. Add Python 3.9+ and jq to the source prerequisites. On Ubuntu, `make check-deb` also needs `dpkg-dev`, `binutils` and the GNU core utilities. Use a clean native checkout, without cross-compilation overrides.

```sh
cargo fetch --locked
make check-package
make check-deb
```

- `make check-package`: build and test the native archive
- `make check-deb`: Ubuntu only, also build and test the Debian package

Use `make package` or `make deb` for packaging alone. Each output in `target/dist/` has a separate SHA-256 file. The packages hold the time of the commit and not that of the build, so a second package from the same executables is the same file, byte for byte (set `SOURCE_DATE_EPOCH` for another time). The [package builder](../scripts/package.py) includes the Rust program, tmux core, notices and dependency licenses. [Package tests](../tests/package.sh) exercise a disposable tmux server and install under a temporary home. Debian validation extracts files without changing the host package database.

Ubuntu 24.04 x86-64 and macOS 26.6.2 arm64 were used for native package tests. The Mac test included a read-only DMG installation. The Mac package of 0.9.0-alpha.8 is signed with a Developer ID and notarized by Apple. A separate Mac without developer tools, a macOS older than 26 and an Intel Mac remain unverified. See [distribution and health checks](distribution.md).
