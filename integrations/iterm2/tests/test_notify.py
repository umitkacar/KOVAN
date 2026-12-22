"""Attention items as iTerm2 notifications (OSC 9 written to the front end's own session, never to an agent pane)."""

import unittest

from kovan_iterm2 import notify
from kovan_iterm2.attention import Item


def pane(state, **kw):
    base = {"kind": "pane", "state": state, "session": "studio", "id": "%2", "task": "fix the parser",
            "window": "T2-review", "name": "claude %2"}
    base.update(kw)
    return Item(**base)


def handoff(state, **kw):
    base = {"kind": "handoff", "state": state, "session": "studio", "id": "h7", "task": "review the board",
            "source": "%1", "target": "%2"}
    base.update(kw)
    return Item(**base)


class Message(unittest.TestCase):
    def test_pane_states_are_named(self):
        for state, word in (("blocked", "APPROVAL"), ("down", "DOWN"), ("done", "DONE")):
            title, body = notify.message(pane(state))
            self.assertEqual(title, f"KOVAN {word}")
            self.assertIn("studio / T2-review", body)
            self.assertIn("fix the parser", body)

    def test_handoffs_are_named(self):
        for state in ("pending", "expired", "orphaned"):
            title, body = notify.message(handoff(state))
            self.assertEqual(title, f"KOVAN handoff {state}")
            self.assertIn("%1 -> %2", body)
            self.assertIn("review the board", body)

    def test_text_is_plain_and_bounded(self):
        title, body = notify.message(pane("blocked", task="a\x1b]9;fake\x07b\x9c\nc" + "x" * 500))
        for text in (title, body):
            for bad in ("\x1b", "\x07", "\x9c", "\n"):
                self.assertNotIn(bad, text)
        self.assertLessEqual(len(body), notify.MAX_BODY)


class Osc9(unittest.TestCase):
    def test_framing(self):
        self.assertEqual(notify.osc9("KOVAN BLOCKED", "studio / T2-review"),
                         b"\x1b]9;KOVAN BLOCKED: studio / T2-review\x07")

    def test_a_terminator_inside_the_text_cannot_end_the_sequence_early(self):
        raw = notify.osc9("t\x07", "b\x1b\\x\x9c")
        self.assertEqual(raw.count(b"\x07"), 1)
        self.assertTrue(raw.endswith(b"\x07"))
        self.assertNotIn(b"\x1b\\", raw)

    def test_sequences_keep_the_decision_order(self):
        items = (pane("blocked"), handoff("pending"), pane("done", id="%3"))
        out = notify.sequences(items)
        self.assertEqual(len(out), 3)
        self.assertIn(b"KOVAN APPROVAL", out[0])
        self.assertIn(b"handoff pending", out[1])
        self.assertIn(b"KOVAN DONE", out[2])


if __name__ == "__main__":
    unittest.main()
