"""Entry the iTerm2 AutoLaunch script hands over to (install.sh writes it).

Each front-end module that runs for the whole iTerm2 session exposes `async def autolaunch(connection)`; this entry
starts the ones that are installed and keeps the connection open. A module without that function is skipped.
"""
import asyncio
import importlib

MODULES = ("state", "badges", "statusbar", "notify", "toolbelt", "live")


async def main(connection):
    tasks = []
    for name in MODULES:
        try:
            module = importlib.import_module(f"kovan_iterm2.{name}")
        except ModuleNotFoundError as exc:
            if exc.name != f"kovan_iterm2.{name}":
                raise          # the module exists but a dependency of it is missing: say so, do not hide it
            continue
        start = getattr(module, "autolaunch", None)
        if start is not None:
            tasks.append(asyncio.create_task(start(connection)))
    if tasks:
        await asyncio.gather(*tasks)


if __name__ == "__main__":
    import iterm2

    iterm2.run_forever(main)
