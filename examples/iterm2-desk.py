"""Open or refocus a dedicated iTerm2 tab without typing in an existing shell."""
import argparse
import hashlib
from pathlib import Path
import shlex
import shutil


def desk_settings(profile, font_size):
    """Per-session settings as (setter, value) pairs. With a profile, keep its font and colours (#149)."""
    settings = [] if profile else [
        ("set_name", "KOVAN"),
        ("set_normal_font", f"Menlo-Regular {font_size}"),
        ("set_background_color", (16, 19, 24)),
        ("set_foreground_color", (238, 240, 244)),
    ]
    return settings + [
        ("set_mouse_reporting", True),
        ("set_mouse_reporting_allow_mouse_wheel", True),
        ("set_allow_title_setting", False),
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("machines", type=Path)
    parser.add_argument("--bin", default="kovan", help="Installed KOVAN executable")
    parser.add_argument("--font-size", type=int, default=14, choices=range(10, 31))
    parser.add_argument("--new-window", action="store_true")
    parser.add_argument(
        "--profile",
        metavar="NAME",
        help="Open with this iTerm2 profile (for example a Dynamic Profile shared with the GNOME Terminal theme); "
        "its font and colours are kept and only mouse reporting and title locking are set",
    )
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

        if args.profile:
            names = [p.name for p in await iterm2.PartialProfile.async_query(connection)]
            if args.profile not in names:
                raise RuntimeError(f"iTerm2 profile {args.profile!r} not found")
        custom = iterm2.LocalWriteOnlyProfile()
        for setter, value in desk_settings(args.profile, args.font_size):
            if isinstance(value, tuple):
                value = iterm2.Color(*value)
            getattr(custom, setter)(value)
        chosen = {"profile": args.profile} if args.profile else {}
        command = shlex.join([client, "desk", "--machines", config])
        window = app.current_terminal_window
        if window is None or args.new_window:
            window = await iterm2.Window.async_create(
                connection, command=command, profile_customizations=custom, **chosen
            )
            tab = window.current_tab if window else None
        else:
            tab = await window.async_create_tab(command=command, profile_customizations=custom, **chosen)
        if not tab or not tab.current_session:
            raise RuntimeError("iTerm2 could not open the KOVAN desk")
        session = tab.current_session
        # iTerm2 drops profile_customizations when a named profile is given, so the settings are
        # applied to the new session as well (#149: the title lock was not seen on a real Mac).
        await session.async_set_profile_properties(custom)
        await session.async_set_variable(variable, identity)
        await tab.async_set_title("KOVAN")
        await session.async_set_name("KOVAN")
        await session.async_activate()
        await app.async_activate(raise_all_windows=False)

    iterm2.run_until_complete(activate)


if __name__ == "__main__":
    main()
