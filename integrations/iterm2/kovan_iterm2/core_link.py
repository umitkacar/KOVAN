"""Attach iTerm2 to the KOVAN core with tmux control mode (-CC).

`kovan-iterm2 open [-L server | -S socket] [-t session]` starts the tmux client that ships next to the kovan executable
(the same lookup as KOVAN's `core_path`, src/main.rs), never a tmux found on PATH: other builds speak a different
protocol. iTerm2 then shows the core's windows natively. A window that is already attached to the same core, server and
session is brought to the front instead of opening a second one (the session variable pattern of
examples/iterm2-desk.py).

Read-only means KOVAN's own monitor (`kovan desk`), never `attach-session -r`: a read-only tmux client can lift its own
flag with `switch-client -r` (measured on the shipped core), so `-r` is not a boundary. The control client is started
with `-f /dev/null` so it never starts a server from ~/.tmux.conf, and names the session as `=NAME` so tmux does not
pick another session by prefix.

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
import unicodedata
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
    """The kovan executable: the one given, else the first on PATH. Made absolute but not resolved through links, as
    KOVAN's own current_exe() sees it when started through the same path."""
    found = explicit if explicit is not None else shutil.which("kovan")
    if not found:
        raise LinkError("kovan is not installed (no kovan on PATH; pass --kovan PATH)")
    path = Path(found).absolute()
    if not path.exists():
        raise LinkError(f"{found} does not exist")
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
        if self.socket is not None:
            return ["-S", self.socket]
        return ["-L", self.server if self.server is not None else DEFAULT_SERVER]


def has_control(text: str) -> bool:
    """Rust's char::is_control: Unicode category Cc only."""
    return any(unicodedata.category(c) == "Cc" for c in text)


def check_socket(raw: str) -> str:
    """KOVAN's local socket rule (src/mux.rs validate_socket): absolute, no control character, in a directory of this
    user without group or other write access; an existing socket must be a socket of this user."""
    path = Path(raw)
    if not path.is_absolute() or has_control(raw) or ";" in raw:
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
    if target.server is not None and target.socket is not None:
        raise LinkError("give -L or -S, not both")
    if target.server is not None:
        session_name(target.server)
    if target.socket is not None:
        check_socket(target.socket)
    if target.session is not None:
        session_name(target.session)
    return target


def attach_argv(core: Path | str, target: Target) -> list[str]:
    """The control-mode client (a person may type through it). attach-session only: sessions are created by KOVAN
    (`kovan start`), never here; `-f /dev/null` keeps a missing server from being started with ~/.tmux.conf."""
    argv = [str(core), "-f", "/dev/null", *target.route(), "-CC", "attach-session"]
    if target.session is not None:
        argv += ["-t", "=" + target.session]
    return argv


def monitor_argv(kovan: Path | str, target: Target) -> list[str]:
    """KOVAN's own read-only monitor of that server: no tmux client, no keys reach a pane (KOVAN enforces it)."""
    return [str(kovan), *target.route(), "desk"]


def window_command(argv: list[str]) -> str:
    """The text iTerm2 runs: TMUX and TMUX_PANE removed, as KOVAN's own command builder does."""
    return shlex.join(["/usr/bin/env", "-u", "TMUX", "-u", "TMUX_PANE", *argv])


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
    window = await iterm2.Window.async_create(connection, command=window_command(argv))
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
    p.add_argument("--read-only", action="store_true", help="open KOVAN's read-only monitor (kovan desk) instead")
    p.add_argument("--dry-run", action="store_true", help="print the client command and exit")
    return p


def main(argv: list[str] | None = None) -> int:
    a = parser().parse_args(argv)
    try:
        target = check_target(Target(a.server, a.socket, a.session))
        kovan = kovan_executable(a.kovan)
        command = monitor_argv(kovan, target) if a.read_only else attach_argv(checked_core(kovan), target)
    except (LinkError, OSError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    if a.dry_run:
        print(window_command(command))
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
