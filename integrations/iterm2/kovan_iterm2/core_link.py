"""Attach iTerm2 to the KOVAN core with tmux control mode (-CC).

`kovan-iterm2 open [-L server | -S socket] [-t session]` starts the tmux client that ships next to the kovan executable
(the same lookup as KOVAN's `core_path`, src/main.rs), never a tmux found on PATH: other builds speak a different
protocol. iTerm2 then shows the core's windows natively. A window that is already attached to the same core, server and
session is brought to the front instead of opening a second one (the session variable pattern of
examples/iterm2-desk.py).

Everything except `open_window` is plain logic and runs without iTerm2.
"""
from __future__ import annotations

import argparse
import hashlib
import os
import shlex
import shutil
import stat
import sys
from dataclasses import dataclass
from pathlib import Path

VARIABLE = "user.kovan_core"
DEFAULT_SERVER = "kovan"


class LinkError(Exception):
    """A refusal with a message for the person at the terminal."""


def session_name(name: str) -> str:
    """KOVAN's rule for session and server names (src/mux.rs session_name): 1-48 of letters, digits, - and _, not
    starting with -."""
    if not (1 <= len(name) <= 48) or name.startswith("-") or not all(
            c.isascii() and (c.isalnum() or c in "_-") for c in name):
        raise LinkError("choose a 1-48 character name with letters, digits, - or _")
    return name


def kovan_executable(explicit: str | None = None) -> Path:
    """The kovan executable: the one given, else the first on PATH, resolved through links."""
    found = explicit or shutil.which("kovan")
    if not found:
        raise LinkError("kovan is not installed (no kovan on PATH; pass --kovan PATH)")
    try:
        path = Path(found).resolve(strict=True)
    except OSError:
        raise LinkError(f"{found} does not exist") from None
    if not path.is_file() or not os.access(path, os.X_OK):
        raise LinkError(f"{path} is not an executable file")
    return path


def core_path(kovan: Path) -> Path:
    """The core tmux shipped with this kovan, exactly as src/main.rs core_path resolves it."""
    directory = kovan.parent
    if directory.name == "bin":
        return directory.parent / "lib/kovan/tmux"
    direct = directory / "core/tmux"
    if direct.is_file():
        return direct
    return directory.parent / "core/tmux"


def checked_core(kovan: Path) -> Path:
    core = core_path(kovan)
    if not core.is_file() or not os.access(core, os.X_OK):
        raise LinkError(f"the KOVAN core is missing next to {kovan} (expected {core}); reinstall KOVAN")
    return core


@dataclass(frozen=True)
class Target:
    server: str | None = None
    socket: str | None = None
    session: str | None = None

    def route(self) -> list[str]:
        return ["-S", self.socket] if self.socket else ["-L", self.server or DEFAULT_SERVER]


def check_socket(raw: str) -> str:
    """KOVAN's local socket rule (src/mux.rs validate_socket): absolute, no control character, in a directory of this
    user without group or other write access; an existing socket must be a socket of this user."""
    path = Path(raw)
    if not path.is_absolute() or any(not c.isprintable() for c in raw) or ";" in raw:
        raise LinkError("expected an absolute local socket path")
    try:
        parent = os.stat(path.parent)
    except FileNotFoundError:
        raise LinkError("missing socket directory") from None
    if parent.st_uid != os.geteuid() or parent.st_mode & 0o022:
        raise LinkError("use a socket in your own directory without group or other write access")
    try:
        info = os.lstat(path)
    except FileNotFoundError:
        return raw
    if not stat.S_ISSOCK(info.st_mode) or info.st_uid != os.geteuid():
        raise LinkError("expected a socket owned by this user")
    return raw


def check_target(target: Target) -> Target:
    if target.server and target.socket:
        raise LinkError("give -L or -S, not both")
    if target.server:
        session_name(target.server)
    if target.socket:
        check_socket(target.socket)
    if target.session is not None:
        session_name(target.session)
    return target


def attach_argv(core: Path | str, target: Target, *, read_only: bool = False) -> list[str]:
    """The control-mode client. attach-session only: a session is created by KOVAN (`kovan start`), never here."""
    argv = [str(core), *target.route(), "-CC", "attach-session"]
    if target.session:
        argv += ["-t", target.session]
    if read_only:
        argv.append("-r")  # tmux ignores a read-only client's keys
    return argv


def identity(argv: list[str]) -> str:
    """One window per exact client command: same core, route, session and access mode."""
    return hashlib.sha256("\0".join(argv).encode()).hexdigest()


async def open_window(connection, argv: list[str], title: str) -> str:
    """Bring the window attached with this exact command to the front, or open one. Returns 'reused' or 'opened'.
    The front end starts the client and names its window; it never types into a session."""
    import iterm2

    wanted = identity(argv)
    app = await iterm2.async_get_app(connection)
    for window in app.windows:
        for tab in window.tabs:
            for session in tab.sessions:
                if await session.async_get_variable(VARIABLE) == wanted:
                    await session.async_activate()
                    await app.async_activate(raise_all_windows=False)
                    return "reused"
    window = await iterm2.Window.async_create(connection, command=shlex.join(argv))
    if window is None or window.current_tab is None or window.current_tab.current_session is None:
        raise LinkError("iTerm2 could not open a window")
    session = window.current_tab.current_session
    await session.async_set_variable(VARIABLE, wanted)
    await session.async_set_name(title)
    await app.async_activate(raise_all_windows=False)
    return "opened"


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 open", description="Attach iTerm2 to the KOVAN core (tmux -CC).")
    route = p.add_mutually_exclusive_group()
    route.add_argument("-L", dest="server", metavar="SERVER", help="core server name (default kovan)")
    route.add_argument("-S", dest="socket", metavar="SOCKET", help="absolute core socket path")
    p.add_argument("-t", dest="session", metavar="SESSION", help="session to attach (default: the core's choice)")
    p.add_argument("--kovan", metavar="PATH", help="kovan executable (default: kovan on PATH)")
    p.add_argument("--read-only", action="store_true", help="attach a read-only client")
    p.add_argument("--dry-run", action="store_true", help="print the client command and exit")
    return p


def main(argv: list[str] | None = None) -> int:
    a = parser().parse_args(argv)
    try:
        target = check_target(Target(a.server, a.socket, a.session))
        command = attach_argv(checked_core(kovan_executable(a.kovan)), target, read_only=a.read_only)
    except (LinkError, OSError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    if a.dry_run:
        print(shlex.join(command))
        return 0
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    title = f"KOVAN {target.session or ''}".strip()
    result: list[str] = []

    async def run(connection):
        result.append(await open_window(connection, command, title))

    iterm2.run_until_complete(run)
    print(f"kovan-iterm2: {result[0] if result else 'no answer from iTerm2'}")
    return 0 if result else 1


if __name__ == "__main__":
    sys.exit(main())
