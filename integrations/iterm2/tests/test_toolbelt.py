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

    def test_cli_dispatches_toolbelt_with_the_route(self):
        from kovan_iterm2 import cli
        self.assertIn("toolbelt", cli.OWN)


if __name__ == "__main__":
    unittest.main()


class AutoLaunchEntry(unittest.TestCase):
    def test_the_toolbelt_starts_with_iterm2(self):
        from kovan_iterm2 import autolaunch, toolbelt
        self.assertIn("toolbelt", autolaunch.MODULES)
        self.assertTrue(inspect.iscoroutinefunction(toolbelt.autolaunch))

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
