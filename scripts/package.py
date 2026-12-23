"""Build native KOVAN archives and Debian packages without root or network access."""
import argparse
import gzip
import hashlib
import io
import json
import os
import platform
import re
import stat
import subprocess
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def output(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def regular(path):
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError(f"Expected a regular file at {path}")
    return path.read_bytes()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def moment():
    """The time inside the packages: that of the commit and not of the build, so that a second build gives the same files."""
    value = os.environ.get("SOURCE_DATE_EPOCH", "")
    if not value and (ROOT / ".git").exists():
        value = output("git", "log", "-1", "--format=%ct")
    if not re.fullmatch("[0-9]{0,12}", value):
        raise ValueError("SOURCE_DATE_EPOCH is a number of seconds")
    return value or "0"


def notices():
    host = next(line.split()[1] for line in output("rustc", "-vV").splitlines()
                if line.startswith("host:"))
    graph = json.loads(output("cargo", "metadata", "--offline", "--locked",
                              "--format-version", "1", "--filter-platform", host))
    text = bytearray()
    for pkg in sorted(graph["packages"], key=lambda p: (p["name"], p["version"])):
        if pkg["id"] == graph["resolve"]["root"]:
            continue
        path = Path(pkg["manifest_path"]).parent
        files = [p for p in sorted(path.iterdir()) if p.name.upper().startswith(
            ("LICENSE", "LICENCE", "COPYING", "NOTICE")) and p.is_file()]
        if not files:
            raise ValueError(f"Missing license text for {pkg['name']}")
        text.extend(f"\n=== {pkg['name']} {pkg['version']} ===\n".encode())
        for file in files:
            text.extend(f"\n--- {file.name} ---\n".encode())
            text.extend(regular(file))
    return bytes(text)


def archive(out, work, version, machine, credits):
    name = f"kovan-{version}-{machine}"
    paths = ["Cargo.toml", "Cargo.lock", "Install.command", "LICENSE", "NOTICE",
             "THIRD_PARTY.md", "vendor/tmux/COPYING", "scripts/install.sh"]
    paths.extend(str(p.relative_to(ROOT)) for p in sorted((ROOT / "licenses").iterdir()))
    data = {key: regular(ROOT / key) for key in paths}
    data["licenses/Cargo-notices.txt"] = credits
    data["PLATFORM"] = f"{machine}\n".encode()
    data["release/kovan"] = regular(out / "release/kovan")
    data["core/tmux"] = regular(out / "core/tmux")
    data["core/libevent-COPYING"] = regular(out / "core/libevent-COPYING")
    data["SHA256SUMS"] = "".join(f"{digest(blob)}  {key}\n"
                                 for key, blob in data.items()).encode()
    result = work / f"{name}.tar.gz"
    with result.open("wb") as raw, gzip.GzipFile("", "wb", fileobj=raw, mtime=0) as packed, \
            tarfile.open(fileobj=packed, mode="w") as package:
        for key, blob in data.items():
            entry = tarfile.TarInfo(f"{name}/{key}")
            entry.mode = 0o755 if key in {"Install.command", "release/kovan", "core/tmux"} else 0o644
            entry.size = len(blob)
            package.addfile(entry, io.BytesIO(blob))
    return result


def deb(out, work, version, credits):
    arch = output("dpkg", "--print-architecture")
    deb_version = version.replace("-", "~", 1) + "-1"
    root = work / "debian/kovan"
    prefix = root / "usr"
    doc = prefix / "share/doc/kovan"
    for key in ("LICENSE", "NOTICE", "THIRD_PARTY.md", "vendor/tmux/COPYING",
                *(str(p.relative_to(ROOT)) for p in (ROOT / "licenses").iterdir())):
        target = doc / version / key
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(regular(ROOT / key))
    for source, target in ((out / "release/kovan", prefix / "bin/kovan"),
                           (out / "core/tmux", prefix / "lib/kovan/tmux")):
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(regular(source))
        target.chmod(0o755)
    (doc / "copyright").write_bytes(b"\n".join([
        regular(ROOT / "NOTICE"), regular(ROOT / "LICENSE"),
        regular(ROOT / "vendor/tmux/COPYING"), regular(out / "core/libevent-COPYING"), credits]))
    (root / "DEBIAN").mkdir()
    (work / "debian/control").write_text(
        "Source: kovan\n\nPackage: kovan\nArchitecture: any\n")
    deps = output("dpkg-shlibdeps", "-O", "debian/kovan/usr/bin/kovan",
                  "debian/kovan/usr/lib/kovan/tmux", cwd=work)
    if not deps.startswith("shlibs:Depends=") or "\n" in deps:
        raise ValueError("Cannot determine native library dependencies")
    (root / "DEBIAN/control").write_text(f"""Package: kovan
Version: {deb_version}
Architecture: {arch}
Section: utils
Priority: optional
Maintainer: KOVAN Maintainers <28272120+umitkacar@users.noreply.github.com>
Homepage: https://github.com/umitkacar/kovan-z
Depends: {deps.split('=', 1)[1]}
Description: Local terminal workspace for coding agents
 Monitor tasks and run interactive sessions with a private tmux core.
""")
    result = work / f"kovan_{version}-1_{arch}.deb"  # no "~": GitHub release assets rewrite it to "."
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", "debian/kovan", "kovan.deb"],
                   cwd=work, check=True, env={**os.environ, "SOURCE_DATE_EPOCH": moment()})
    (work / "kovan.deb").rename(result)
    return result


def main():
    os.umask(0o022)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("kind", choices=["package", "deb"])
    args = parser.parse_args()
    out = args.out.resolve(strict=True)
    system = platform.system()
    if system not in ("Darwin", "Linux") or (args.kind == "deb" and system != "Linux"):
        parser.error("Choose a supported native build host")
    version = re.search(r'^version = "([0-9][a-zA-Z0-9.+-]*)"$',
                        (ROOT / "Cargo.toml").read_text(), re.M)[1]
    if output(out / "release/kovan", "--version").split()[:2] != ["kovan", version]:
        parser.error("Rebuild KOVAN from this checkout")
    if output(out / "core/tmux", "-V") != "tmux 3.8a":
        parser.error("Expected the bundled tmux 3.8a")
    paths = [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]
    for exe in (out / "release/kovan", out / "core/tmux"):
        data = regular(exe)
        for source in paths:
            if source.is_absolute() and source != Path("/") and os.fsencode(source) + b"/" in data:
                parser.error(f"{exe.name} includes a local build path. Rebuild with make rust.")
    machine = f"{system}-{platform.machine()}"
    credits = notices()
    dest = out / "dist"
    dest.mkdir(exist_ok=True)
    if not stat.S_ISDIR(dest.lstat().st_mode):
        parser.error("Expected a real output directory")
    work = Path(tempfile.mkdtemp(prefix="pack.", dir=out))
    artifact = (deb(out, work, version, credits) if args.kind == "deb"
                else archive(out, work, version, machine, credits))
    checksum = work / (artifact.name + ".sha256")
    checksum.write_text(f"{digest(regular(artifact))}  {artifact.name}\n")
    for file in (artifact, checksum):
        file.replace(dest / file.name)
    print(dest / artifact.name)


if __name__ == "__main__":
    main()
