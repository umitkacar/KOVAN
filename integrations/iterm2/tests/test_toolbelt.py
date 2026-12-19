"""Toolbelt plain logic (the iTerm2 calls run in the real-window check, not here)."""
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
        self.assertEqual(names, ["sidebar", "board", "home", "inbox", "flow"])
        ids = [tb.tool_identifier(n) for n in names]
        self.assertEqual(len(set(ids)), len(ids))
        for n in names:
            self.assertTrue(hasattr(views, f"render_{n}"), n)    # every tool has a view that renders it

    def test_cli_dispatches_toolbelt_with_the_route(self):
        from kovan_iterm2 import cli
        self.assertIn("toolbelt", cli.OWN)


if __name__ == "__main__":
    unittest.main()
