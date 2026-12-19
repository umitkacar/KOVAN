"""End-to-end check in iTerm2, run by hand (not part of the unit run). Needs iTerm2 with the Python API enabled.

A private core socket only; no other session is touched. It asserts:
1. `open` (control mode) opens one window, and a second call reuses it (no second window);
2. the core then has exactly one client, in control mode and not read-only;
3. `open --read-only` (KOVAN's monitor) opens its own window and attaches no tmux client;
4. both windows go away when the private server stops and the monitor is closed.
Exit 0 and "E2E OK" when every assertion holds.
"""
import asyncio
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import iterm2  # noqa: E402

from kovan_iterm2 import core_link as cl  # noqa: E402


def main():
    kovan = cl.kovan_executable()
    core = cl.checked_core(kovan)
    home = tempfile.mkdtemp(prefix="ke2e-")
    os.chmod(home, 0o700)
    sock = os.path.join(home, "s")
    env = {"PATH": "/usr/bin:/bin", "HOME": home, "TERM": "xterm-256color"}

    def core_cmd(*args):
        return subprocess.run([str(core), "-f", "/dev/null", "-S", sock, *args], capture_output=True, text=True,
                              env=env, timeout=10)

    core_cmd("new-session", "-d", "-s", "e2e", "/bin/sh")
    target = cl.check_target(cl.Target(socket=sock, session="e2e"))
    control = cl.attach_argv(core, target)
    monitor = cl.monitor_argv(kovan, target)

    async def sessions_with(app, argv):
        found = []
        for window in app.windows:
            for tab in window.tabs:
                for session in tab.sessions:
                    if await session.async_get_variable(cl.VARIABLE) == cl.identity(argv):
                        found.append((window, session))
        return found

    async def run(connection):
        assert await cl.open_window(connection, control, "KOVAN e2e") == "opened"
        await asyncio.sleep(3)
        assert await cl.open_window(connection, control, "KOVAN e2e") == "reused"
        app = await iterm2.async_get_app(connection)
        assert len(await sessions_with(app, control)) == 1, "one control window"
        clients = core_cmd("list-clients", "-F", "#{client_control_mode} #{client_readonly}").stdout.split("\n")
        assert [c for c in clients if c] == ["1 0"], clients

        assert await cl.open_window(connection, monitor, "KOVAN e2e monitor") == "opened"
        await asyncio.sleep(3)
        clients = core_cmd("list-clients", "-F", "#{client_control_mode}").stdout.split()
        assert clients == ["1"], f"the monitor attached a tmux client: {clients}"
        app = await iterm2.async_get_app(connection)
        monitors = await sessions_with(app, monitor)
        assert len(monitors) == 1, "one monitor window"

        core_cmd("kill-server")
        for window, _ in monitors:
            await window.async_close(force=True)
        await asyncio.sleep(2)
        app = await iterm2.async_get_app(connection)
        assert not await sessions_with(app, control) and not await sessions_with(app, monitor), "windows left"

    iterm2.run_until_complete(run)
    print("E2E OK")


if __name__ == "__main__":
    main()
