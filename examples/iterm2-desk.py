"""Open or refocus a dedicated iTerm2 tab without typing in an existing shell."""
import argparse
import hashlib
from pathlib import Path
import shlex
import shutil


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("machines", type=Path)
    parser.add_argument("--bin", default="kovan", help="Installed KOVAN executable")
    parser.add_argument("--font-size", type=int, default=14, choices=range(10, 31))
    parser.add_argument("--new-window", action="store_true")
    args = parser.parse_args()
    program = shutil.which(args.bin)
    if not program or not args.machines.is_file():
        parser.error("Provide a KOVAN executable and a machines file")
    try:
        import iterm2
    except ImportError:
        parser.error("Run with the iTerm2 Python package installed")

    client = str(Path(program).resolve(strict=True))
    config = str(args.machines.resolve(strict=True))
    if any(not s.isprintable() or ";" in s for s in (client, config)):
        parser.error("Use printable paths without semicolons")
    identity = hashlib.sha256((client + "\0" + config).encode()).hexdigest()
    variable = "user.kovan_workspace"

    async def activate(connection):
        app = await iterm2.async_get_app(connection)
        for window in app.windows:
            for tab in window.tabs:
                for session in tab.sessions:
                    if await session.async_get_variable(variable) == identity:
                        await session.async_activate()
                        await app.async_activate(raise_all_windows=False)
                        return

        profile = iterm2.LocalWriteOnlyProfile()
        profile.set_name("KOVAN")
        profile.set_normal_font(f"Menlo-Regular {args.font_size}")
        profile.set_background_color(iterm2.Color(16, 19, 24))
        profile.set_foreground_color(iterm2.Color(238, 240, 244))
        profile.set_mouse_reporting(True)
        profile.set_mouse_reporting_allow_mouse_wheel(True)
        profile.set_allow_title_setting(False)
        command = shlex.join([client, "desk", "--machines", config])
        window = app.current_terminal_window
        if window is None or args.new_window:
            window = await iterm2.Window.async_create(
                connection, command=command, profile_customizations=profile
            )
            tab = window.current_tab if window else None
        else:
            tab = await window.async_create_tab(command=command, profile_customizations=profile)
        if not tab or not tab.current_session:
            raise RuntimeError("iTerm2 could not open the KOVAN desk")
        session = tab.current_session
        await session.async_set_variable(variable, identity)
        await tab.async_set_title("KOVAN")
        await session.async_set_name("KOVAN")
        await session.async_activate()
        await app.async_activate(raise_all_windows=False)

    iterm2.run_until_complete(activate)


if __name__ == "__main__":
    main()
