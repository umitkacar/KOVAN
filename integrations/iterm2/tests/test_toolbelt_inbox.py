"""The Toolbelt's inbox poller: KOVAN inbox --json -> attention policy -> items to notify (no iTerm2 here)."""
import json
import unittest
from pathlib import Path

from kovan_iterm2 import toolbelt as tb
from kovan_iterm2.attention import NotificationPolicy

FIXTURES = Path(__file__).with_name("fixtures") / "attention"


def reader(*documents):
    """A reader that returns each document once, then the last one again."""
    queue = list(documents)

    def read():
        doc = queue.pop(0) if len(queue) > 1 else queue[0]
        if isinstance(doc, Exception):
            raise doc
        return doc
    return read


class InboxPoll(unittest.TestCase):
    def setUp(self):
        self.full = json.loads((FIXTURES / "attention.json").read_text())
        self.empty = json.loads((FIXTURES / "empty.json").read_text())

    def test_first_poll_notifies_each_item_once_in_inbox_order(self):
        policy = NotificationPolicy(0)
        read = reader(self.full)
        first = tb.poll_once(read, policy)
        self.assertEqual([(i.kind, i.state) for i in first], [(i["kind"], i["state"]) for i in self.full["items"]])
        self.assertEqual(tb.poll_once(read, policy), ())          # same items: nothing new

    def test_an_unreadable_inbox_is_skipped_and_history_kept(self):
        policy = NotificationPolicy(0)
        read = reader(self.full, OSError("kovan exited 1"), self.full)
        self.assertTrue(tb.poll_once(read, policy))
        self.assertEqual(tb.poll_once(read, policy), ())          # the failing read sends nothing
        self.assertEqual(tb.poll_once(read, policy), ())          # and does not re-arm the old items

    def test_a_malformed_inbox_is_skipped(self):
        policy = NotificationPolicy(0)
        self.assertEqual(tb.poll_once(reader({"items": "x"}), policy), ())
        self.assertEqual(tb.poll_once(reader(ValueError("not json")), policy), ())

    def test_an_item_that_leaves_and_returns_notifies_again(self):
        policy = NotificationPolicy(0)
        read = reader(self.full, self.empty, self.full)
        self.assertTrue(tb.poll_once(read, policy))
        self.assertEqual(tb.poll_once(read, policy), ())
        self.assertTrue(tb.poll_once(read, policy))

    def test_only_this_clients_gateway_is_chosen(self):
        pairs = [("other-server", "s-other"), ("mine", "s-mine"), ("mine-too", None)]
        self.assertEqual(tb.pick_gateway(pairs, {"mine"}), "s-mine")
        self.assertIsNone(tb.pick_gateway(pairs, set()))                 # nothing owned: no gateway
        self.assertIsNone(tb.pick_gateway(pairs, {"mine-too"}))          # owned but no gateway session
        self.assertIsNone(tb.pick_gateway([("other-server", "s-other")], {"mine"}))

    def test_the_poll_interval_is_two_seconds(self):
        self.assertEqual(tb.INBOX_EVERY, 2.0)


if __name__ == "__main__":
    unittest.main()


class QuietWhenNoServer(unittest.TestCase):
    """AutoLaunch starts with iTerm2, often before any KOVAN server exists: `kovan inbox --json` then exits non-zero
    every round. That must send nothing and print one line, not one line every two seconds."""

    def test_a_failing_kovan_is_reported_once_and_its_recovery_once(self):
        import subprocess

        from kovan_iterm2.attention import NotificationPolicy

        lines = []
        log = tb.StateLog(lines.append)
        policy = NotificationPolicy()

        def missing():
            raise subprocess.CalledProcessError(1, ["kovan", "inbox", "--json"])

        for _ in range(5):
            self.assertEqual(tb.poll_once(missing, policy, log), ())
        self.assertEqual(len(lines), 1)
        self.assertIn("CalledProcessError", lines[0])
        empty = json.loads((FIXTURES / "empty.json").read_text())
        for _ in range(3):
            tb.poll_once(reader(empty), policy, log)
        self.assertEqual(len(lines), 2)
        self.assertIn("available again", lines[1])
        tb.poll_once(reader(ValueError("not json")), policy, log)
        self.assertEqual(len(lines), 3, "a new failure class is reported again")
