"""Attach iTerm2 to the KOVAN core with tmux control mode (-CC).

`kovan-iterm2 open [-L server | -S socket] [-t session]` starts the tmux client that ships next to the kovan executable
(the same lookup as KOVAN's `core_path`, src/main.rs), never a tmux found on PATH: other builds speak a different
protocol. iTerm2 then shows the core's windows natively. A window that is already attached to the same core, server and
session is brought to the front instead of opening a second one (the session variable pattern of
examples/iterm2-desk.py).

A managed socket (KOVAN's activity feed is on for it: src/mux/home/activity.rs) gets the monitor too, as KOVAN's Home does
(src/mux/home.rs) and machine-join refuses (src/mux/machines.rs): KOVAN never attaches a typing client there.

Read-only means KOVAN's own monitor (`kovan desk`), never `attach-session -r`: a read-only tmux client can lift its own
flag with `switch-client -r` (measured on the shipped core), so `-r` is not a boundary. The control client is started
with `-f /dev/null` so it never starts a server from ~/.tmux.conf, and names the session as `=NAME` so tmux does not
pick another session by prefix.

A window is reused only when its process really is that client. The session variable is a hint and nothing more: any
program's output can set a `user.` variable (OSC 1337 SetUserVar). So the session's process arguments, read from the
system by its pid, must equal the client command; otherwise a new window is opened.

Everything except `open_window` is plain logic and runs without iTerm2.
"""
from __future__ import annotations

import argparse
import hashlib
import os
import pwd
import shlex
import shutil
import stat
import subprocess
import sys
import tomllib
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


PIN_NAME = "kovan.path"


def pin_file() -> Path:
    """install.sh writes the kovan it was installed with to PREFIX/kovan.path; this package runs from PREFIX/venv."""
    return Path(sys.prefix).parent / PIN_NAME


def pinned_kovan(pin: Path | None = None) -> str | None:
    """The kovan recorded at install time, or None when there is no readable record. iTerm2 started from the Dock or
    Finder runs AutoLaunch scripts with launchd's PATH, which lacks the user's ~/.local/bin, so PATH alone cannot
    find KOVAN there."""
    try:
        text = (pin or pin_file()).read_text(encoding="utf-8").strip()
    except (OSError, UnicodeDecodeError):
        return None
    return text if text.startswith("/") and "\n" not in text else None


def _number(place: Path) -> tuple[int, int] | None:
    """One folder can have two names. None for what is not there, and for what this account may not look at."""
    try:
        there = place.stat()
    except OSError:
        return None
    return there.st_dev, there.st_ino


def _leads_in(place: str, around: set[tuple[int, int]]) -> bool:
    """holds() of src/tools.rs: whether an absolute place is in one of these folders, or a name on the way to it. A link in
    there that leads outside today can lead elsewhere after the next pull."""
    way, left, links = Path("/"), list(Path(place).parts[1:]), 0
    while left:
        name = left.pop(0)
        if name == "..":
            way = way.parent
            continue
        if _number(way) in around:
            return True
        way /= name
        if links < 40 and os.path.islink(way):  # the system itself follows no more than these
            links += 1
            target = Path(os.readlink(way))
            way = Path("/") if target.is_absolute() else way.parent
            left = [*(target.parts[1:] if target.is_absolute() else target.parts), *left]
    return _number(way) in around


def kovan_on_path(home: Path | None = None) -> str | None:
    """The first kovan on PATH that lies outside of the present folder and of the repositories around it: a folder can
    put a bin of its own first. The home of the account does not count, since half of PATH can lie below it."""
    try:
        here = Path.cwd()
    except OSError:                     # it has gone; the shell still says which one it was
        here = Path(os.environ.get("PWD") or "/")
        here = next((d for d in (here, *here.parents) if _number(d)), Path("/"))
    try:
        home = home or Path(pwd.getpwuid(os.geteuid()).pw_dir)
    except KeyError:                    # an account that this computer does not know
        home = Path("/")
    home = Path(os.path.realpath(home))     # the present folder comes by its real name, too
    # As in src/tools.rs: an empty .git, as a sandbox leaves one behind, is no repository.
    around = {_number(d) for d in (here, *here.parents)
              if d == here or os.path.isfile(d / ".git") or os.path.lexists(d / ".git/HEAD")}
    around -= {None, *map(_number, (home, *home.parents))}

    def outside(place: str) -> bool:
        return not _leads_in(place, around)

    folders = [d for d in os.environ.get("PATH", "/usr/bin:/bin").split(":") if d.startswith("/") and outside(d)]
    found = (shutil.which("kovan", path=d) for d in folders)
    return next((f for f in found if f and outside(f)), None)


def kovan_executable(explicit: str | None = None, pin: Path | None = None) -> Path:
    """The kovan executable: the one given, else the one recorded at install time, else the first on PATH from outside of
    the present folder. Made absolute but not resolved through links, as KOVAN's own current_exe() sees it when started
    through the same path."""
    found = explicit if explicit is not None else (pinned_kovan(pin) or kovan_on_path())
    if not found:
        raise LinkError("kovan is not installed (no kovan on PATH outside of this folder; pass --kovan PATH)")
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


ACTIVITY_LIMIT = 8192


def activity_scope(kovan: Path, environ=None) -> tuple[bool, str | None]:
    """KOVAN's Feed::load: (managed at all, the one socket it names or None for every socket).
    KOVAN_ACTIVITY_FILE set -> every socket. Else <kovan>/../../lib/kovan/activity.toml: absent -> off; a regular file of
    at most 8 KiB with exactly `socket` and `file` strings -> that socket; anything else -> every socket."""
    environ = os.environ if environ is None else environ
    if "KOVAN_ACTIVITY_FILE" in environ:
        return True, None
    config = Path(kovan).parent.parent / "lib/kovan/activity.toml"
    try:
        info = os.lstat(config)
    except FileNotFoundError:
        return False, None
    except OSError:
        return True, None
    if not stat.S_ISREG(info.st_mode) or info.st_size > ACTIVITY_LIMIT:
        return True, None
    try:
        data = tomllib.loads(config.read_bytes().decode("utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError):
        return True, None
    if set(data) != {"socket", "file"} or not all(isinstance(data[k], str) for k in data):
        return True, None
    return True, data["socket"]


def socket_path(core: Path | str, target: Target) -> str | None:
    """The socket path tmux uses for this route (what KOVAN compares), or None when no server answers."""
    if target.socket is not None:
        return target.socket
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    try:
        run = subprocess.run([str(core), "-f", "/dev/null", *target.route(), "list-sessions", "-F", "#{socket_path}"],
                             capture_output=True, text=True, timeout=10, env=env)
    except (OSError, subprocess.SubprocessError):
        return None
    lines = run.stdout.splitlines()
    return lines[0] if run.returncode == 0 and lines else None


def server_lifetime(core: Path | str, target: Target) -> tuple[int, int] | None:
    """(server PID, server start time) of the tmux server on this route, the identity KOVAN's Pin uses: pane ids (%N)
    are only comparable within one lifetime, because a restarted server hands the same ids out again. None when no
    server answers."""
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    try:
        run = subprocess.run([str(core), "-f", "/dev/null", *target.route(), "list-sessions", "-F",
                              "#{pid} #{start_time}"], capture_output=True, text=True, timeout=5, env=env,
                             stdin=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError):
        return None
    first = run.stdout.split("\n", 1)[0].split()
    if run.returncode != 0 or len(first) != 2 or not all(f.isascii() and f.isdigit() for f in first):
        return None
    pid, started = int(first[0]), int(first[1])
    return (pid, started) if pid and started else None


def managed(kovan: Path, path: str | None, environ=None) -> bool:
    """True when KOVAN would refuse a typing client on this socket. An unknown path counts as managed when the feed is on
    for any socket at all (fail closed)."""
    on, only = activity_scope(kovan, environ)
    return on and (only is None or path is None or only == path)


def monitor_argv(kovan: Path | str, target: Target) -> list[str]:
    """KOVAN's own read-only monitor of that server: no tmux client, no keys reach a pane (KOVAN enforces it)."""
    return [str(kovan), *target.route(), "desk"]


def window_command(argv: list[str]) -> str:
    """The text iTerm2 runs: TMUX and TMUX_PANE removed, as KOVAN's own command builder does."""
    return shlex.join(["/usr/bin/env", "-u", "TMUX", "-u", "TMUX_PANE", *argv])


def identity(argv: list[str]) -> str:
    """One window per exact client command: same core, route, session and access mode."""
    return hashlib.sha256("\0".join(argv).encode()).hexdigest()


def process_args(pid) -> str | None:
    """The full argument list of a running process as the system reports it, or None."""
    if not isinstance(pid, int) or pid <= 0:
        return None
    try:
        run = subprocess.run(["/bin/ps", "-ww", "-o", "args=", "-p", str(pid)], capture_output=True, text=True,
                             timeout=5)
    except (OSError, subprocess.SubprocessError):
        return None
    return run.stdout.strip() if run.returncode == 0 and run.stdout.strip() else None


def runs_client(args: str | None, argv: list[str]) -> bool:
    """True when a session's process is exactly this client. The window starts `/usr/bin/env -u TMUX -u TMUX_PANE argv`
    and env replaces itself with argv, so the process shows argv itself."""
    return args is not None and args == " ".join(argv)


def workspace_session(windows, connections, gateway):
    """The session in front of the workspace that this gateway carries, or the gateway when none of its tabs is shown.
    The marker is on the gateway of `tmux -CC`. A person who opens KOVAN again wants the workspace: in the gateway a key
    is a command to tmux (Esc detaches)."""
    mine = {c.connection_id for c in connections
            if c.owning_session is not None and c.owning_session.session_id == gateway.session_id}
    for window in windows:
        tabs = [tab for tab in window.tabs if tab.tmux_connection_id in mine and tab.current_session is not None]
        if tabs:
            chosen = window.current_tab if window.current_tab in tabs else tabs[0]
            return chosen.current_session
    return gateway


async def open_window(connection, argv: list[str], title: str) -> str:
    """Bring the window attached with this exact command to the front, or open one. Returns 'reused' or 'opened'.
    The front end starts the client and names its window; it never types into a session."""
    import iterm2

    wanted = identity(argv)
    app = await iterm2.async_get_app(connection)
    for window in app.windows:
        for tab in window.tabs:
            for session in tab.sessions:
                if await session.async_get_variable(VARIABLE) != wanted:
                    continue
                if not runs_client(process_args(await session.async_get_variable("pid")), argv):
                    continue        # a marker without the client behind it (forged or stale): never type into it
                connections = await iterm2.async_get_tmux_connections(connection)
                await workspace_session(app.windows, connections, session).async_activate()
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
        read_only = a.read_only
        core = None if read_only else checked_core(kovan)
        if not read_only and managed(kovan, socket_path(core, target)):
            print("kovan-iterm2: this socket is managed by KOVAN's activity feed: opening the monitor", file=sys.stderr)
            read_only = True
        command = monitor_argv(kovan, target) if read_only else attach_argv(core, target)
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
