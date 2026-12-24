"""`kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] keys detach|new-tab|zoom`: KOVAN's managed-session prefix keys
under tmux -CC (docs/keyboard.md: Ctrl-b d, Ctrl-b c, Ctrl-b z).

Under -CC the tmux prefix is not active, so Ctrl-b reaches the program in the pane. This command does the same three
things through the iTerm2 tmux gateway of exactly this client (core_link.VARIABLE + core_link.runs_client, as the
Toolbelt checks), with fixed tmux commands only; nothing is typed into a pane. Bind it to a key in iTerm2 (Settings >
Keys > Key Bindings) if you want the keys back. Measured on a private server (2026-12-20): new-window opens a native
tab, resize-pane -Z toggles the window's zoom flag (iTerm2's View > Maximize Active Pane does the same), detach-client
leaves 0 clients and every pane with the same process.
"""
from __future__ import annotations

import argparse
import sys

from . import core_link as cl

COMMANDS = {
    "detach": "detach-client",        # Ctrl-b d: every pane and its program keep running
    "new-tab": "new-window",          # Ctrl-b c: a new tmux window, shown by iTerm2 as a native tab
    "zoom": "resize-pane -Z",         # Ctrl-b z: zoom or unzoom the active pane of the active window
}


def command(action: str) -> str:
    if action not in COMMANDS:
        raise cl.LinkError(f"unknown key action {action!r}: detach, new-tab or zoom")
    return COMMANDS[action]


class ITerm2Api:
    """The two iTerm2 reads `send` needs, behind one narrow seam so the identity checks are testable without iTerm2."""

    async def owned(self, connection, argv: list[str]) -> list[str]:
        from .toolbelt import owned_connections
        return await owned_connections(connection, argv)

    async def connections(self, connection) -> list:
        import iterm2
        return await iterm2.async_get_tmux_connections(connection)


async def send(connection, argv: list[str], action: str, api: ITerm2Api | None = None) -> str:
    """Send the fixed command through this client's own tmux gateway. Exactly one owned connection, and only the
    connection with that id gets it: a tmux -CC client of another server (or a forged marker) never does."""
    api = api or ITerm2Api()
    text = command(action)
    owned = await api.owned(connection, argv)
    if len(owned) > 1:
        raise cl.LinkError(f"{len(owned)} windows of this server are attached: name one session with -t SESSION")
    if not owned:
        raise cl.LinkError("no iTerm2 tmux connection of this client: open it with `kovan-iterm2 open` first")
    for c in await api.connections(connection):
        if c.connection_id == owned[0]:
            await c.async_send_command(text)
            return owned[0]
    raise cl.LinkError("the tmux connection closed")


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="kovan-iterm2 keys", description=__doc__.splitlines()[0])
    route = p.add_mutually_exclusive_group()
    route.add_argument("-L", dest="server", metavar="SERVER")
    route.add_argument("-S", dest="socket", metavar="SOCKET")
    p.add_argument("-t", dest="session", metavar="SESSION")
    p.add_argument("--kovan", metavar="PATH")
    p.add_argument("action", choices=sorted(COMMANDS))
    p.add_argument("--dry-run", action="store_true", help="print the gateway command; send nothing")
    return p


def main(argv: list[str] | None = None) -> int:
    a = parser().parse_args(argv)
    try:
        target = cl.check_target(cl.Target(a.server, a.socket, a.session))
        if a.dry_run:
            print(command(a.action))
            return 0
        client = cl.attach_argv(cl.checked_core(cl.kovan_executable(a.kovan)), target)
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    except (cl.LinkError, OSError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    result: list[str] = []
    errors: list[str] = []

    async def run(connection):
        try:
            result.append(await send(connection, client, a.action))
        except cl.LinkError as exc:
            errors.append(str(exc))

    iterm2.run_until_complete(run)
    if errors:
        print(f"kovan-iterm2: {errors[0]}", file=sys.stderr)
        return 1
    print(f"kovan-iterm2: {a.action} sent through {result[0]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
