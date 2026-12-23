"""Assemble two locally verified archives into release assets. Never publish or sign."""
import argparse
import hashlib
import io
import json
import re
import stat
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("Linux-x86_64", "Darwin-arm64")
VERSION = re.search(r'^version = "([0-9][a-zA-Z0-9.+-]*)"$',
                    (ROOT / "Cargo.toml").read_text(), re.M)[1]
# One line as `ssh-keygen -Y verify` reads it. Only the public half of the key.
SIGNER = re.compile(r'kovan-release namespaces="kovan-release" ssh-ed25519 [A-Za-z0-9+/]+=*\n')
BASE = f"https://github.com/umitkacar/kovan-z/releases/download/v{VERSION}"


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def regular(path):
    require(stat.S_ISREG(path.lstat().st_mode), f"Regular file required: {path.name}")
    return path.read_bytes()


def read_asset(folder, name):
    archive = folder / name
    actual = checksum(regular(archive))
    expected = (folder / (name + ".sha256")).read_text().split()
    require(expected == [actual, name], f"Checksum mismatch: {name}")
    return actual


def payload(folder, platform):
    stem = f"kovan-{VERSION}-{platform}"
    digest = read_asset(folder, stem + ".tar.gz")
    files = {}
    with tarfile.open(folder / (stem + ".tar.gz"), "r:gz") as archive:
        for item in archive:
            key = item.name.removeprefix(stem + "/")
            require(item.name == stem + "/" + key and item.isfile()
                    and all(p not in ("", ".", "..") for p in key.split("/"))
                    and item.size < 64 * 1024 * 1024 and key not in files,
                    "Unexpected archive member")
            files[key] = archive.extractfile(item).read()
    manifest = files.pop("SHA256SUMS").decode().splitlines()
    require(sorted(manifest) == sorted(f"{checksum(v)}  {k}" for k, v in files.items()),
            "Archive manifest mismatch")
    require(files["PLATFORM"].decode().strip() == platform, "Unexpected target")
    for file in ("Cargo.toml", "Cargo.lock", "LICENSE", "NOTICE", "Install.command", "scripts/install.sh"):
        require(files[file] == (ROOT / file).read_bytes(), f"Archive mismatch: {file}")
    for file in ("release/kovan", "core/tmux", "core/libevent-COPYING", "licenses/Cargo-notices.txt"):
        require(files.get(file), f"Missing payload: {file}")
    return digest, files


def npm(targets, dest):
    package = {
        "name": "kovan", "version": VERSION,
        "description": "One tmux workspace for your coding agents",
        "license": "Apache-2.0", "engines": {"node": ">=18"},
        "os": ["linux", "darwin"], "cpu": ["x64", "arm64"],
        "repository": {"type": "git", "url": "git+https://github.com/umitkacar/kovan-z.git"},
        "bin": {"kovan": "kovan.cjs"},
    }
    content = {"package.json": (json.dumps(package, indent=2) + "\n").encode(),
               "kovan.cjs": (ROOT / "scripts/kovan.cjs").read_bytes(),
               "README.md": (ROOT / "docs/install.md").read_bytes()}
    for target, files in targets.items():
        for path, data in files.items():
            if path in ("LICENSE", "NOTICE", "THIRD_PARTY.md"):
                content[path] = data
            elif path in ("release/kovan", "core/tmux", "core/libevent-COPYING") or path.startswith("licenses/"):
                content[f"native/{target}/{path}"] = data
    with tarfile.open(dest / f"kovan-{VERSION}.tgz", "x:gz") as tar:
        for key, data in content.items():
            entry = tarfile.TarInfo("package/" + key)
            entry.size = len(data)
            entry.mode = 0o755 if key.endswith(("/tmux", "/kovan", ".cjs")) else 0o644
            tar.addfile(entry, io.BytesIO(data))


def formula(digests):
    return f'''class Kovan < Formula
  desc "Local tmux workspace for coding agents"
  homepage "https://github.com/umitkacar/kovan-z"
  version "{VERSION}"
  license "Apache-2.0"

  on_macos do
    depends_on arch: :arm64
    url "{BASE}/kovan-{VERSION}-Darwin-arm64.tar.gz"
    sha256 "{digests["Darwin-arm64"]}"
  end

  on_linux do
    depends_on arch: :x86_64
    url "{BASE}/kovan-{VERSION}-Linux-x86_64.tar.gz"
    sha256 "{digests["Linux-x86_64"]}"
  end

  def install
    bin.install "release/kovan"
    (lib/"kovan").install "core/tmux"
    doc.install "NOTICE", "LICENSE", "THIRD_PARTY.md", "licenses", "core/libevent-COPYING"
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/kovan --version")
    assert_match '"ready":true', shell_output("#{{bin}}/kovan doctor --json")
  end
end
'''


def release_signer():
    """The public release key, or nothing while the owner has not chosen one."""
    path = ROOT / "release-signers"
    if not path.exists() and not path.is_symlink():
        return ""
    line = regular(path).decode()
    require(SIGNER.fullmatch(line), "release-signers must hold one line with the public release key")
    return line.strip()


def installer(digests, signer):
    shell = regular(ROOT / "scripts/bootstrap.sh").decode()
    for mark, value in (("@VERSION@", VERSION), ("@LINUX@", digests["Linux-x86_64"]),
                        ("@DARWIN@", digests["Darwin-arm64"]), ("@SIGNER@", signer)):
        require(shell.count(mark) == 1, f"Expected one {mark} in bootstrap.sh")
        shell = shell.replace(mark, value)
    return shell


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    signer = release_signer()
    digests, targets = {}, {}
    for target in TARGETS:
        digests[target], targets[target] = payload(args.archives, target)
    names = [f"kovan-{VERSION}-{t}.tar.gz" for t in TARGETS]
    names += [f"kovan-{VERSION}-Darwin-arm64.dmg", f"kovan_{VERSION}-1_amd64.deb"]
    pins = {name: read_asset(args.archives, name) for name in names}
    require(regular(args.archives / names[2])[-512:-508] == b"koly", "Expected a UDIF disk image")
    require(regular(args.archives / names[3]).startswith(b"!<arch>\n"), "Expected a Debian archive")
    dest = args.destination
    dest.mkdir(parents=True, exist_ok=False)
    npm(targets, dest)
    (dest / "kovan.rb").write_text(formula(digests))
    (dest / "install.sh").write_text(installer(digests, signer))
    (dest / "install.sh").chmod(0o755)
    for name in names:
        data = regular(args.archives / name)
        require(checksum(data) == pins[name], f"Source changed during packaging: {name}")
        (dest / name).write_bytes(data)
        (dest / (name + ".sha256")).write_text(f"{pins[name]}  {name}\n")
    manifest = "".join(f"{checksum(path.read_bytes())}  {path.name}\n" for path in sorted(dest.iterdir()))
    (dest / "SHA256SUMS").write_text(manifest)
    print(f"KOVAN {VERSION} unsigned candidates in {dest}")
    print(f"Next: bash scripts/sign-release.sh KEY {dest}" if signer else
          "NOT SIGNED: there is no release key, and install.sh says so (scripts/release-key.py)")


if __name__ == "__main__":
    main()
