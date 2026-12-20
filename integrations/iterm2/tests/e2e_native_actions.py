"""End-to-end check of the native Toolbelt actions in iTerm2, run by hand (not part of the unit run).

Needs iTerm2 with the Python API enabled. It opens ONE window of its own running /bin/cat, works only on that
window, closes it at the end and brings the previously current window back. It asserts:
1. with the Toolbelt shown in this window, native_action("close") hides it (menu state unchecked);
2. a second "close" returns False and does not open it again;
3. native_action("back") returns True and leaves this window's session as the active session.
Exit 0 and "E2E NATIVE OK" when every assertion holds.
"""
import asyncio
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import iterm2

from kovan_iterm2.toolbelt import ITerm2Api, native_action


async def check(connection):
    api = ITerm2Api()
    app = await iterm2.async_get_app(connection)
    before = app.current_terminal_window
    window = await iterm2.Window.async_create(connection, command="/bin/cat")
    try:
        await window.async_activate()
        await app.async_activate(raise_all_windows=False)
        await asyncio.sleep(0.5)
        if not await api.toolbelt_shown(connection):
            await api.toggle_toolbelt(connection)
            await asyncio.sleep(0.3)
        assert await api.toolbelt_shown(connection), "the Toolbelt could not be shown in the test window"

        assert await native_action(connection, "close") is True
        await asyncio.sleep(0.3)
        assert not await api.toolbelt_shown(connection), "close left the Toolbelt shown"
        assert await native_action(connection, "close") is False, "a second close must not reopen it"
        assert not await api.toolbelt_shown(connection)

        assert await native_action(connection, "back") is True
        await asyncio.sleep(0.3)
        app = await iterm2.async_get_app(connection)
        session = window.current_tab.current_session
        assert app.current_terminal_window.window_id == window.window_id
        assert app.current_terminal_window.current_tab.current_session.session_id == session.session_id
    finally:
        await window.async_close(force=True)
        if before is not None:
            await before.async_activate()
    print("E2E NATIVE OK")


if __name__ == "__main__":
    iterm2.run_until_complete(check)
