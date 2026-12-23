"""`kovan-iterm2 doctor`: one line per check, OK or FAIL with the fix. Exit 0 only when every check passes.

Read-only: it runs `<core> -V` and reads files and iTerm2's preference; it opens no window and changes nothing.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

from .core_link import LinkError, checked_core, kovan_executable
from . import machines as machines_mod

AUTOLAUNCH = Path("Library/Application Support/iTerm2/Scripts/AutoLaunch/kovan_iterm2.py")
MARK = "# kovan-iterm2 AutoLaunch entry (written by integrations/iterm2/install.sh)"
MIN_ITERM2_PACKAGE = (2, 13)


def _version_tuple(text: str) -> tuple[int, ...]:
    parts = []
    for piece in text.split("."):
        digits = ""
        for c in piece:            # leading digits only: "9b3" is 9, never 93
            if not c.isdigit():
                break
            digits += c
        if not digits:
            break
        parts.append(int(digits))
    return tuple(parts)


def checks(home: Path, kovan: str | None = None, machines_file: str | None = None,
           read_pref=None) -> list[tuple[bool, str, str]]:
    out: list[tuple[bool, str, str]] = []
    out.append((sys.version_info >= (3, 11), "python", f"{sys.version.split()[0]} (needs 3.11 or newer)"))
    try:
        import iterm2
        version = getattr(iterm2, "__version__", None) or _package_version()
        ok = version is not None and _version_tuple(version) >= MIN_ITERM2_PACKAGE
        out.append((ok, "iterm2 package", f"{version} (needs 2.13 or newer)"))
    except ImportError:
        out.append((False, "iterm2 package", "missing: run integrations/iterm2/install.sh"))
    try:
        exe = kovan_executable(kovan)
        out.append((True, "kovan", str(exe)))
        core = checked_core(exe)
        run = subprocess.run([str(core), "-V"], capture_output=True, text=True, timeout=10)
        out.append((run.returncode == 0, "kovan core", f"{core}: {run.stdout.strip() or run.stderr.strip()}"))
    except (LinkError, OSError, subprocess.SubprocessError) as exc:
        out.append((False, "kovan core", str(exc)))
    api = (read_pref or _read_pref)("EnableAPIServer")
    out.append((api == "1", "iTerm2 Python API", "enabled" if api == "1" else
                "off: iTerm2 > Settings > General > Magic > Enable Python API"))
    launcher = home / AUTOLAUNCH
    try:
        ours = launcher.read_text(encoding="utf-8").splitlines()[:1] == [MARK]
    except (OSError, UnicodeDecodeError):
        ours = False
    out.append((ours, "AutoLaunch entry", str(launcher) if ours else
                f"{launcher} is missing or not written by install.sh: run integrations/iterm2/install.sh"))
    if machines_file:
        try:
            count = len(machines_mod.load(machines_file, kovan_executable(kovan)))
            out.append((True, "machines file", f"{machines_file}: {count} machine(s)"))
        except (LinkError, OSError) as exc:
            out.append((False, "machines file", f"{machines_file}: {exc}"))
    return out


def _package_version() -> str | None:
    try:
        from importlib.metadata import version
        return version("iterm2")
    except Exception:
        return None


def _read_pref(key: str) -> str | None:
    try:
        run = subprocess.run(["/usr/bin/defaults", "read", "com.googlecode.iterm2", key],
                             capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    return run.stdout.strip() if run.returncode == 0 else None


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="kovan-iterm2 doctor", description=__doc__.splitlines()[0])
    p.add_argument("--kovan", metavar="PATH")
    p.add_argument("--machines", metavar="FILE")
    a = p.parse_args(argv)
    results = checks(Path(os.path.expanduser("~")), a.kovan, a.machines)
    for ok, name, detail in results:
        print(f"{'OK  ' if ok else 'FAIL'} {name}: {detail}")
    return 0 if all(ok for ok, _, _ in results) else 1


def check_up_main(argv: list[str] | None = None) -> int:
    """`kovan-iterm2 check-up [--json] [--smoke]`: KOVAN's own offline check-up (docs/cli.md "Doctor and check-up"),
    then the iTerm2 checks above. Ready only when both are; --smoke is KOVAN's isolated tmux session, never a user's."""
    import json
    p = argparse.ArgumentParser(prog="kovan-iterm2 check-up", description=check_up_main.__doc__.splitlines()[0])
    p.add_argument("--kovan", metavar="PATH")
    p.add_argument("--machines", metavar="FILE")
    p.add_argument("--json", action="store_true")
    p.add_argument("--smoke", action="store_true")
    a = p.parse_args(argv)
    try:
        exe = str(kovan_executable(a.kovan))
    except LinkError as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 1
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    done = subprocess.run([exe, "check-up", "--json", *(["--smoke"] if a.smoke else [])], capture_output=True,
                          text=True, env=env, stdin=subprocess.DEVNULL, timeout=120)
    try:
        report = json.loads(done.stdout)
        kovan_ready = report["ready"] is True and done.returncode == 0
        if not isinstance(report.get("checks"), list) or report.get("ready") is not (done.returncode == 0):
            raise ValueError
    except (ValueError, KeyError, TypeError):
        print(f"kovan-iterm2: kovan check-up gave no valid JSON (exit {done.returncode})", file=sys.stderr)
        return 1
    results = checks(Path(os.path.expanduser("~")), a.kovan, a.machines)
    ready = kovan_ready and all(ok for ok, _, _ in results)
    if a.json:
        print(json.dumps({"ready": ready, "kovan": report,
                          "iterm2": [{"id": name, "status": "ok" if ok else "fail", "message": detail}
                                     for ok, name, detail in results]}, sort_keys=True))
    else:
        for item in report["checks"]:
            print(f"{'OK  ' if item.get('status') != 'fail' else 'FAIL'} kovan {item.get('id')}: {item.get('message')}")
        for ok, name, detail in results:
            print(f"{'OK  ' if ok else 'FAIL'} {name}: {detail}")
    return 0 if ready else 1


if __name__ == "__main__":
    sys.exit(main())
