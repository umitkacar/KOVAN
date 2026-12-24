"""Toolbelt: KOVAN's screens as iTerm2 Toolbelt web views, and 'focus this pane' as a native iTerm2 focus.

    kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] [--kovan PATH] toolbelt [--groups FILE] [--flow-project NAME] [--flow-member NAME]

Starts the local view server (server.py, 127.0.0.1 only, a fresh token per run) fed by KOVAN's own JSON (KovanSource),
registers one Toolbelt web view per screen (Sidebar, Board, Home, Inbox, Flow) and keeps running while iTerm2 shows them.
A form post in a view focuses the pane through the iTerm2 tmux integration: only tabs of the tmux connection whose
gateway session carries this core's identity (core_link.VARIABLE) AND whose process is exactly this client
(core_link.runs_client) are searched, so neither the same %N on another server nor a session that merely set the
marker is ever focused. Nothing is ever typed into a session.
"""
from __future__ import annotations

import argparse
import asyncio
import os
import re
import sys

from . import core_link as cl
from .live import owns
from .server import REGISTRY as _REGISTRY

# Toolbelt order and titles come from the server's registry; VIEWS lists the views every server has.
VIEWS = tuple((view.name, view.title) for view in _REGISTRY if not view.optional)
PANE = re.compile(r"%([0-9]{1,9})\Z")


def pane_number(pane_id: str) -> int:
    """'%12' -> 12; anything else is refused (the view server already checks the form field)."""
    m = PANE.match(pane_id) if isinstance(pane_id, str) else None
    if not m:
        raise ValueError(f"not a pane id: {pane_id!r}")
    return int(m.group(1))


def tool_identifier(name: str) -> str:
    return f"com.github.umitkacar.kovan.{name}"


def is_gateway(marker: str | None, process: str | None, argv: list[str]) -> bool:
    """A tmux gateway session is ours only when it carries this client's identity and its process is this client.
    Any program can set a user variable, so the marker alone is never enough (same rule as core_link.open_window).
    Without -t the client is any session of this route, as for the badges (live.owns): `kovan-iterm2 start` attaches with
    `-t =main`, while the Toolbelt of the AutoLaunch entry names no session. Pane ids are unique on one server."""
    if "-t" in argv:
        return marker == cl.identity(argv) and cl.runs_client(process, argv)
    return owns(process, marker, argv)


async def owned_connections(connection, argv: list[str]) -> list[str]:
    """Connection ids of the iTerm2 tmux connections whose gateway session is this client (is_gateway)."""
    import iterm2

    owned = []
    for c in await iterm2.async_get_tmux_connections(connection):
        gateway = c.owning_session
        if gateway is None:
            continue
        marker = await gateway.async_get_variable(cl.VARIABLE)
        process = cl.process_args(await gateway.async_get_variable("pid"))
        if is_gateway(marker, process, argv):
            owned.append(c.connection_id)
    return owned


INBOX_EVERY = 2.0  # seconds between two `kovan inbox --json` reads


def poll_once(read_inbox, policy, log=None) -> tuple:
    """One poll: read KOVAN's inbox, let the attention policy pick what is new. A read or parse failure sends
    nothing and leaves the policy's history as it was (attention.py: partial reports never change history); `log`
    (a StateLog) hears the failure class or the recovery, so a lasting failure is reported once, not every round."""
    import subprocess

    from .attention import parse_inbox

    try:
        inbox = parse_inbox(read_inbox())
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError) as exc:
        if log is not None:
            log.failed(type(exc).__name__)
        return ()
    if log is not None:
        log.ok()
    return policy.update(inbox).notifications  # an incomplete report gives no notifications (attention.py)


class StateLog:
    """Prints a line only when the inbox state changes (unavailable for a reason, or back), never once per round:
    with no KOVAN server yet (AutoLaunch starts with iTerm2) the round fails every INBOX_EVERY seconds."""

    def __init__(self, write=None, *, source: str = "KOVAN inbox", waiting: str = "notifications"):
        self.write = write or (lambda line: print(line, file=sys.stderr, flush=True))
        self.source, self.waiting = source, waiting
        self.last: str | None = None

    def failed(self, reason: str) -> None:
        if reason != self.last:
            self.write(f"kovan-iterm2: {self.source} unavailable ({reason}); {self.waiting} wait for it")
            self.last = reason

    def ok(self) -> None:
        if self.last is not None:
            self.write(f"kovan-iterm2: {self.source} available again; {self.waiting} resumed")
            self.last = None


def pick_gateway(connections, owned) -> str | None:
    """From (connection id, gateway session id or None) pairs, the gateway of the first OWNED connection."""
    for connection_id, session_id in connections:
        if connection_id in owned and session_id is not None:
            return session_id
    return None


async def gateway_session(connection, argv: list[str]) -> str | None:
    """The session id of this exact client's tmux gateway (the front end's own session), or None."""
    import iterm2

    owned = set(await owned_connections(connection, argv))
    pairs = [(c.connection_id, c.owning_session.session_id if c.owning_session is not None else None)
             for c in await iterm2.async_get_tmux_connections(connection)]
    return pick_gateway(pairs, owned)


async def watch_inbox(connection, argv: list[str], read_inbox, policy, every: float = INBOX_EVERY) -> None:
    """Poll the inbox and post new attention items as notifications into this client's gateway session."""
    import iterm2

    from . import notify

    log = StateLog()
    while True:
        try:
            # The window comes first: the policy names an item once, so without a window nothing may be asked of it.
            own = await gateway_session(connection, argv)
            items = await asyncio.to_thread(poll_once, read_inbox, policy, log) if own is not None else ()
            if items:
                await notify.post(await iterm2.async_get_app(connection), own, items)
        except Exception as exc:  # noqa: BLE001 - one failed iTerm2 call must not end notifications
            print(f"kovan-iterm2: notification round failed: {type(exc).__name__}", file=sys.stderr, flush=True)
        await asyncio.sleep(every)


async def focus_pane(connection, argv: list[str], pane_id: str) -> bool:
    """Activate the iTerm2 session that shows pane_id of the core attached with the client `argv`. False when not
    shown."""
    import iterm2

    number = pane_number(pane_id)
    app = await iterm2.async_get_app(connection)
    owned = await owned_connections(connection, argv)
    if not owned:
        return False
    for window in app.windows:
        for tab in window.tabs:
            if tab.tmux_connection_id not in owned:
                continue
            for session in tab.sessions:
                if await session.async_get_variable("tmuxWindowPane") == number:
                    await session.async_activate()
                    await app.async_activate(raise_all_windows=False)
                    return True
    return False


TOOLBELT_MENU = "Show Toolbelt"     # iterm2.MainMenu.Toolbelt.SHOW_TOOLBELT identifier (a toggle)


class ITerm2Api:
    """The few iTerm2 calls the native actions use; a narrow seam so unit tests can record them."""

    async def toolbelt_shown(self, connection) -> bool:
        import iterm2
        return bool((await iterm2.MainMenu.async_get_menu_item_state(connection, TOOLBELT_MENU)).checked)

    async def toggle_toolbelt(self, connection) -> None:
        import iterm2
        await iterm2.MainMenu.async_select_menu_item(connection, TOOLBELT_MENU)

    async def current_session(self, connection):
        import iterm2
        app = await iterm2.async_get_app(connection)
        window = app.current_terminal_window
        tab = window.current_tab if window is not None else None
        return tab.current_session if tab is not None else None


async def native_action(connection, action: str, api: ITerm2Api | None = None) -> bool:
    """close: hide the Toolbelt of the key window (only when it is shown; the menu item toggles).
    back: give keyboard focus back to the terminal session the user was in. False = nothing to act on."""
    api = api or ITerm2Api()
    if action == "close":
        if not await api.toolbelt_shown(connection):
            return False
        await api.toggle_toolbelt(connection)
        return True
    if action == "back":
        session = await api.current_session(connection)
        if session is None:
            return False
        await session.async_activate(select_tab=True, order_window_front=True)
        return True
    raise ValueError(f"unknown native action: {action!r}")


async def register(connection, server) -> list[str]:
    import iterm2

    names = []
    for view in server.available_views():
        name, title = view.name, view.title
        await iterm2.tool.async_register_web_view_tool(connection, f"KOVAN {title}", tool_identifier(name), False,
                                                       server.url(name))
        names.append(name)
    return names


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 toolbelt", description="KOVAN's screens as iTerm2 Toolbelt views.")
    route = p.add_mutually_exclusive_group()
    route.add_argument("-L", dest="server", metavar="SERVER")
    route.add_argument("-S", dest="socket", metavar="SOCKET")
    p.add_argument("-t", dest="session", metavar="SESSION")
    p.add_argument("--kovan", metavar="PATH")
    p.add_argument("--groups", metavar="FILE", help="KOVAN home groups file for the Home view")
    p.add_argument("--flow-project", metavar="NAME", help="Show live project status instead of handoff history")
    p.add_argument("--flow-member", metavar="NAME", help="Include unread mail for this project member")
    p.add_argument("--desk-machines", metavar="FILE",
                   help="machines file for the Desk view (default: this server alone, as `kovan desk`)")
    p.add_argument("--review-dir", metavar="DIR", help="Show `kovan review` of this repository as the Review view")
    p.add_argument("--fleet", metavar="HOST=FILE", action="append", default=[],
                   help="saved `inbox --json` file for the Fleet view (repeat for each host; `kovan fleet --html`)")
    return p


def state_dir(create: bool = True):
    """This user's private kovan-iterm2 state directory (mode 0700, owned by this user), or a LinkError."""
    import os
    import stat
    from pathlib import Path

    base = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "kovan-iterm2"
    if create:
        base.mkdir(mode=0o700, parents=True, exist_ok=True)
    info = os.lstat(base)
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
        raise cl.LinkError(f"{base} must be a private directory of this user (mode 0700)")
    return base


VIEWS_FILE = "toolbelt-views.json"


def process_command(pid: int) -> str | None:
    """The full command line of a process of this user (`ps -o command=`), or None."""
    import subprocess

    try:
        out = subprocess.run(["/bin/ps", "-ww", "-o", "command=", "-p", str(pid)], capture_output=True, text=True,
                             timeout=5, check=False)
    except (OSError, subprocess.SubprocessError):
        return None
    line = out.stdout.strip()
    return line if out.returncode == 0 and line and "\n" not in line else None


def write_views_file(server, names: list[str]) -> None:
    """Record this Toolbelt process and its registered view URLs (0600, atomic) so `kovan-iterm2 home` can reveal a
    registered view; removed again when the process ends (forget_views_file)."""
    import json
    import os
    import tempfile

    base = state_dir()
    command = process_command(os.getpid())
    if command is None:
        return                              # without our own command line a stale record could not be told apart
    record = {"pid": os.getpid(), "command": command, "views": {name: server.url(name) for name in names}}
    fd, temporary = tempfile.mkstemp(dir=base, prefix=".views-")
    with os.fdopen(fd, "w") as f:
        json.dump(record, f)
    os.replace(temporary, base / VIEWS_FILE)


def forget_views_file() -> None:
    import contextlib
    import json
    import os

    try:
        path = state_dir(create=False) / VIEWS_FILE
        with contextlib.suppress(OSError, ValueError):
            if json.loads(path.read_text()).get("pid") == os.getpid():
                path.unlink()              # only this process's own record (a newer Toolbelt may have replaced it)
    except (OSError, cl.LinkError):
        pass


def registered_view_url(name: str) -> str | None:
    """The URL of a view a live Toolbelt process of this user registered, or None (no record, a stale record of a
    dead process, a foreign or malformed file)."""
    import json
    import os
    import stat

    try:
        path = state_dir(create=False) / VIEWS_FILE
        info = os.lstat(path)                                   # a link is refused, never followed
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or stat.S_IMODE(info.st_mode) != 0o600:
            return None
        record = json.loads(path.read_text())
        pid, url = record.get("pid"), record.get("views", {}).get(name)
        if type(pid) is not int or pid <= 0 or not isinstance(url, str) or not url.startswith("http://127.0.0.1:"):
            return None
        os.kill(pid, 0)
        command = record.get("command")
        if not isinstance(command, str) or process_command(pid) != command:
            return None                                         # the pid now belongs to another process
    except (OSError, ValueError, AttributeError, cl.LinkError):
        return None
    return url


VIEWS_EVERY = 5.0  # seconds between two looks at whose views the Toolbelt shows
# One registration makes the views anew in every window of iTerm2, so it is counted: at most so many while iTerm2 runs.
VIEWS_BACK = 5


async def keep_views(connection, server, names: list[str], every: float = VIEWS_EVERY, add=register) -> None:
    """Put our views back when nobody's are there. Another Toolbelt of this user (`kovan-iterm2 desk`, `toolbelt`) takes
    the same places in iTerm2; when it ends, they would show a server that is gone until iTerm2 starts again."""
    missing = back = 0
    while names and back < VIEWS_BACK:
        await asyncio.sleep(every)
        try:
            missing = missing + 1 if await asyncio.to_thread(registered_view_url, names[0]) is None else 0
            if missing < 2:                 # one look can fail on a busy computer
                continue
            missing, back = 0, back + 1
            names = await add(connection, server)
            await asyncio.to_thread(write_views_file, server, names)
        except Exception as exc:  # noqa: BLE001 - one failed iTerm2 call must not end the views
            print(f"kovan-iterm2: views not put back: {type(exc).__name__}", file=sys.stderr, flush=True)


async def reveal_view(connection, name: str, url: str) -> None:
    """Show an already registered Toolbelt view: iTerm2 reveals a tool registered again under the same identifier."""
    import iterm2

    title = dict(VIEWS).get(name, name.capitalize())
    await iterm2.tool.async_register_web_view_tool(connection, f"KOVAN {title}", tool_identifier(name), True, url)


def _toml_string(text: str) -> str:
    """A TOML basic string: backslash and quote escaped (control characters never reach here: check_socket)."""
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def session_groups(session_names: list[str]) -> str:
    """KOVAN groups TOML with one group per session (name = session), the same picture Home gives for panes no
    group claims. Names that fail KOVAN's session rule are skipped; at least one session is required."""
    names = []
    for name in session_names:
        try:
            names.append(cl.session_name(name))
        except cl.LinkError:
            continue
    if not names:
        raise ValueError("no KOVAN session on this server yet")
    return "".join(f"[[group]]\nname = {_toml_string(n)}\nsession = {_toml_string(n)}\n\n" for n in names)


def _session_groups_file(core, target) -> str:
    """Write session_groups() for the sessions on this route to one private file per route in the state directory
    (atomic replace) and return its path; read again at every Home request, so new sessions appear."""
    import hashlib
    import os
    import subprocess
    import tempfile

    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    run = subprocess.run([str(core), "-f", "/dev/null", *target.route(), "list-sessions", "-F", "#{session_name}"],
                         capture_output=True, text=True, timeout=5, env=env, stdin=subprocess.DEVNULL)
    if run.returncode != 0:
        raise ValueError("no KOVAN server on this route yet")
    text = session_groups(run.stdout.splitlines())
    base = state_dir()
    route = target.socket or f"-L {target.server or cl.DEFAULT_SERVER}"
    path = base / f"home-{hashlib.sha256(route.encode()).hexdigest()[:16]}.toml"
    fd, temporary = tempfile.mkstemp(dir=base, prefix=".home-")
    with os.fdopen(fd, "w") as f:
        f.write(text)
    os.replace(temporary, path)
    return str(path)


def _route_machines_file(target) -> tuple[str, str]:
    """One private file per route, rewritten at each start, in a 0700 state directory of this user: no directory is
    left behind per start (a reader of #219). The directory must be a real directory owned by this user, mode 0700.
    Returns the path and the name of its one machine."""
    import hashlib
    import tempfile

    base = state_dir()
    name = target.server or "desk"      # a socket's file name need not pass the session-name rule
    line = (f"socket = {_toml_string(target.socket)}" if target.socket
            else f"server = {_toml_string(target.server or cl.DEFAULT_SERVER)}")
    route = target.socket or f"-L {target.server or cl.DEFAULT_SERVER}"
    path = base / f"desk-{hashlib.sha256(route.encode()).hexdigest()[:16]}.toml"
    fd, temporary = tempfile.mkstemp(dir=base, prefix=".desk-")
    with os.fdopen(fd, "w") as f:
        f.write(f'[[machine]]\nname = "{name}"\n{line}\ninput = true\n')
    os.replace(temporary, path)
    return str(path), name


def desk_config(target, kovan, core, machines_file: str | None) -> dict:
    """What the Desk view reads: KOVAN's machines inventory for the given file, or for this one server (written to a
    private file in a 0700 directory, as `kovan desk` reads one server). A machine is shown writable only when it is
    configured with input = true and, for a local route, its socket is not managed by an activity feed."""
    from . import machines as mm

    if machines_file is None:
        machines_file, name = _route_machines_file(target)
        # Its content is known here, so the views of one server also open with a kovan that has no --config.
        machines = [mm.Machine(name=name, socket=target.socket,
                               server=None if target.socket else target.server or cl.DEFAULT_SERVER, input=True)]
    else:
        machines = mm.load(machines_file, kovan)
    inputs = {}
    for m in machines:
        writable = m.input
        if writable and m.ssh is None:
            writable = not cl.managed(kovan, cl.socket_path(core, m.target()))
        inputs[m.name] = writable
    return {"file": machines_file, "inputs": inputs, "kinds": {m.name: "ssh" if m.ssh else "local" for m in machines},
            "start": target.session}


def build(a: argparse.Namespace):
    """The view server and the coroutine that registers the views and posts notifications, from parsed options.
    Raises LinkError or OSError for a refusal the person must see."""
    target = cl.check_target(cl.Target(a.server, a.socket, a.session))
    kovan = cl.kovan_executable(a.kovan)
    core = cl.checked_core(kovan)
    from .server import FleetSource, KovanSource, ReviewSource, ViewServer

    base = [str(kovan), *target.route()]
    scoped = base + (["-t", target.session] if target.session else [])
    # KOVAN accepts -t before list, inbox and history but not before home (docs/cli.md, global options).
    desk = desk_config(target, kovan, core, getattr(a, "desk_machines", None))
    default_groups = None if a.groups else (lambda: _session_groups_file(core, target))
    session_source = KovanSource(scoped, a.groups)
    home_source = KovanSource(base, a.groups, desk, default_groups=default_groups)
    client = cl.attach_argv(core, target)
    state: dict = {}

    def focus(pane_id: str) -> bool:
        loop = state["loop"]
        return asyncio.run_coroutine_threadsafe(focus_pane(state["connection"], client, pane_id), loop).result(5)

    def source(name: str):
        return (home_source if name in ("home", "desk") else session_source)(name)

    def flow(thread: str):
        return home_source.flow(a.flow_project, a.flow_member, thread)

    def native(action: str) -> bool:
        loop = state["loop"]
        return asyncio.run_coroutine_threadsafe(native_action(state["connection"], action), loop).result(5)

    review = ReviewSource(str(kovan), os.path.abspath(a.review_dir)) if a.review_dir else None
    fleet = FleetSource(str(kovan), list(a.fleet)) if a.fleet else None
    server = ViewServer(source, focus, flow_source=flow if a.flow_project else None,
                        preview_source=home_source.preview, unsaved_source=home_source.unsaved, review_source=review,
                        native=native, fleet_source=fleet,
                        lifetime_of=lambda socket: cl.server_lifetime(core, cl.Target(None, socket, None)))

    async def run(connection):
        state["connection"], state["loop"] = connection, asyncio.get_running_loop()
        server.start()
        names = await register(connection, server)
        write_views_file(server, names)
        print(f"kovan-iterm2: Toolbelt views registered: {', '.join(names)} (View > Show Toolbelt)", flush=True)
        from .attention import NotificationPolicy
        keeper = asyncio.create_task(keep_views(connection, server, names))
        try:
            await watch_inbox(connection, client, lambda: session_source("inbox"), NotificationPolicy())  # until exit
        finally:
            keeper.cancel()
            forget_views_file()

    return server, run


async def autolaunch(connection) -> None:
    """Started by the iTerm2 AutoLaunch entry (autolaunch.py) when iTerm2 starts: the Toolbelt views for KOVAN's
    default server, with the kovan recorded at install time. A refusal is printed to iTerm2's Script Console and ends
    only this module."""
    try:
        server, run = build(parser().parse_args([]))
    except (cl.LinkError, OSError) as exc:
        print(f"kovan-iterm2: Toolbelt not started: {exc}", file=sys.stderr, flush=True)
        return
    try:
        await run(connection)
    finally:
        server.stop()


def main(argv: list[str] | None = None) -> int:
    cli = parser()
    a = cli.parse_args(argv)
    if a.flow_member and not a.flow_project:
        cli.error("--flow-member requires --flow-project")
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    try:
        server, run = build(a)
    except (cl.LinkError, OSError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    try:
        iterm2.run_until_complete(run)
    finally:
        server.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
