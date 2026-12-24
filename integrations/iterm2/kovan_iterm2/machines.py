"""One iTerm2 window per endpoint of a KOVAN machines file.

KOVAN alone reads the file: `kovan machines FILE --config --json` checks it and prints its entries, and contacts nobody
(docs/json-api.md). The front end has no second set of file rules, so both accept and refuse the same files. What goes
into a command line is still checked here (`check_entry`).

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
- `ssh` is one alias or a list of aliases for the same machine and server, in priority order (docs/machines.md "Prefer
  Ethernet, then Wi-Fi, then Tailscale"). As KOVAN does, a list is tried with a payload-free `true` probe, two seconds
  per route and four for the last; only an SSH exit 255 with empty output and a recognised dial error moves on to the
  next alias. The chosen alias then carries the window once. Authentication refusals and other errors stop.
- `colony = "ours" | "outside"` is display metadata only (the window title); it never grants or changes input.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from .core_link import (LinkError, Target, attach_argv, check_socket, checked_core, has_control, kovan_executable,
                        managed, monitor_argv, session_name, socket_path, window_command)

COLONIES = {"ours": "our colonies", "outside": "outside"}
SSH_KEEPALIVE = ["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2"]
SSH_UNREACHABLE = 255


@dataclass(frozen=True)
class Machine:
    name: str
    ssh: tuple[str, ...] | None = None
    program: str | None = None
    socket: str | None = None
    server: str | None = None
    input: bool = False
    operator: bool = False
    colony: str | None = None

    def __post_init__(self):
        if isinstance(self.ssh, str):
            object.__setattr__(self, "ssh", (self.ssh,))
        elif isinstance(self.ssh, list):
            object.__setattr__(self, "ssh", tuple(self.ssh))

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


def check_entry(m: Machine) -> Machine:
    """The parts of an entry that become words of a command line or a window title, in KOVAN's own form. Everything
    about the file as a whole (its keys, unique names and routes, the number of machines) is KOVAN's to decide."""
    session_name(m.name)
    session_name(m.server_name())
    if m.colony is not None and m.colony not in COLONIES:
        raise LinkError("colony is ours or outside")
    if m.ssh is not None and (not m.ssh or not all(isinstance(a, str) and host_name(a) for a in m.ssh)):
        raise LinkError("empty or invalid SSH route")
    if (m.program is not None and not _program_ok(m)) or (m.socket is not None and not _socket_ok(m)):
        raise LinkError("invalid machine program or socket")
    return m


def parse_config(text: str | bytes) -> list[Machine]:
    """`kovan machines FILE --config --json`: version 1 and the entries in the order of the file. A field that is not
    known here is left alone, as in the inventory; a missing or mistyped one is refused."""
    bad = LinkError("invalid machine configuration")
    try:
        data = json.loads(text)
    except (ValueError, UnicodeDecodeError):
        raise bad from None
    # type check: True == 1 in Python, so a boolean version must not pass as 1
    if not isinstance(data, dict) or type(data.get("version")) is not int or data["version"] != 1 \
            or not isinstance(data.get("machines"), list) or not data["machines"]:
        raise bad
    machines = []
    for raw in data["machines"]:
        if not isinstance(raw, dict) or not isinstance(raw.get("name"), str) \
                or any(not isinstance(raw.get(k), bool) for k in ("input", "operator")) \
                or any(not isinstance(raw[k], str) for k in ("colony", "program", "server", "socket") if k in raw) \
                or ("server" in raw) == ("socket" in raw) or ("ssh" in raw) != ("program" in raw) \
                or ("ssh" in raw and not isinstance(raw["ssh"], list)):
            raise bad
        fields = {k: raw[k] for k in ("name", "colony", "ssh", "program", "server", "socket", "input", "operator")
                  if k in raw}
        if fields.get("program") == "kovan":        # KOVAN's word for "the file has none": found on the remote PATH
            del fields["program"]
        machines.append(check_entry(Machine(**fields)))
    return machines


def load(path: str | Path, kovan: Path | str) -> list[Machine]:
    """The entries of a machines file as this kovan reads them. Nobody is contacted."""
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    try:
        done = subprocess.run([str(kovan), "machines", str(path), "--config", "--json"], capture_output=True, env=env,
                              stdin=subprocess.DEVNULL, timeout=10)
    except subprocess.TimeoutExpired:
        raise LinkError("kovan did not answer within 10 seconds") from None
    if done.returncode != 0:
        said = done.stderr.decode("utf-8", "replace").strip().removeprefix("kovan: ")
        if "--help" in said:        # a kovan without --config answers with its usage line
            raise LinkError(f"{kovan} is too old for this front end: it has no `machines FILE --config --json`")
        raise LinkError(f"{path}: {said or f'kovan machines exited {done.returncode}'}")
    return parse_config(done.stdout)


def ssh_prefix(host: str, *, tty: bool, last: bool = True, verbose: bool = False) -> list[str]:
    """KOVAN's command_at: two seconds to connect on a route that has a fallback, four on the last one."""
    command = ["ssh"]
    config = os.environ.get("KOVAN_SSH_CONFIG")
    if config is not None:
        if not Path(config).is_absolute() or not Path(config).is_file() or ";" in config:
            raise LinkError("expected an absolute SSH config path")
        command += ["-F", config]
    if verbose:
        command += ["-o", "LogLevel=VERBOSE"]
    return command + ["-tt" if tty else "-T", "-o", "BatchMode=yes",
                      "-o", "ConnectTimeout=4" if last else "ConnectTimeout=2", *SSH_KEEPALIVE, "--", host]


def _jump_forwarding_failed(message: str) -> bool:
    lines = message.splitlines()
    if lines and lines[0].startswith("Authenticated to "):
        lines = lines[1:]
    if not lines or not lines[0].startswith("channel 0: open failed: "):
        return False
    reason = lines[0][len("channel 0: open failed: "):]
    if not (reason.startswith("connect failed: ") or reason == "administratively prohibited"
            or reason.startswith("administratively prohibited: ")):
        return False
    if len(lines) < 2 or lines[1] != "stdio forwarding failed":
        return False
    rest = lines[2:]
    for tail in ("kex_exchange_identification: Connection closed by remote host",
                 "Connection closed by UNKNOWN port 65535"):
        if rest and rest[0] == tail:
            rest = rest[1:]
    return not rest


def _banner_exchange_timed_out(message: str) -> bool:
    lines = message.splitlines()
    if lines and lines[0].startswith("Authenticated to "):
        hop = lines[0][len("Authenticated to "):]
        if hop.strip() and "\r" not in hop:
            lines = lines[1:]
    if not lines or lines[0] != "Connection timed out during banner exchange":
        return False
    if len(lines) == 1:
        return True
    detail = lines[1]
    if len(lines) > 2 or not detail.startswith("Connection to ") or not detail.endswith(" timed out"):
        return False
    host, sep, port = detail[len("Connection to "):-len(" timed out")].rpartition(" port ")
    return bool(sep and host.strip() and "\r" not in host and port.isascii() and port.isdigit())


def connection_failure(stderr: bytes) -> str | None:
    """src/mux/machines.rs connection_failure: the dial errors that allow the next route. Raw SSH text never leaves."""
    if len(stderr) > 4096:
        return None
    try:
        message = stderr.decode("utf-8")
    except UnicodeDecodeError:
        return None
    if _banner_exchange_timed_out(message):
        return "connection timed out"
    message = message.rstrip()
    if "\r" in message or "\n" in message:
        return "jump forwarding failed" if _jump_forwarding_failed(message) else None
    if message.startswith("ssh: Could not resolve hostname "):
        return "name resolution failed"
    if not message.startswith("ssh: connect to host ") or ": " not in message[len("ssh: connect to host "):]:
        return None
    reason = message[len("ssh: connect to host "):].rpartition(": ")[2]
    return {"Connection refused": "connection refused", "Connection timed out": "connection timed out",
            "Operation timed out": "connection timed out", "No route to host": "unreachable",
            "Network is unreachable": "unreachable", "Host is down": "unreachable"}.get(reason)


def kovans_ssh(kovan: Path | str):
    """subprocess.run for the questions below, with the ssh and the PATH that KOVAN itself would take (src/tools.rs): one
    from outside of the folder in which somebody stands. KOVAN is asked once, and only when there is something to run. It
    names the variables that ssh must not get, too, and refuses a KOVAN_SSH_CONFIG that lies in that folder.
    The window of a machine needs no such look: iTerm2 starts its ssh, with the PATH that iTerm2 has."""
    known: list[str] = []

    def run(argv: list[str], *, env: dict[str, str], **options):
        if not known:
            try:
                done = subprocess.run([str(kovan), "internal-program", "ssh"], capture_output=True, env=env,
                                      stdin=subprocess.DEVNULL, timeout=10)
            except subprocess.TimeoutExpired:
                raise LinkError("kovan did not answer within 10 seconds") from None
            told = done.stdout.split(b"\0")
            if done.returncode != 0 or len(told) < 3 or told[-1] or not told[0].startswith(b"/"):
                said = done.stderr.decode("utf-8", "replace").strip().removeprefix("kovan: ")
                if done.returncode == 0 or "internal-program" in said or "--help" in said:
                    raise LinkError(f"{kovan} is too old for this front end: it does not say which ssh it takes")
                raise LinkError(said or f"kovan exited {done.returncode}")
            known.extend(os.fsdecode(part) for part in told[:-1])
        program, path, *without = known
        env = {name: value for name, value in env.items() if name not in without}
        return subprocess.run([program, *argv[1:]], env={**env, "PATH": path}, **options)
    return run


def choose_route(m: Machine, run) -> str:
    """The first alias that answers a payload-free `true`; the next one only after a recognised dial error."""
    if m.ssh is None:
        raise LinkError(f"{m.name}: not an SSH machine")
    if len(m.ssh) == 1:
        return m.ssh[0]
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    failures = []
    for index, alias in enumerate(m.ssh):
        last = index + 1 == len(m.ssh)
        argv = ssh_prefix(alias, tty=False, last=last, verbose=True) + ["true"]
        try:
            done = run(argv, stdin=subprocess.DEVNULL, capture_output=True, timeout=7, env=env)
        except subprocess.TimeoutExpired:
            failures.append(f"{alias}: endpoint unavailable")
            break
        if done.returncode == 0:
            return alias
        reason = connection_failure(done.stderr) if done.returncode == SSH_UNREACHABLE and not done.stdout else None
        failures.append(f"{alias}: {reason or 'endpoint unavailable or request refused'}")
        if reason is None or last:
            break
    raise LinkError(f"{m.name}: no SSH route answered ({', '.join(failures)})")


def remote_core_layout(program: str) -> tuple[str, str | None]:
    """(first choice, fallback) in core_path order: bin layout has no fallback; a checkout uses core/ beside, else above."""
    directory = PurePosixPath(program).parent
    if directory.name == "bin":
        return str(directory.parent / "lib/kovan/tmux"), None
    return str(directory / "core/tmux"), str(directory.parent / "core/tmux")


def _probe_code(m: Machine, run, *test: str, command: str = "test", host: str | None = None) -> int:
    host = host or m.ssh[0]
    argv = ssh_prefix(host, tty=False) + [command, *test]
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    code = run(argv, stdin=subprocess.DEVNULL, capture_output=True, timeout=15, env=env).returncode
    if code == SSH_UNREACHABLE:
        raise LinkError(f"{m.name}: cannot reach {host} over ssh")
    return code


def _probe(m: Machine, run, *test: str, command: str = "test", host: str | None = None) -> bool:
    return _probe_code(m, run, *test, command=command, host=host) == 0


def remote_core(m: Machine, run, host: str | None = None) -> str:
    """The core next to the remote kovan: the same choice as core_path (a regular file beside wins, executable or not),
    then it must be an executable regular file. The remote kovan itself must be an executable regular file."""
    if m.program is None:
        raise LinkError(f"{m.name}: set program = the absolute path of the remote kovan, so its own core is used")
    host = host or m.ssh[0]
    if not _probe(m, run, "-f", m.program, "-a", "-x", m.program, host=host):
        raise LinkError(f"{m.name}: {m.program} is not an executable file on {host}")
    first, fallback = remote_core_layout(m.program)
    chosen = first if fallback is None or _probe(m, run, "-f", first, host=host) else fallback
    if not _probe(m, run, "-f", chosen, "-a", "-x", chosen, host=host):
        raise LinkError(f"{m.name}: the KOVAN core {chosen} is missing or not executable on {host}")
    return chosen


def remote_managed(m: Machine, run, host: str | None = None) -> bool:
    """KOVAN's activity feed on the remote side: its environment variable, or an activity.toml in the remote prefix."""
    config = str(PurePosixPath(m.program).parent.parent / "lib/kovan/activity.toml")
    # Only exit 1 means "absent". Any other answer (a missing printenv, a test error) cannot rule the feed out: managed,
    # failing closed like the local rule.
    return (_probe_code(m, run, "KOVAN_ACTIVITY_FILE", command="printenv", host=host) != 1
            or _probe_code(m, run, "-e", config, "-o", "-L", config, host=host) != 1)


def machine_argv(m: Machine, kovan: Path | str, local_core: Path | str, session: str | None = None,
                 run=None, probe: bool = True) -> list[str]:
    """The window command for one machine. Checks the entry again: callers may build a Machine directly."""
    check_entry(m)
    run = run or kovans_ssh(kovan)
    if session is not None:
        session_name(session)
    target = m.target(session)
    if m.ssh is None:
        if m.socket is not None:
            check_socket(m.socket)
        if m.input and not managed(Path(kovan), socket_path(local_core, target)):
            return attach_argv(local_core, target)
        return monitor_argv(kovan, target)
    if not m.input and m.program is None:
        raise LinkError(f"{m.name}: set program = the absolute path of the remote kovan")
    if not probe:
        host = m.ssh[0] if len(m.ssh) == 1 else f"<first answering of {','.join(m.ssh)}>"
        if not m.input:
            return ssh_prefix(host, tty=True) + monitor_argv(m.program, target)
        return ssh_prefix(host, tty=True) + attach_argv(f"<core next to {m.program}, probed when opened>", target)
    host = choose_route(m, run)
    if not m.input:
        return ssh_prefix(host, tty=True) + monitor_argv(m.program, target)
    core = remote_core(m, run, host)
    if remote_managed(m, run, host):
        return ssh_prefix(host, tty=True) + monitor_argv(m.program, target)
    return ssh_prefix(host, tty=True) + attach_argv(core, target)


def window_title(m: Machine) -> str:
    """Display only: the colony label never changes what the window may do."""
    return f"KOVAN {m.name}" + (f" ({COLONIES[m.colony]})" if m.colony else "")


def plan(machines: list[Machine], kovan: Path | str, local_core: Path | str, session: str | None = None,
         run=None, probe: bool = True) -> list[tuple[Machine, list[str]]]:
    run = run or kovans_ssh(kovan)      # one question to KOVAN for all of them
    return [(m, machine_argv(m, kovan, local_core, session, run, probe)) for m in machines]



# --- KOVAN's machine JSON, read only (docs/json-api.md "Machines"; src/mux/machines.rs Pin, Row, Status, Receipt) ---

U32, U64 = 2**32 - 1, 2**64 - 1
ROW_STATES = {"idle", "working", "blocked", "down", "done", "unknown", "shell"}


def _int(value, limit: int) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= limit


@dataclass(frozen=True)
class Pin:
    server: int
    started: int
    session: int
    window: int
    pane: int
    pid: int

    def encode(self) -> str:
        return f"{self.server}.{self.started}.{self.session}.{self.window}.{self.pane}.{self.pid}"


def parse_pin(value) -> Pin:
    """A Pin object (exactly its six fields) or its encoding; the encoding must round-trip exactly, and the server PID
    and start time are non-zero (src/mux/machines.rs Pin::parse)."""
    limits = {"server": U32, "started": U64, "session": U32, "window": U32, "pane": U32, "pid": U32}
    if isinstance(value, str):
        parts = value.split(".")
        if len(parts) != 6 or not all(p.isascii() and p.isdigit() for p in parts):
            raise LinkError("invalid pane identity")
        fields = dict(zip(limits, map(int, parts)))
    elif isinstance(value, dict) and set(value) == set(limits):
        fields = value
    else:
        raise LinkError("invalid pane identity")
    if not all(_int(fields[k], lim) for k, lim in limits.items()):
        raise LinkError("invalid pane identity")
    pin = Pin(**{k: fields[k] for k in limits})
    if pin.server == 0 or pin.started == 0 or (isinstance(value, str) and pin.encode() != value):
        raise LinkError("invalid pane identity")
    return pin


@dataclass(frozen=True)
class Row:
    machine: str
    session: str
    name: str
    state: str
    task: str
    pin: Pin
    active: bool
    available: bool
    target: str


@dataclass(frozen=True)
class Status:
    machine: str
    online: bool
    route: str | None
    panes: tuple[Row, ...]


@dataclass(frozen=True)
class Inventory:
    complete: bool
    machines: tuple[Status, ...]


def _row(machine: str, raw) -> Row:
    if not isinstance(raw, dict) or not {"session", "name", "state", "task", "pin", "available"} <= set(raw):
        raise LinkError("invalid inventory row")
    texts = [raw[k] for k in ("session", "name", "state", "task")] + [raw.get("target", ""), raw.get("team", "")]
    if not all(isinstance(t, str) for t in texts) or raw["state"] not in ROW_STATES:
        raise LinkError("invalid inventory row")
    if not isinstance(raw["available"], bool) or not isinstance(raw.get("active", False), bool):
        raise LinkError("invalid inventory row")
    viewport = raw.get("viewport")
    if viewport is not None and not (isinstance(viewport, list) and len(viewport) == 2
                                     and all(_int(v, 65535) for v in viewport)):
        raise LinkError("invalid inventory row")
    if "jobs" in raw and raw["jobs"] is not None and not _int(raw["jobs"], U64):
        raise LinkError("invalid inventory row")
    pin = parse_pin(raw["pin"])
    target = raw.get("target", "")
    if target and target != f"{machine}/{pin.encode()}":
        raise LinkError("inventory target does not name its machine and pin")
    return Row(machine, raw["session"], raw["name"], raw["state"], raw["task"], pin, raw.get("active", False),
               raw["available"], target)


def parse_inventory(text: str | bytes, configured: list[Machine] | None = None) -> Inventory:
    """`kovan machines FILE --json`: version 1, one Status per configured machine, panes empty when offline."""
    try:
        data = json.loads(text)
    except (ValueError, UnicodeDecodeError):
        raise LinkError("invalid inventory") from None
    # type check: True == 1 in Python, so a boolean version must not pass as 1
    if not isinstance(data, dict) or type(data.get("version")) is not int or data["version"] != 1 \
            or not isinstance(data.get("complete"), bool) \
            or not isinstance(data.get("machines"), list):
        raise LinkError("invalid inventory")
    statuses = []
    for raw in data["machines"]:
        if not isinstance(raw, dict) or not isinstance(raw.get("machine"), str) \
                or not isinstance(raw.get("online"), bool) or not isinstance(raw.get("panes"), list):
            raise LinkError("invalid inventory")
        route = raw.get("route")
        if route is not None and not (isinstance(route, str) and host_name(route)):
            raise LinkError("invalid inventory")
        rows = tuple(_row(raw["machine"], r) for r in raw["panes"])
        if not raw["online"] and rows:
            raise LinkError("an offline machine lists panes")
        if len({(r.pin.session, r.pin.pane) for r in rows}) != len(rows):
            raise LinkError("a pane is listed twice")
        statuses.append(Status(raw["machine"], raw["online"], route, rows))
    if data["complete"] != all(st.online for st in statuses):
        raise LinkError("inventory 'complete' disagrees with its machines")
    if configured is not None and [st.machine for st in statuses] != [m.name for m in configured]:
        raise LinkError("inventory machines differ from the machines file")
    return Inventory(data["complete"], tuple(statuses))


@dataclass(frozen=True)
class Receipt:
    request: str
    id: str
    to: Pin
    state: str


def parse_receipt(text: str | bytes, request: str | None = None) -> Receipt:
    """The one receipt `transfer` prints: exactly request, id, to (an encoded pin) and state."""
    try:
        data = json.loads(text)
    except (ValueError, UnicodeDecodeError):
        raise LinkError("invalid transfer receipt") from None
    if not isinstance(data, dict) or set(data) != {"request", "id", "to", "state"} \
            or not all(isinstance(data[k], str) and data[k] for k in data):
        raise LinkError("invalid transfer receipt")
    if request is not None and data["request"] != request:
        raise LinkError("the receipt answers another request")
    return Receipt(data["request"], data["id"], parse_pin(data["to"]), data["state"])


@dataclass(frozen=True)
class Seat:
    """A roster row: read only. It is never a target, so it carries no pin, socket or pane."""
    codename: str
    role: str
    terminal_backend: str
    agent_ready: bool
    alive: bool
    registered: bool | None = None
    session: str | None = None

    def line(self) -> str:
        if self.registered is False:
            return f"{self.codename} · local only · unregistered"
        state = "ready" if self.agent_ready else "present" if self.alive else "offline"
        return f"{self.codename} · {self.role} · {self.terminal_backend} · {state}"


def parse_roster(text: str | bytes) -> list[Seat]:
    """`roster --json`: the five roster fields; with --local, registered rows and local-only rows (docs/json-api.md)."""
    try:
        data = json.loads(text)
    except (ValueError, UnicodeDecodeError):
        raise LinkError("invalid roster") from None
    if not isinstance(data, list):
        raise LinkError("invalid roster")
    seats = []
    for raw in data:
        if not isinstance(raw, dict):
            raise LinkError("invalid roster")
        base = {"codename", "role", "terminal_backend", "agent_ready", "alive"}
        if not base <= set(raw) or not all(isinstance(raw[k], str) for k in ("codename", "role", "terminal_backend")) \
                or not all(isinstance(raw[k], bool) for k in ("agent_ready", "alive")):
            raise LinkError("invalid roster")
        registered = raw.get("registered")
        if registered is False:
            if set(raw) != base | {"registered", "pane_present", "session"} or raw["role"] != "local-only" \
                    or raw["agent_ready"] or raw["alive"] or raw["pane_present"] is not True \
                    or raw["terminal_backend"] != "tmux" or not isinstance(raw["session"], str):
                raise LinkError("invalid local roster row")
            session_name(raw["codename"])
            seats.append(Seat(raw["codename"], "local-only", "tmux", False, False, False, raw["session"]))
            continue
        if set(raw) - {"registered"} != base or registered not in (None, True):
            raise LinkError("invalid roster")
        seats.append(Seat(raw["codename"], raw["role"], raw["terminal_backend"], raw["agent_ready"], raw["alive"],
                          registered))
    return seats


def inventory_lines(inv: Inventory) -> list[str]:
    """KOVAN's text form: `NAME · online|unavailable`, then `NAME/PIN SESSION LABEL STATE`."""
    out = []
    for st in inv.machines:
        via = f" via {st.route}" if st.route else ""
        out.append(f"{st.machine} · {'online' + via if st.online else 'unavailable'}")
        out += [f"  {r.target or st.machine + '/' + r.pin.encode()}  {r.session}  {r.name}  {r.state}"
                for r in st.panes]
    return out

def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 machines",
                                description="One iTerm2 window per machine of a KOVAN machines file.")
    p.add_argument("machines", help="machines.toml")
    p.add_argument("-t", dest="session", metavar="SESSION", help="session to attach on every input machine")
    p.add_argument("--kovan", metavar="PATH", help="local kovan executable (default: kovan on PATH)")
    p.add_argument("--dry-run", action="store_true", help="print one window command per machine; no network")
    p.add_argument("--json", action="store_true", help="print KOVAN's live inventory as JSON; opens no window")
    p.add_argument("--list", action="store_true", help="print KOVAN's live inventory as text; opens no window")
    return p


def inventory_main(a) -> int:
    """`kovan machines FILE --json`, checked against KOVAN's schema and the file; exit 1 when a machine is offline."""
    kovan = kovan_executable(a.kovan)
    machines = load(a.machines, kovan)
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    done = subprocess.run([str(kovan), "machines", a.machines, "--json"], capture_output=True, env=env,
                          stdin=subprocess.DEVNULL, timeout=30)
    if done.returncode not in (0, 1) or not done.stdout:
        raise LinkError(f"kovan machines exited {done.returncode}")
    inv = parse_inventory(done.stdout, machines)
    if a.json:
        print(done.stdout.decode("utf-8").rstrip("\n"))
    else:
        print("\n".join(inventory_lines(inv)))
    return 0 if inv.complete else 1


def main(argv: list[str] | None = None) -> int:
    from .core_link import open_window

    a = parser().parse_args(argv)
    try:
        if a.session is not None:
            session_name(a.session)
        if a.json or a.list:
            if a.dry_run or a.session is not None or (a.json and a.list):
                raise LinkError("--json and --list read the inventory only: no -t, --dry-run or both")
            return inventory_main(a)
        kovan = kovan_executable(a.kovan)
        machines = load(a.machines, kovan)
        core = checked_core(kovan) if any(m.input for m in machines if m.ssh is None) else ""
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
            results.append(f"{m.name} {await open_window(connection, command, window_title(m))}")

    iterm2.run_until_complete(run)
    print("\n".join(f"kovan-iterm2: {r}" for r in results))
    return 0 if len(results) == len(windows) else 1


if __name__ == "__main__":
    sys.exit(main())
