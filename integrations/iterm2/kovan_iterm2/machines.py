"""One iTerm2 window per endpoint of a KOVAN machines file.

The file is read with KOVAN's own rules (src/mux/machines.rs `load` and `validate`): a regular file under 64 KiB, only
`[[machine]]` tables, only the known keys, 1-16 machines, unique names and routes, an operator needs input.

- `input = true`: a tmux control-mode client (iTerm2 shows the windows natively and a person may type). Remote:
  `ssh -tt <KOVAN's options> -- HOST <core> -f /dev/null -L SERVER -CC attach-session`, KOVAN_SSH_CONFIG honoured. The
  core is the tmux shipped next to the remote kovan (`program`), chosen in KOVAN's core_path order with fixed `test`
  probes; an endpoint without `program` is refused, because a remote PATH tmux may speak another protocol.
- A managed endpoint (KOVAN's activity feed is on there) gets the monitor even with `input = true`, as KOVAN's
  machine-join refuses it. Remote: managed when `printenv KOVAN_ACTIVITY_FILE` succeeds or the remote prefix holds
  lib/kovan/activity.toml (the file is not parsed remotely; its presence alone counts, which fails closed).
- `input = false`: KOVAN's own read-only monitor, `kovan [-L SERVER | -S SOCKET] desk` (remote: through the same ssh,
  running `program`). No tmux client is attached, so nothing typed can reach a pane. (`attach-session -r` is not used:
  a read-only tmux client can lift its flag with `switch-client -r`.)
"""
from __future__ import annotations

import argparse
import os
import stat
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from .core_link import (LinkError, Target, attach_argv, check_socket, checked_core, has_control, kovan_executable,
                        managed, monitor_argv, session_name, socket_path, window_command)

LIMIT = 65536
KEYS = {"name", "ssh", "program", "socket", "server", "input", "operator"}
SSH_OPTIONS = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=4", "-o", "ServerAliveInterval=5",
               "-o", "ServerAliveCountMax=2"]
SSH_UNREACHABLE = 255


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
        return self.server if self.server is not None else "kovan"

    def target(self, session: str | None = None) -> Target:
        if self.socket is not None:
            return Target(socket=self.socket, session=session)
        return Target(server=self.server_name(), session=session)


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
    return m.ssh is None and m.server is None and Path(s).is_absolute() and ";" not in s and not has_control(s)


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
        # Bytes, then UTF-8: no newline translation before the TOML parser (KOVAN reads the file as it is).
        data = tomllib.loads(Path(path).read_bytes().decode("utf-8"))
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
    if config is not None:
        if not Path(config).is_absolute() or not Path(config).is_file() or ";" in config:
            raise LinkError("expected an absolute SSH config path")
        command += ["-F", config]
    return command + ["-tt" if tty else "-T", *SSH_OPTIONS, "--", host]


def remote_core_layout(program: str) -> tuple[str, str | None]:
    """(first choice, fallback) in core_path order: bin layout has no fallback; a checkout uses core/ beside, else above."""
    directory = PurePosixPath(program).parent
    if directory.name == "bin":
        return str(directory.parent / "lib/kovan/tmux"), None
    return str(directory / "core/tmux"), str(directory.parent / "core/tmux")


def _probe_code(m: Machine, run, *test: str, command: str = "test") -> int:
    argv = ssh_prefix(m.ssh, tty=False) + [command, *test]
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    code = run(argv, stdin=subprocess.DEVNULL, capture_output=True, timeout=15, env=env).returncode
    if code == SSH_UNREACHABLE:
        raise LinkError(f"{m.name}: cannot reach {m.ssh} over ssh")
    return code


def _probe(m: Machine, run, *test: str, command: str = "test") -> bool:
    return _probe_code(m, run, *test, command=command) == 0


def remote_core(m: Machine, run=subprocess.run) -> str:
    """The core next to the remote kovan: the same choice as core_path (a regular file beside wins, executable or not),
    then it must be an executable regular file. The remote kovan itself must be an executable regular file."""
    if m.program is None:
        raise LinkError(f"{m.name}: set program = the absolute path of the remote kovan, so its own core is used")
    if not _probe(m, run, "-f", m.program, "-a", "-x", m.program):
        raise LinkError(f"{m.name}: {m.program} is not an executable file on {m.ssh}")
    first, fallback = remote_core_layout(m.program)
    chosen = first if fallback is None or _probe(m, run, "-f", first) else fallback
    if not _probe(m, run, "-f", chosen, "-a", "-x", chosen):
        raise LinkError(f"{m.name}: the KOVAN core {chosen} is missing or not executable on {m.ssh}")
    return chosen


def remote_managed(m: Machine, run=subprocess.run) -> bool:
    """KOVAN's activity feed on the remote side: its environment variable, or an activity.toml in the remote prefix."""
    config = str(PurePosixPath(m.program).parent.parent / "lib/kovan/activity.toml")
    # Only exit 1 means "absent". Any other answer (a missing printenv, a test error) cannot rule the feed out: managed,
    # failing closed like the local rule.
    return (_probe_code(m, run, "KOVAN_ACTIVITY_FILE", command="printenv") != 1
            or _probe_code(m, run, "-e", config, "-o", "-L", config) != 1)


def machine_argv(m: Machine, kovan: Path | str, local_core: Path | str, session: str | None = None,
                 run=subprocess.run, probe: bool = True) -> list[str]:
    """The window command for one machine. Validates again: callers may build a Machine directly."""
    validate([m])
    if session is not None:
        session_name(session)
    target = m.target(session)
    if m.ssh is None:
        if m.socket is not None:
            check_socket(m.socket)
        if m.input and not managed(Path(kovan), socket_path(local_core, target)):
            return attach_argv(local_core, target)
        return monitor_argv(kovan, target)
    if not m.input:
        if m.program is None:
            raise LinkError(f"{m.name}: set program = the absolute path of the remote kovan")
        return ssh_prefix(m.ssh, tty=True) + monitor_argv(m.program, target)
    if not probe:
        return ssh_prefix(m.ssh, tty=True) + attach_argv(f"<core next to {m.program}, probed when opened>", target)
    core = remote_core(m, run)
    if remote_managed(m, run):
        return ssh_prefix(m.ssh, tty=True) + monitor_argv(m.program, target)
    return ssh_prefix(m.ssh, tty=True) + attach_argv(core, target)


def plan(machines: list[Machine], kovan: Path | str, local_core: Path | str, session: str | None = None,
         run=subprocess.run, probe: bool = True) -> list[tuple[Machine, list[str]]]:
    return [(m, machine_argv(m, kovan, local_core, session, run, probe)) for m in machines]


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 machines",
                                description="One iTerm2 window per machine of a KOVAN machines file.")
    p.add_argument("machines", help="machines.toml")
    p.add_argument("-t", dest="session", metavar="SESSION", help="session to attach on every input machine")
    p.add_argument("--kovan", metavar="PATH", help="local kovan executable (default: kovan on PATH)")
    p.add_argument("--dry-run", action="store_true", help="print one window command per machine; no network")
    return p


def main(argv: list[str] | None = None) -> int:
    from .core_link import open_window

    a = parser().parse_args(argv)
    try:
        if a.session is not None:
            session_name(a.session)
        machines = load(a.machines)
        local = [m for m in machines if m.ssh is None]
        kovan = kovan_executable(a.kovan) if local else ""
        core = checked_core(kovan) if any(m.input for m in local) else ""
        windows = plan(machines, kovan, core, a.session, probe=not a.dry_run)
    except (LinkError, OSError, subprocess.SubprocessError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    if a.dry_run:
        for m, command in windows:
            print(f"{m.name}\t{'input' if m.input else 'monitor'}\t{window_command(command)}")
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
