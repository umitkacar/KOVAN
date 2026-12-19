"""One iTerm2 window per endpoint of a KOVAN machines file, attached with tmux control mode.

The file is read with KOVAN's own rules (src/mux/machines.rs `load` and `validate`): a regular file under 64 KiB, only
`[[machine]]` tables, only the known keys, 1-16 machines, unique names and routes, an operator needs input. A remote
endpoint is reached as `ssh -tt <fixed options> -- HOST <core> -L SERVER -CC attach-session`, with the same SSH options
KOVAN uses and KOVAN_SSH_CONFIG honoured. The core is the tmux shipped next to the remote kovan (`program`), found with a
fixed `test -x` probe; an endpoint without `program` is refused, because a remote PATH tmux may speak another protocol.
`input = false` attaches a read-only client: tmux ignores whatever is typed there.
"""
from __future__ import annotations

import argparse
import os
import shlex
import stat
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from .core_link import LinkError, Target, attach_argv, checked_core, kovan_executable, session_name

LIMIT = 65536
KEYS = {"name", "ssh", "program", "socket", "server", "input", "operator"}
SSH_OPTIONS = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=4", "-o", "ServerAliveInterval=5",
               "-o", "ServerAliveCountMax=2"]


@dataclass(frozen=True)
class Machine:
    name: str
    ssh: str | None = None
    program: str | None = None
    socket: str | None = None
    server: str | None = None
    input: bool = False
    operator: bool = False

    def server_name(self) -> str:
        return self.server or "kovan"


def host_name(host: str) -> bool:
    """src/extras.rs host_name: [user@]host, each part starting with a letter or digit, then letters, digits, . _ -."""
    if len(host) > 254:
        return False
    parts = host.split("@")
    if len(parts) > 2:
        return False
    return all(p[:1].isascii() and p[:1].isalnum() and all(c.isascii() and (c.isalnum() or c in "._-") for c in p)
               for p in parts)


def _program_ok(m: Machine) -> bool:
    p = m.program
    return (m.ssh is not None and p.startswith("/") and p.endswith("/kovan")
            and not any(s in (".", "..") for s in p.split("/"))
            and all(c.isascii() and (c.isalnum() or c in "/._-") for c in p))


def _socket_ok(m: Machine) -> bool:
    s = m.socket
    return (m.ssh is None and m.server is None and Path(s).is_absolute() and ";" not in s
            and all(c.isprintable() for c in s))


def validate(machines: list[Machine]) -> list[Machine]:
    if not 1 <= len(machines) <= 16:
        raise LinkError("configure 1-16 machines")
    names, routes = set(), set()
    for m in machines:
        session_name(m.name)
        session_name(m.server_name())
        route = (m.ssh, m.socket, m.server_name())
        if (m.name.lower() in names or (m.operator and not m.input) or route in routes
                or (m.ssh is not None and not host_name(m.ssh))
                or (m.program is not None and not _program_ok(m))
                or (m.socket is not None and not _socket_ok(m))):
            raise LinkError("duplicate or invalid machine name, endpoint or socket")
        names.add(m.name.lower())
        routes.add(route)
    return machines


def load(path: str | Path) -> list[Machine]:
    info = os.lstat(path)
    if not stat.S_ISREG(info.st_mode) or info.st_size > LIMIT:
        raise LinkError("expected a regular machines file under 64 KiB")
    try:
        data = tomllib.loads(Path(path).read_text(encoding="utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError):
        raise LinkError("invalid machines TOML") from None
    rows = data.get("machine")
    if set(data) != {"machine"} or not isinstance(rows, list) or not all(isinstance(r, dict) for r in rows):
        raise LinkError("invalid machines TOML")
    machines = []
    for row in rows:
        if not set(row) <= KEYS or "name" not in row:
            raise LinkError("invalid machines TOML")
        if any(not isinstance(row[k], str) for k in ("name", "ssh", "program", "socket", "server") if k in row) or any(
                not isinstance(row[k], bool) for k in ("input", "operator") if k in row):
            raise LinkError("invalid machines TOML")
        machines.append(Machine(**row))
    return validate(machines)


def ssh_prefix(host: str, *, tty: bool) -> list[str]:
    command = ["ssh"]
    config = os.environ.get("KOVAN_SSH_CONFIG")
    if config:
        if not Path(config).is_absolute() or not Path(config).is_file() or ";" in config:
            raise LinkError("expected an absolute SSH config path")
        command += ["-F", config]
    return command + ["-tt" if tty else "-T", *SSH_OPTIONS, "--", host]


def remote_core_candidates(program: str) -> list[str]:
    """Where the core sits next to a remote kovan, in core_path order (bin layout first)."""
    directory = PurePosixPath(program).parent
    if directory.name == "bin":
        return [str(directory.parent / "lib/kovan/tmux")]
    return [str(directory / "core/tmux"), str(directory.parent / "core/tmux")]


def probe_argv(m: Machine, candidate: str) -> list[str]:
    return ssh_prefix(m.ssh, tty=False) + ["test", "-x", candidate]


def remote_core(m: Machine, run=subprocess.run) -> str:
    if m.program is None:
        raise LinkError(f"{m.name}: set program = the absolute path of the remote kovan, so its own core is used")
    for candidate in remote_core_candidates(m.program):
        if run(probe_argv(m, candidate), stdin=subprocess.DEVNULL, capture_output=True, timeout=15).returncode == 0:
            return candidate
    raise LinkError(f"{m.name}: no KOVAN core next to {m.program}")


def machine_argv(m: Machine, local_core: Path | str, session: str | None = None, run=subprocess.run) -> list[str]:
    """The control-mode client for one machine; read-only unless the machine allows input."""
    read_only = not m.input
    if m.ssh is None:
        return attach_argv(local_core, Target(socket=m.socket, server=None if m.socket else m.server_name(),
                                              session=session), read_only=read_only)
    remote = attach_argv(remote_core(m, run), Target(server=m.server_name(), session=session), read_only=read_only)
    return ssh_prefix(m.ssh, tty=True) + remote


def plan(machines: list[Machine], local_core: Path | str, session: str | None = None,
         run=subprocess.run) -> list[tuple[Machine, list[str]]]:
    return [(m, machine_argv(m, local_core, session, run)) for m in machines]


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 machines",
                                description="One iTerm2 window per machine of a KOVAN machines file.")
    p.add_argument("machines", help="machines.toml")
    p.add_argument("-t", dest="session", metavar="SESSION", help="session to attach on every machine")
    p.add_argument("--kovan", metavar="PATH", help="local kovan executable (default: kovan on PATH)")
    p.add_argument("--dry-run", action="store_true", help="print one client command per machine and exit")
    return p


def main(argv: list[str] | None = None) -> int:
    from .core_link import open_window

    a = parser().parse_args(argv)
    try:
        if a.session is not None:
            session_name(a.session)
        machines = load(a.machines)
        local = checked_core(kovan_executable(a.kovan)) if any(m.ssh is None for m in machines) else ""
        windows = plan(machines, local, a.session)
    except (LinkError, OSError, subprocess.SubprocessError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    if a.dry_run:
        for m, command in windows:
            print(f"{m.name}\t{'input' if m.input else 'read-only'}\t{shlex.join(command)}")
        return 0
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    results: list[str] = []

    async def run(connection):
        for m, command in windows:
            results.append(f"{m.name} {await open_window(connection, command, f'KOVAN {m.name}')}")

    iterm2.run_until_complete(run)
    print("\n".join(f"kovan-iterm2: {r}" for r in results))
    return 0 if len(results) == len(windows) else 1


if __name__ == "__main__":
    sys.exit(main())
