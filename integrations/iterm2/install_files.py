"""Install only regular modules and atomically publish each entry point."""
import os
from pathlib import Path
import sys
import sysconfig
import tempfile


def publish(path: Path, text: str, mode: int) -> None:
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    if path.is_symlink() or (path.exists() and not path.is_file()):
        raise SystemExit(f"install.sh: expected a regular file at {path}")
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, mode="w", encoding="utf-8") as out:
        out.write(text)
        out.flush()
        os.fchmod(out.fileno(), mode)
    os.replace(out.name, path)


def main(prefix: Path, launcher: Path, mark: str, kovan: str) -> None:
    venv = prefix / "venv"
    # macOS resolves /tmp to /private/tmp when starting the interpreter.
    actual = Path(sys.prefix).resolve(strict=True)
    site = Path(sysconfig.get_path("purelib")).resolve(strict=True)
    if venv.is_symlink() or actual != venv.resolve(strict=True) or not site.is_relative_to(actual):
        raise SystemExit("install.sh: unexpected virtual environment")
    package = site / "kovan_iterm2"
    source = Path(__file__).parent / "kovan_iterm2"
    if source.is_symlink() or package.is_symlink() or not (source / "__init__.py").is_file():
        raise SystemExit("install.sh: invalid package directory")
    staging = Path(tempfile.mkdtemp(dir=site, prefix=".kovan-build-"))
    for module in sorted(source.glob("*.py")):
        if module.is_symlink() or not module.is_file():
            raise SystemExit("install.sh: expected regular Python modules")
        data = module.read_bytes()
        dest = staging / module.name
        dest.write_bytes(data)
        if dest.read_bytes() != data:
            raise SystemExit("install.sh: module copy mismatch")
    previous = None
    if package.exists():
        previous = Path(tempfile.mkdtemp(dir=site, prefix=".kovan-old-")) / package.name
        package.rename(previous)
    try:
        staging.rename(package)
    except OSError:
        if previous is not None:
            previous.rename(package)
        raise

    python = venv / "bin" / "python"
    publish(prefix / "bin" / "kovan-iterm2",
            f'#!/bin/sh\nexec "{python}" -P -m kovan_iterm2.cli "$@"\n', 0o755)
    pin = prefix / "kovan.path"
    if kovan:
        publish(pin, kovan + "\n", 0o600)
    elif pin.exists():
        pin.rename(Path(tempfile.mkdtemp(dir=prefix, prefix=".kovan-pin-old-")) / pin.name)

    if launcher.exists():
        with launcher.open("rb") as stream:
            if stream.readline(len(mark) + 2).rstrip(b"\n") != mark.encode():
                print(f"install.sh: {launcher} left unchanged (another owner)", file=sys.stderr)
                return
    publish(launcher, f'''{mark}
import os
import sys

python = "{python}"
if os.access(python, os.X_OK):
    os.execv(python, [python, "-P", "-m", "kovan_iterm2.autolaunch"])
sys.exit("kovan-iterm2: environment missing, run integrations/iterm2/install.sh")
''', 0o600)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], sys.argv[4])
