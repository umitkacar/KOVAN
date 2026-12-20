"""The iTerm2 launcher keeps a chosen profile's font and colours (#149).

iTerm2 runs only on macOS, so this drives examples/iterm2-desk.py main() through a small
stand-in `iterm2` module that records every call. The acceptance run itself is on a Mac
(docs/machines.md, "Open the rail in iTerm2").
"""
import asyncio
import hashlib
import importlib.util
import sys
import tempfile
import types
from pathlib import Path

path = Path(__file__).resolve().parent.parent / "examples" / "iterm2-desk.py"


def load():
    spec = importlib.util.spec_from_file_location("iterm2_desk", path)
    desk = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(desk)
    return desk


class Recorder:
    def __init__(self):
        self.calls = []

    def __getattr__(self, name):
        return lambda *args, **kwargs: self.calls.append((name, args, kwargs))


def stand_in(profiles, existing=None):
    """An `iterm2` module; `existing` is the identity of a desk that is already open."""
    log = {"created": [], "focused": 0, "custom": None}
    mod = types.ModuleType("iterm2")

    class Session:
        def __init__(self, identity=None):
            self.identity = identity

        async def async_get_variable(self, name):
            return self.identity

        async def async_set_variable(self, name, value):
            self.identity = value

        async def async_set_name(self, name):
            pass

        async def async_set_profile_properties(self, properties):
            log["applied"] = properties

        async def async_activate(self):
            log["focused"] += 1

    class Tab:
        def __init__(self, session):
            self.sessions = [session]
            self.current_session = session

        async def async_set_title(self, title):
            log["title"] = title

    class Window:
        def __init__(self, tabs):
            self.tabs = tabs
            self.current_tab = tabs[0] if tabs else None

        @staticmethod
        async def async_create(connection, **kwargs):
            log["created"].append(("window", kwargs))
            return Window([Tab(Session())])

        async def async_create_tab(self, **kwargs):
            log["created"].append(("tab", kwargs))
            return Tab(Session())

    class App:
        def __init__(self):
            self.windows = [Window([Tab(Session(existing))])] if existing else []
            self.current_terminal_window = None

        async def async_activate(self, raise_all_windows=False):
            pass

    async def async_get_app(connection):
        return App()

    class PartialProfile:
        def __init__(self, name):
            self.name = name

        @staticmethod
        async def async_query(connection):
            return [PartialProfile(name) for name in profiles]

    def local_profile():
        log["custom"] = Recorder()
        return log["custom"]

    mod.async_get_app = async_get_app
    mod.PartialProfile = PartialProfile
    mod.LocalWriteOnlyProfile = local_profile
    mod.Color = lambda r, g, b: (r, g, b)
    mod.Window = Window
    mod.run_until_complete = lambda main: asyncio.run(main(None))
    return mod, log


def run(argv, profiles=("KOVAN",), existing=None):
    mod, log = stand_in(profiles, existing)
    sys.modules["iterm2"] = mod
    old = sys.argv
    sys.argv = ["iterm2-desk.py", *argv]
    try:
        load().main()
    finally:
        sys.argv = old
        del sys.modules["iterm2"]
    return log


with tempfile.TemporaryDirectory() as tmp:
    machines = Path(tmp) / "machines.toml"
    machines.write_text('[[machine]]\nname = "east"\n')
    common = [str(machines), "--bin", sys.executable, "--new-window"]

    # With a profile: the window opens with it, and only mouse and title are customised.
    log = run(common + ["--profile", "KOVAN"])
    kind, kwargs = log["created"][0]
    assert (kind, kwargs.get("profile")) == ("window", "KOVAN"), log["created"]
    setters = {name for name, _, _ in log["custom"].calls}
    assert setters == {"set_mouse_reporting", "set_mouse_reporting_allow_mouse_wheel",
                       "set_allow_title_setting"}, setters
    assert kwargs["profile_customizations"] is log["custom"]
    # The same settings reach the session itself: iTerm2 ignores customizations next to a profile.
    assert log["applied"] is log["custom"]
    assert log["title"] == "KOVAN"

    # Without one: no profile is named, and the default font and colours are set.
    log = run(common + ["--font-size", "18"])
    _, kwargs = log["created"][0]
    assert "profile" not in kwargs, kwargs
    calls = {name: args for name, args, _ in log["custom"].calls}
    assert calls["set_normal_font"] == ("Menlo-Regular 18",)
    assert calls["set_background_color"] == ((16, 19, 24),)

    # A profile iTerm2 does not have is an error, and nothing is opened.
    try:
        run(common + ["--profile", "NOPE"])
    except RuntimeError as e:
        assert "NOPE" in str(e)
    else:
        raise AssertionError("a missing profile must fail")

    # A desk that is already open is focused, not opened a second time.
    client = str(Path(sys.executable).resolve(strict=True))
    identity = hashlib.sha256((client + "\0" + str(machines.resolve())).encode()).hexdigest()
    log = run(common + ["--profile", "KOVAN"], existing=identity)
    assert log["created"] == [] and log["focused"] == 1, log

print("PASS  iTerm2 launcher: --profile keeps the profile's look; default look, missing profile and refocus checked")
