"""kovan-iterm2: one entry point for KOVAN's native iTerm2 front end.

    Where KOVAN's bare `kovan` opens Home (outside tmux) or the sidebar (inside tmux), run `kovan-iterm2 home` or
    `kovan-iterm2 sidebar`: they show those Toolbelt views. Without a verb this help is printed.

    kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] [--kovan PATH] VERB [ARGS...]

Global options keep KOVAN's fixed order (server selector, then -t, then the verb; docs/cli.md) and are passed unchanged
to every kovan call and to the tmux -CC attach. Verbs:

    start [NAME] [--no-attach] [--dry-run]   kovan start --detach NAME, then attach iTerm2 (default NAME: main)
    demo [--no-attach] [--dry-run]           kovan demo --detach (server kovan-demo, session demo), then attach iTerm2
    open | machines | doctor | toolbelt | zoom   the front end's own commands (see VERB --help)
    browse URL                               open URL in your default macOS browser (KOVAN's own browser companion is
                                             Linux-only); the same URL rule as KOVAN: HTTPS or loopback HTTP, no
                                             credentials, no spaces or control characters
    home [ARGS...]                           no ARGS: show the registered KOVAN Home view in the Toolbelt (exit 2 when
                                             no Toolbelt of this user is running); with ARGS: kovan home ARGS unchanged
    sidebar                                  show the registered KOVAN Sidebar view in the Toolbelt (exit 2 as for home)
    keys detach|new-tab|zoom                 Ctrl-b d/c/z under tmux -CC, through this client's iTerm2 gateway
    check-up [--json] [--smoke]              KOVAN's check-up, then the iTerm2 checks; ready only when both are
    list | classify | wait | report | flow | preview | snapshot | timeline | question
                                             passed to kovan unchanged, with the global options; the exit code is kovan's
    roster [--local] [--json]                kovan roster, its JSON checked; rows are read only, never a target
    transfer FILE FROM TO --id ID --note T [--stage S]   kovan transfer; its one receipt checked and printed
    remote [--print] HOST [NAME]             a new iTerm2 window running KOVAN's `ssh -t -- HOST kovan start NAME`
    save-workspace NAME                      passed to kovan (with -L/-S and -t): a private layout checkpoint
    recover-workspace NAME SESSION [--no-attach] [--dry-run]
                                             kovan recover-workspace, then attach iTerm2 to SESSION (native tabs)
    launch AGENT DIR TASK [--print]          a new iTerm2 window running KOVAN's own launch preview (the person
                                             presses Enter there); then `open -t SESSION` gives native tabs
    desk [--interactive | --machines FILE] [--groups FILE] [--monitor] [--dry-run]
                                             KOVAN's desk: a read-only Toolbelt rail (Desk view; with --groups the Home
                                             view's desk rail); --interactive is a native split you type in, on a
                                             personal server only (refused on a managed socket, as in KOVAN)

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

PASS_THROUGH = ("list", "classify", "wait", "report", "flow", "save-workspace", "preview", "snapshot", "timeline",
                "question", "hook")
OWN = ("open", "machines", "doctor", "toolbelt", "zoom", "check-up", "keys")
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


def roster(g: dict, kovan: str, rest: list[str]) -> int:
    """kovan roster: always read as JSON and checked, then printed as asked (JSON, or KOVAN's text lines)."""
    from . import machines as mm
    if g["session"] or any(a not in ("--local", "--json") for a in rest) or len(set(rest)) != len(rest):
        raise UsageError("roster takes --local and --json only")
    local = ["--local"] if "--local" in rest else []
    done = subprocess.run([kovan, *route(g), "roster", *local, "--json"], capture_output=True, env=child_env(),
                          stdin=subprocess.DEVNULL, timeout=30)
    if done.returncode != 0:
        sys.stderr.write(done.stderr.decode("utf-8", "replace"))
        return done.returncode
    seats = mm.parse_roster(done.stdout)
    print(done.stdout.decode("utf-8").rstrip("\n") if "--json" in rest else "\n".join(s.line() for s in seats))
    return 0


def transfer(g: dict, kovan: str, rest: list[str]) -> int:
    """kovan transfer, unchanged; its stdout must be the one receipt for the same request ID."""
    from . import machines as mm
    if g["server"] or g["socket"] or g["session"]:
        raise UsageError("transfer takes no server option: the machines file names the endpoints")
    if "--id" not in rest or rest.index("--id") + 1 >= len(rest):
        raise UsageError("transfer needs --id REQUEST")
    request = rest[rest.index("--id") + 1]
    done = subprocess.run([kovan, "transfer", *rest], capture_output=True, env=child_env(),
                          stdin=subprocess.DEVNULL, timeout=60)
    sys.stderr.write(done.stderr.decode("utf-8", "replace"))
    if done.returncode != 0:
        return done.returncode
    receipt = mm.parse_receipt(done.stdout, request)
    print(done.stdout.decode("utf-8").rstrip("\n"))
    print(f"kovan-iterm2: proposal {receipt.request} stored as {receipt.id} ({receipt.state}) on pane "
          f"%{receipt.to.pane}; accept or cancel it on the destination", file=sys.stderr)
    return 0


def remote_argv(rest: list[str]) -> tuple[list[str], bool]:
    """src/extras.rs remote: `ssh -t -- HOST kovan start NAME`, the same host and name rules."""
    from . import machines as mm
    preview = rest[:1] == ["--print"]
    args = rest[1:] if preview else rest
    if not 1 <= len(args) <= 2 or args[0].startswith("-"):
        raise UsageError("remote [--print] HOST [NAME]")
    host, name = args[0], args[1] if len(args) == 2 else "main"
    if not mm.host_name(host):
        raise UsageError("expected a configured SSH host alias or user@hostname")
    cl.session_name(name)
    return ["ssh", "-t", "--", host, "kovan", "start", name], preview


def remote(g: dict, rest: list[str]) -> int:
    if g["server"] or g["socket"] or g["session"]:
        raise UsageError("remote takes no server option")
    argv, preview = remote_argv(rest)
    if preview:
        print(" ".join(argv))
        return 0
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    results: list[str] = []

    async def run(connection):
        results.append(await cl.open_window(connection, argv, f"KOVAN {argv[3]}"))

    iterm2.run_until_complete(run)
    print(f"kovan-iterm2: {argv[3]} {results[0] if results else 'not opened'}")
    return 0 if results else 1


AGENTS = ("shell", "codex", "claude")


def launch(g: dict, kovan: str, rest: list[str]) -> int:
    """docs/workspace-recovery.md "Preview a task": KOVAN's launch needs a regular terminal outside tmux and a person at
    the preview (Enter launches, q cancels). The front end opens that terminal as a new iTerm2 window; it types nothing."""
    # The help names --print after TASK; the first position stays accepted. TASK never starts with a dash, so a
    # trailing --print is never a task.
    args = list(rest)
    preview = False
    if args[:1] == ["--print"]:
        preview, args = True, args[1:]
    elif len(args) == 4 and args[3] == "--print":
        preview, args = True, args[:3]
    if g["server"] or g["socket"] or g["session"]:
        raise UsageError("launch uses the personal kovan server: no -L, -S or -t (as in KOVAN)")
    if len(args) != 3:
        raise UsageError("launch AGENT DIR TASK [--print]")
    agent, directory, task = args
    if agent not in AGENTS:
        raise UsageError("AGENT is shell, codex or claude")
    if not os.path.isabs(directory) or not os.path.isdir(directory):
        raise UsageError("DIR must be an existing absolute directory")
    if not 1 <= len(task) <= 120 or not task.isprintable() or task.startswith("-") or task.endswith(";"):
        raise UsageError("TASK: 1-120 printable characters, no leading dash, no trailing semicolon")
    argv = [kovan, "launch", agent, directory, task]
    if preview:
        print(cl.window_command(argv))
        return 0
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    results: list[str] = []

    async def run(connection):
        results.append(await cl.open_window(connection, argv, f"KOVAN launch {agent}"))

    iterm2.run_until_complete(run)
    print(f"kovan-iterm2: launch preview {results[0] if results else 'not opened'}; press Enter there to start")
    return 0 if results else 1


MANAGED_DESK = "Managed desks are read-only. Use the authorized input client."


def desk(g: dict, rest: list[str]) -> int:
    """docs/desk.md "Which desk do I want?". The read-only forms never attach a tmux client: the Toolbelt reads KOVAN's
    JSON only (Desk view from `machines FILE --json`; with --groups the Home view's desk rail from `home --groups FILE
    --json`). --interactive attaches tmux -CC (native splits that take typing) on a personal server only."""
    flags, values, i = set(), {}, 0
    while i < len(rest):
        arg = rest[i]
        if arg in ("--interactive", "--monitor", "--dry-run"):
            flags.add(arg)
        elif arg in ("--groups", "--machines") and i + 1 < len(rest):
            values[arg] = rest[i + 1]
            i += 1
        else:
            raise UsageError(f"unexpected argument {arg}")
        i += 1
    if "--interactive" in flags and ({"--monitor"} & flags or "--machines" in values):
        raise UsageError("--interactive takes no --monitor or --machines")
    if "--machines" in values and (g["server"] or g["socket"] or g["session"] or "--groups" in values):
        raise UsageError("--machines names its own endpoints: no -L, -S, -t or --groups")
    if "--monitor" in flags and not (g["socket"] and "--groups" in values):
        raise UsageError("--monitor needs -S SOCKET and --groups FILE, in this order (as kovan desk)")
    if not (g["server"] or g["socket"] or "--machines" in values):
        g = {**g, "server": "default"}      # kovan desk uses tmux's default server unless -L or -S is given
    kovan_opt = ["--kovan", g["kovan"]] if g["kovan"] else []
    if "--interactive" in flags:
        target = cl.check_target(cl.Target(g["server"], g["socket"], g["session"]))
        kovan = cl.kovan_executable(g["kovan"])
        core = cl.checked_core(kovan)
        if cl.managed(kovan, cl.socket_path(core, target)):
            print(f"kovan-iterm2: {MANAGED_DESK}", file=sys.stderr)
            return 1
        return cl.main(route(g) + kovan_opt + (["--dry-run"] if "--dry-run" in flags else []))
    args = route(g) + kovan_opt + (["--groups", values["--groups"]] if "--groups" in values else []) + (
        ["--desk-machines", values["--machines"]] if "--machines" in values else [])
    view = "Home (desk rail)" if "--groups" in values else "Desk"
    if "--dry-run" in flags:
        print(shlex.join(["kovan-iterm2", "toolbelt", *args]))
        print(f"view: KOVAN {view} (read only)")
        return 0
    from . import toolbelt
    print(f"kovan-iterm2: open View > Show Toolbelt > KOVAN {view}", file=sys.stderr)
    return toolbelt.main(args)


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


def home(g: dict, rest: list[str], reveal=None) -> int:
    """`kovan-iterm2 home`: with arguments KOVAN's own `home`; without, reveal the Toolbelt Home view natively."""
    if rest:
        kovan = str(cl.kovan_executable(g["kovan"]))
        return subprocess.call([kovan, *route(g), "home", *rest])
    return show_view("home", reveal)


def show_view(name: str, reveal=None) -> int:
    """Reveal a Toolbelt view that a running Toolbelt of this user registered (`home`, `sidebar`)."""
    from . import toolbelt
    title = dict(toolbelt.VIEWS)[name]
    url = toolbelt.registered_view_url(name)
    if url is None:
        print(f"kovan-iterm2: no KOVAN Toolbelt of yours is running, so there is no {title} view to show. Start it "
              "with `kovan-iterm2 toolbelt` (or restart iTerm2 with the KOVAN AutoLaunch entry), then run this "
              "again.", file=sys.stderr)
        return 2
    if reveal is None:
        try:
            import iterm2
        except ImportError:
            print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
            return 2

        def reveal(view_url: str) -> None:
            iterm2.run_until_complete(lambda connection: toolbelt.reveal_view(connection, name, view_url))
    reveal(url)
    print(f"kovan-iterm2: KOVAN {title} is shown in the Toolbelt (View > Show Toolbelt)")
    return 0


def allowed_url(uri: str) -> bool:
    """KOVAN's browse rule (src/browser.py allowed_url): HTTPS, or HTTP to a loopback host, without inline
    credentials, backslashes, whitespace or control characters."""
    import ipaddress
    from urllib.parse import urlsplit

    if not uri or "\\" in uri or any(c.isspace() or ord(c) < 32 or ord(c) == 127 for c in uri):
        return False
    try:
        parsed = urlsplit(uri)
        host = parsed.hostname
        if not host or parsed.username is not None or parsed.port == 0:
            return False
        if parsed.scheme == "https":
            return True
        return parsed.scheme == "http" and (
            host == "localhost" or ("%" not in host and ipaddress.ip_address(host).is_loopback)
        )
    except ValueError:
        return False


def browse(rest: list[str], opener=None) -> int:
    """`kovan-iterm2 browse URL`: the person's default macOS browser after KOVAN's URL rule. Never a shell, never a
    Toolbelt tool (third-party pages and their scripts stay out of iTerm2)."""
    if len(rest) != 1 or not allowed_url(rest[0]):
        print("kovan-iterm2: browse needs one HTTPS URL or loopback HTTP URL without credentials "
              "(KOVAN: Usage: kovan browse [HTTPS URL or loopback HTTP URL])", file=sys.stderr)
        return 2
    run = opener or (lambda argv: subprocess.call(argv))
    return run(["/usr/bin/open", rest[0]])          # the URL starts with its scheme, so open never reads an option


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
                from . import doctor, machines, tmux_keys, toolbelt, zoom
                if verb == "check-up":
                    if g["server"] or g["socket"] or g["session"]:
                        raise UsageError("check-up takes no server or session option")
                    return doctor.check_up_main((["--kovan", g["kovan"]] if g["kovan"] else []) + rest)
                module = {"machines": machines, "doctor": doctor, "toolbelt": toolbelt, "zoom": zoom,
                          "keys": tmux_keys}[verb]
            routed = verb in ("open", "toolbelt", "keys")
            # An option that has no meaning for a verb is refused: ignored, it answers about another KOVAN or server.
            if not routed and (g["server"] or g["socket"] or (g["session"] and verb != "machines")):
                raise UsageError(f"{verb} takes no server or session option")
            if verb == "zoom" and g["kovan"]:
                raise UsageError("zoom takes no --kovan: it changes the font of the focused session")
            return module.main((route(g) if routed or verb == "machines" else []) +
                               (["--kovan", g["kovan"]] if g["kovan"] else []) + rest)
        if verb == "home":
            return home(g, rest)
        if verb == "browse":
            if g["server"] or g["socket"] or g["session"]:
                raise UsageError("browse takes no server or session option")
            return browse(rest)
        if verb == "sidebar":
            if rest:
                raise UsageError("sidebar takes no arguments (KOVAN has no sidebar verb; it shows the Toolbelt view)")
            return show_view("sidebar")
        kovan = str(cl.kovan_executable(g["kovan"]))
        if verb in PASS_THROUGH:
            return subprocess.call([kovan, *route(g), verb, *rest])
        if verb == "roster":
            return roster(g, kovan, rest)
        if verb == "transfer":
            return transfer(g, kovan, rest)
        if verb == "remote":
            return remote(g, rest)
        if verb == "desk":
            return desk(g, rest)
        if verb == "recover-workspace":
            if g["session"]:
                raise UsageError("recover-workspace takes the new session as SESSION, not -t")
            names = [a for a in rest if not a.startswith("--")]
            if len(names) != 2:
                raise UsageError("recover-workspace NAME SESSION [--no-attach] [--dry-run]")
            session = cl.session_name(names[1])
            server = None if (g["server"] or g["socket"]) else "default"   # KOVAN's core default server outside tmux
            return start_like(g, [kovan, *route(g), "recover-workspace", names[0], session], server, session,
                              [a for a in rest if a.startswith("--")])
        if verb == "launch":
            return launch(g, kovan, rest)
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
    except subprocess.TimeoutExpired as exc:
        more = " It may have been stored: look at the destination's inbox before you send it again." if verb == "transfer" else ""
        print(f"kovan-iterm2: KOVAN did not answer within {exc.timeout:g} seconds.{more}", file=sys.stderr)
        return 1
    except (UsageError, cl.LinkError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
