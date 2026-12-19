"""LATER item of the state read: two panes vanish in one poll; removals keep the prior order."""

import unittest
from pathlib import Path

from kovan_iterm2.state import diff, parse_list

FIXTURES = Path(__file__).with_name("fixtures")


class VanishedOrder(unittest.TestCase):
    def test_two_vanished_panes_keep_the_prior_order(self):
        before = parse_list((FIXTURES / "list-before.json").read_bytes())
        self.assertGreaterEqual(len(before), 3)
        kept = before[1:-1]
        gone = (before[0], before[-1])
        events = diff(before, kept)
        vanished = [e.pane_id for e in events if e.kind == "vanished"]
        self.assertEqual(vanished, [p.id for p in gone])
        # and in the reverse listing order the events follow that order too
        events = diff(tuple(reversed(before)), kept)
        self.assertEqual([e.pane_id for e in events if e.kind == "vanished"], [gone[1].id, gone[0].id])


if __name__ == "__main__":
    unittest.main()
