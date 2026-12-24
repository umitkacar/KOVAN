"""Toolbelt plain logic (the iTerm2 calls run in the real-window check, not here)."""
import asyncio
import inspect
import unittest

from kovan_iterm2 import toolbelt as tb
from kovan_iterm2 import views


class Toolbelt(unittest.TestCase):
    def test_pane_number_accepts_only_pane_ids(self):
        self.assertEqual(tb.pane_number("%0"), 0)
        self.assertEqual(tb.pane_number("%12"), 12)
        for bad in ("12", "%", "%-1", "%1a", " %1", "%1 ", "@1", "$1", "%1234567890", None, 7):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                tb.pane_number(bad)

    def test_one_tool_per_view_with_a_stable_identifier(self):
        names = [n for n, _ in tb.VIEWS]
        self.assertEqual(names, ["sidebar", "board", "home", "inbox", "flow", "desk"])
        ids = [tb.tool_identifier(n) for n in names]
        self.assertEqual(len(set(ids)), len(ids))
        for n in names:
            self.assertTrue(hasattr(views, f"render_{n}"), n)    # every tool has a view that renders it

    def test_gateway_needs_the_marker_and_the_client_process(self):
        argv = ["/opt/kovan/lib/kovan/tmux", "-L", "kovan", "-CC", "attach", "-t", "work"]
        marker = tb.cl.identity(argv)
        process = " ".join(argv)
        self.assertTrue(tb.is_gateway(marker, process, argv))
        self.assertFalse(tb.is_gateway(marker, "/bin/zsh", argv))           # a forged marker on another process
        self.assertFalse(tb.is_gateway(marker, None, argv))                 # process gone or unreadable
        self.assertFalse(tb.is_gateway("0" * 64, process, argv))            # the client without our marker
        self.assertFalse(tb.is_gateway(None, process, argv))
        other = argv[:-1] + ["other"]
        self.assertFalse(tb.is_gateway(tb.cl.identity(other), " ".join(other), argv))  # another session's client

    def test_the_panels_of_autolaunch_own_the_window_that_start_opens(self):
        """`kovan-iterm2 start` attaches with -t =main; the AutoLaunch Toolbelt names no session. A click on a pane and
        the notifications need that window."""
        from kovan_iterm2 import cli
        cl, core = tb.cl, "/opt/kovan/lib/kovan/tmux"
        none = {"server": None, "socket": None, "session": None, "kovan": None}

        def client(options):
            return cl.attach_argv(core, cl.Target(options.server, options.socket, options.session))
        panels = client(tb.parser().parse_args([]))
        opened = client(cl.parser().parse_args(cli.open_argv(none, cli.DEFAULT_SERVER, "main")))
        self.assertTrue(tb.is_gateway(cl.identity(opened), " ".join(opened), panels))
        self.assertTrue(tb.is_gateway(cl.identity(panels), " ".join(panels), panels))
        self.assertFalse(tb.is_gateway(None, " ".join(opened), panels), "the same command without our marker")
        self.assertFalse(tb.is_gateway(cl.identity(opened), "/bin/zsh", panels), "a copied marker")
        elsewhere = client(cl.parser().parse_args(["-L", "other", "-t", "main"]))
        self.assertFalse(tb.is_gateway(cl.identity(elsewhere), " ".join(elsewhere), panels), "another server")

    def test_cli_dispatches_toolbelt_with_the_route(self):
        from kovan_iterm2 import cli
        self.assertIn("toolbelt", cli.OWN)


if __name__ == "__main__":
    unittest.main()


class ViewsComeBack(unittest.TestCase):
    """Two Toolbelts of one user: `kovan-iterm2 desk` beside the one of AutoLaunch."""

    class Server:
        def __init__(self, port):
            self.port = port

        def url(self, name):
            return f"http://127.0.0.1:{self.port}/t/view/{name}"

    def test_the_first_toolbelt_is_back_when_the_second_has_ended(self):
        import os
        import subprocess
        import sys
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as base:
            saved = os.environ.get("XDG_STATE_HOME")
            os.environ["XDG_STATE_HOME"] = base
            code = ("import sys\nfrom kovan_iterm2 import toolbelt as t\nfrom tests.test_toolbelt import ViewsComeBack as V\n"
                    "t.write_views_file(V.Server(2), ['home'])\nprint('on', flush=True)\nsys.stdin.read()\nt.forget_views_file()")
            added = []

            async def add(connection, server):
                added.append(server.port)
                return ["home"]

            async def run():
                mine = self.Server(1)
                tb.write_views_file(mine, ["home"])
                second = subprocess.Popen([sys.executable, "-B", "-c", code], stdin=subprocess.PIPE,
                                          stdout=subprocess.PIPE, cwd=Path(__file__).parent.parent,
                                          env={**os.environ, "PYTHONPATH": os.pathsep.join(p or "." for p in sys.path)})
                keeper = asyncio.create_task(tb.keep_views(None, mine, ["home"], every=0.05, add=add))
                try:
                    await asyncio.to_thread(second.stdout.readline)
                    await asyncio.sleep(0.3)
                    self.assertEqual(added, [], "the second one is alive: its views stay")
                    self.assertEqual(tb.registered_view_url("home"), self.Server(2).url("home"))
                    await asyncio.to_thread(second.communicate)
                    for _ in range(400):
                        if await asyncio.to_thread(tb.registered_view_url, "home") == mine.url("home"):
                            break
                        await asyncio.sleep(0.05)
                    self.assertEqual(added, [1], "registered again, once")
                    self.assertEqual(tb.registered_view_url("home"), mine.url("home"))
                finally:
                    keeper.cancel()
                    second.kill()
                    second.wait()
            try:
                asyncio.run(run())
            finally:
                if saved is None:
                    del os.environ["XDG_STATE_HOME"]
                else:
                    os.environ["XDG_STATE_HOME"] = saved


    def put_back(self, answers):
        """How often the loop registers, for the answers of one look after the other."""
        added, looks = [], list(answers)

        async def add(connection, server):
            added.append(1)
            return ["home"]

        async def run():
            task = asyncio.create_task(tb.keep_views(None, None, ["home"], every=0.001, add=add))
            while looks and not task.done():
                await asyncio.sleep(0.001)
            await asyncio.sleep(0.02)
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)
        saved = tb.registered_view_url, tb.write_views_file
        tb.registered_view_url = lambda name: looks.pop(0) if looks else "there"
        tb.write_views_file = lambda server, names: None
        try:
            asyncio.run(run())
        finally:
            tb.registered_view_url, tb.write_views_file = saved
        return len(added)

    def test_one_look_that_fails_registers_nothing_and_ends_nothing(self):
        self.assertEqual(self.put_back(["there", None, "there", None, "there"]), 0)
        self.assertEqual(self.put_back([None, None, None, "there", None, None, "there"]), 2)

    def test_it_registers_five_times_at_most(self):
        self.assertEqual(self.put_back([None] * 60), 5, "where no record can be kept")
        self.assertEqual(self.put_back([None, None, "there"] * 20), 5, "and also when each one succeeds")


class AutoLaunchEntry(unittest.TestCase):
    def test_the_toolbelt_starts_with_iterm2(self):
        from kovan_iterm2 import autolaunch, toolbelt
        self.assertIn("toolbelt", autolaunch.MODULES)
        self.assertTrue(inspect.iscoroutinefunction(toolbelt.autolaunch))

    def test_a_module_that_falls_leaves_the_others_running(self):
        import contextlib
        import io

        from kovan_iterm2 import autolaunch, live, toolbelt
        done = []

        async def falls(connection):
            raise RuntimeError("no answer")

        async def goes_on(connection):
            await asyncio.sleep(0.05)
            done.append("badges")
        saved, err = (toolbelt.autolaunch, live.autolaunch), io.StringIO()
        toolbelt.autolaunch, live.autolaunch = falls, goes_on
        try:
            with contextlib.redirect_stderr(err):
                asyncio.run(autolaunch.main(None))
        finally:
            toolbelt.autolaunch, live.autolaunch = saved
        self.assertEqual(done, ["badges"])
        self.assertIn("toolbelt ended: RuntimeError: no answer", err.getvalue())

    def test_a_missing_kovan_ends_only_the_toolbelt(self):
        import contextlib
        import io
        import os

        from kovan_iterm2 import toolbelt
        saved = os.environ.get("PATH")
        os.environ["PATH"] = ""
        err = io.StringIO()
        try:
            with contextlib.redirect_stderr(err):
                asyncio.run(toolbelt.autolaunch(None))      # returns, never raises into the AutoLaunch gather
        finally:
            os.environ["PATH"] = saved or ""
        self.assertIn("Toolbelt not started", err.getvalue())
