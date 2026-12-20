"""kovan-iterm2: one entry point for KOVAN's native iTerm2 front end.

    kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] [--kovan PATH] VERB [ARGS...]

Global options keep KOVAN's fixed order (server selector, then -t, then the verb; docs/cli.md) and are passed unchanged
to every kovan call and to the tmux -CC attach. Verbs:

    start [NAME] [--no-attach] [--dry-run]   kovan start --detach NAME, then attach iTerm2 (default NAME: main)
    demo [--no-attach] [--dry-run]           kovan demo --detach (server kovan-demo, session demo), then attach iTerm2
    open | machines | doctor | toolbelt | zoom   the front end's own commands (see VERB --help)
    list | classify | wait | report          passed to kovan unchanged, with the global options; the exit code is kovan's

--no-attach runs the KOVAN step and prints the attach command instead of opening iTerm2; --dry-run prints both commands
and runs nothing. The front end never sends keys to a pane: attaching gives a person native tabs and splits, nothing more.
"""
from __future__ import annotations

import os
import shlex
import subprocess
import sys

from . import __version__
from . import core_link as cl

PASS_THROUGH = ("list", "classify", "wait", "report")
OWN = ("open", "machines", "doctor", "toolbelt", "zoom")
DEMO_SERVER, DEMO_SESSION = "kovan-demo", "demo"
DEFAULT_SERVER = "kovan"      # where `kovan start` keeps a session when no server option is given (src/mux.rs)


class UsageError(Exception):
    pass


def split_globals(argv: list[str]) -> tuple[dict, str | None, list[str]]:
    """Read the leading global options in KOVAN's order; return (globals, verb, the rest unchanged)."""
    g = {"server": None, "socket": None, "session": None, "kovan": None}
    flags = {"-L": "server", "-S": "socket", "-t": "session", "--kovan": "kovan"}
    i = 0
    while i < len(argv) and argv[i] in flags:
        key = flags[argv[i]]
        if i + 1 >= len(argv):
            raise UsageError(f"{argv[i]} needs a value")
        if g[key] is not None:
            raise UsageError(f"{argv[i]} given twice")
        g[key] = argv[i + 1]
        i += 2
    if g["server"] and g["socket"]:
        raise UsageError("-L and -S exclude each other")
    if g["session"] is not None:
        cl.session_name(g["session"])
    verb = argv[i] if i < len(argv) else None
    return g, verb, argv[i + 1:]


def route(g: dict) -> list[str]:
    """The server selector and -t, in KOVAN's order, exactly as given."""
    out = ["-L", g["server"]] if g["server"] else ["-S", g["socket"]] if g["socket"] else []
    return out + (["-t", g["session"]] if g["session"] else [])


def child_env() -> dict:
    """KOVAN refuses `start` inside tmux without a server option; the front end only ever runs it detached."""
    return {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}


def open_argv(g: dict, server: str | None, session: str) -> list[str]:
    """Arguments for core_link.main: the caller's selector, else the server KOVAN used, then the session."""
    if g["socket"]:
        selector = ["-S", g["socket"]]
    else:
        selector = ["-L", g["server"] or server] if (g["server"] or server) else []
    return selector + ["-t", session] + (["--kovan", g["kovan"]] if g["kovan"] else [])


def start_like(g: dict, kovan_step: list[str], server: str | None, session: str, rest: list[str]) -> int:
    unknown = [a for a in rest if a not in ("--no-attach", "--dry-run")]
    if unknown:
        raise UsageError(f"unexpected argument {unknown[0]}")
    attach = open_argv(g, server, session)
    if "--dry-run" in rest:
        print(shlex.join(kovan_step))
        print(shlex.join(["kovan-iterm2", "open", *attach]))
        return 0
    done = subprocess.run(kovan_step, env=child_env(), stdin=subprocess.DEVNULL)
    if done.returncode != 0:
        return done.returncode
    if "--no-attach" in rest:
        return cl.main(attach + ["--dry-run"])
    return cl.main(attach)


def version(g: dict) -> int:
    print(f"kovan-iterm2 {__version__}")
    try:
        kovan = cl.kovan_executable(g["kovan"])
    except cl.LinkError as exc:
        print(f"kovan: {exc}")
        return 1
    out = subprocess.run([str(kovan), "--version"], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    print(out.stdout.strip() or f"kovan: --version exited {out.returncode}")
    return 0 if out.returncode == 0 else 1


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    try:
        g, verb, rest = split_globals(argv)
        if verb in (None, "-h", "--help"):
            print(__doc__.strip())
            return 0 if verb else 2
        if verb == "--version":
            return version(g)
        if verb in OWN:
            module = {"open": cl}.get(verb)
            if module is None:
                from . import doctor, machines, toolbelt, zoom
                module = {"machines": machines, "doctor": doctor, "toolbelt": toolbelt, "zoom": zoom}[verb]
            routed = verb in ("open", "toolbelt")
            return module.main((route(g) if routed else []) +
                               (["--kovan", g["kovan"]] if g["kovan"] and routed else []) + rest)
        kovan = str(cl.kovan_executable(g["kovan"]))
        if verb in PASS_THROUGH:
            return subprocess.call([kovan, *route(g), verb, *rest])
        if verb == "start":
            if g["session"]:
                raise UsageError("start takes the session as NAME, not -t")
            name = cl.session_name(next((a for a in rest if not a.startswith("--")), "main"))
            flags = [a for a in rest if a.startswith("--")]
            server = None if (g["server"] or g["socket"]) else DEFAULT_SERVER
            return start_like(g, [kovan, *route(g), "start", "--detach", name], server, name, flags)
        if verb == "demo":
            if g["server"] or g["socket"] or g["session"]:
                raise UsageError("demo always uses server kovan-demo and session demo")
            return start_like(g, [kovan, "demo", "--detach"], DEMO_SERVER, DEMO_SESSION, rest)
        raise UsageError(f"unknown verb {verb}")
    except (UsageError, cl.LinkError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
