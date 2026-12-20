"""The state family live in iTerm2: badge, tab colour and status bar, fed by KOVAN's own `list --json`.

Started by the AutoLaunch entry (autolaunch.py) with iTerm2. Every LIST_EVERY seconds it reads `kovan list --json` for
KOVAN's default server, maps each pane to the iTerm2 session that shows it (only sessions of tmux connections whose
gateway is exactly this core's client, as the Toolbelt's focus does), and writes the changed badges and tab colours
(badges.Tracker). The status bar component reads the same snapshot. Nothing is typed into a session and the screen is
never read: the state comes only from KOVAN's JSON.
"""
from __future__ import annotations

import asyncio
import os
import subprocess
import sys
from collections.abc import Callable, Iterable

from . import core_link as cl
from .state import Pane, parse_list

LIST_EVERY = 2.0  # seconds between two `kovan list --json` reads


def sessions_from(pairs: Iterable[tuple[object, str]]) -> dict[int, str]:
    """(tmuxWindowPane value, session id) pairs -> {pane number: session id}. A value that is not a non-negative int
    (a session that is not a tmux pane) is skipped; the first session for a number wins (iTerm2 shows a pane once)."""
    out: dict[int, str] = {}
    for number, session_id in pairs:
        if type(number) is int and number >= 0 and number not in out:
            out[number] = session_id
    return out


class Snapshot:
    """The last good `list --json` and the session map it was applied with; the status bar reads it."""

    def __init__(self) -> None:
        self.panes: tuple[Pane, ...] = ()
        self.by_session: dict[str, Pane] = {}

    def update(self, panes: tuple[Pane, ...], sessions: dict[int, str]) -> None:
        from .badges import pane_number

        self.panes = panes
        self.by_session = {}
        for pane in panes:
            session = sessions.get(pane_number(pane.id))
            if session is not None:
                self.by_session[session] = pane

    def pane_for(self, session_id: str) -> Pane | None:
        return self.by_session.get(session_id)


def read_once(read_list: Callable[[], str | bytes], log=None) -> tuple[Pane, ...] | None:
    """One `list --json` read, parsed by state.parse_list. A failure (no server yet, kovan failed, a document state.py
    refuses) returns None and tells `log` (toolbelt.StateLog) once per failure class."""
    try:
        panes = parse_list(read_list())
    except (OSError, subprocess.SubprocessError, ValueError) as exc:
        if log is not None:
            log.failed(type(exc).__name__)
        return None
    if log is not None:
        log.ok()
    return panes


def route_client(process: str | None, base: list[str]) -> list[str] | None:
    """The exact client argv of a gateway on this route, any session: `base` (attach_argv without a session) itself, or
    base + ['-t', '=NAME'] with NAME passing KOVAN's session-name rule. Anything else (another core, route, an extra
    flag) is None. Session names hold no spaces, so the process text splits safely."""
    if process is None:
        return None
    joined = " ".join(base)
    if process == joined:
        return list(base)
    rest = process[len(joined):] if process.startswith(joined + " ") else None
    if rest is None:
        return None
    parts = rest.split(" ")
    if len(parts) != 3 or parts[0] != "" or parts[1] != "-t" or not parts[2].startswith("="):
        return None
    try:
        name = cl.session_name(parts[2][1:])
    except cl.LinkError:
        return None
    return [*base, "-t", "=" + name]


def owns(process: str | None, marker: object, base: list[str]) -> bool:
    """A tmux gateway is ours when its process is this core's client on this route (route_client) AND its marker is
    the identity of exactly that client argv: a session that merely runs the same command, or only carries a copied
    marker, is not."""
    argv = route_client(process, base)
    return argv is not None and marker == cl.identity(argv)


def plan_round(tracker, snapshot: Snapshot, panes: tuple[Pane, ...], sessions: dict[int, str],
               lifetime: tuple[int, int] | None | bool):
    """One round's plan: the status bar snapshot and the badge changes, with the server's lifetime so a restarted
    server (same %N, another pane; KOVAN's Pin) marks the old tabs stale instead of carrying their badges over.
    lifetime False (same_server: the server changed during the read) plans nothing and keeps the old snapshot: the
    list may mix two servers, and passing False on would mark every tab stale."""
    if lifetime is False:
        return ()
    snapshot.update(panes, sessions)
    return tracker.plan(panes, sessions, lifetime=lifetime)


def same_server(before: tuple[int, int] | None, after: tuple[int, int] | None) -> tuple[int, int] | None | bool:
    """The lifetime to plan with when the server did not change during the read; False when it did (skip the round:
    the list may mix two servers). No server before and after gives None (plan without a lifetime)."""
    return before if before == after else False


def read_all(read_session: Callable[[str], str | bytes], sessions: Iterable[str], log=None) -> tuple[Pane, ...] | None:
    """KOVAN's `list` prints ONE session (docs/cli.md list); the badges must cover every session of the server. Read
    each session, keep its panes in order (pane ids are unique on one tmux server; the first read of an id wins).
    A session that fails is skipped; when every session fails, or there is none, the round fails once in `log`."""
    panes: dict[str, Pane] = {}
    failure = None
    read_any = False
    for name in sessions:
        try:
            rows = parse_list(read_session(name))
        except (OSError, subprocess.SubprocessError, ValueError) as exc:
            failure = type(exc).__name__
            continue
        read_any = True
        for pane in rows:
            panes.setdefault(pane.id, pane)
    if not read_any:
        if log is not None:
            log.failed(failure or "no session")
        return None
    if log is not None:
        log.ok()
    return tuple(panes.values())


def server_sessions(core, target) -> list[str]:
    """The session names on this route, from the core itself (no session on a missing server)."""
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    try:
        run = subprocess.run([str(core), "-f", "/dev/null", *target.route(), "list-sessions", "-F", "#{session_name}"],
                             capture_output=True, text=True, timeout=5, env=env, stdin=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError):
        return []
    names = []
    for name in run.stdout.splitlines() if run.returncode == 0 else []:
        try:
            names.append(cl.session_name(name))
        except cl.LinkError:
            continue
    return names


async def owned_sessions(connection, base: list[str]) -> dict[int, str]:  # pragma: no cover - needs iTerm2
    """{pane number: session id} for every session of a tmux connection whose gateway is this core's client on this
    route (any session): the process is exactly that client and the gateway's marker is that client's identity."""
    import iterm2

    owned = set()
    for c in await iterm2.async_get_tmux_connections(connection):
        gateway = c.owning_session
        if gateway is None:
            continue
        process = cl.process_args(await gateway.async_get_variable("pid"))
        if owns(process, await gateway.async_get_variable(cl.VARIABLE), base):
            owned.add(c.connection_id)
    if not owned:
        return {}
    app = await iterm2.async_get_app(connection)
    pairs = []
    for window in app.windows:
        for tab in window.tabs:
            if tab.tmux_connection_id in owned:
                for session in tab.sessions:
                    pairs.append((await session.async_get_variable("tmuxWindowPane"), session.session_id))
    return sessions_from(pairs)


async def autolaunch(connection) -> None:  # pragma: no cover - needs iTerm2
    """Badges, tab colours and the status bar for KOVAN's default server, with the kovan recorded at install time."""
    import iterm2

    from . import badges, statusbar
    from .toolbelt import StateLog

    try:
        target = cl.check_target(cl.Target(None, None, None))
        kovan = cl.kovan_executable()
        core = cl.checked_core(kovan)
    except (cl.LinkError, OSError) as exc:
        print(f"kovan-iterm2: state not started: {exc}", file=sys.stderr, flush=True)
        return
    argv = [str(kovan), *target.route()]
    base = cl.attach_argv(core, target)            # no session: every session of this server
    snapshot = Snapshot()
    component, coro, why = statusbar.register(connection, snapshot.pane_for)
    await component.async_register(connection, coro, onclick=why)

    def read_session(name: str) -> bytes:
        env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
        return subprocess.run([*argv, "-t", name, "list"], capture_output=True, check=True, timeout=10, env=env,
                              stdin=subprocess.DEVNULL).stdout

    tracker, log = badges.Tracker(), StateLog(source="KOVAN list", waiting="badges and the status bar")
    while True:
        try:
            before = await asyncio.to_thread(cl.server_lifetime, core, target)
            names = await asyncio.to_thread(server_sessions, core, target)
            panes = await asyncio.to_thread(read_all, read_session, names, log)
            lifetime = same_server(before, await asyncio.to_thread(cl.server_lifetime, core, target))
            if panes is not None:
                sessions = await owned_sessions(connection, base)
                actions = plan_round(tracker, snapshot, panes, sessions, lifetime)
                if actions:
                    app = await iterm2.async_get_app(connection)
                    gone = set(await badges.apply(app, actions))
                    tracker.commit(a for a in actions if a.session not in gone)
        except Exception as exc:  # noqa: BLE001 - one failed iTerm2 call must not end the badges
            log.failed(f"iTerm2 call: {type(exc).__name__}")
        await asyncio.sleep(LIST_EVERY)
