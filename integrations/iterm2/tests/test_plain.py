"""Text from KOVAN shown natively (badge, status bar, notification) loses the characters plain.UNSAFE names:
controls, separators and the invisible direction characters that could reverse the visible order of a line."""

import re
import unittest

from kovan_iterm2 import badges, notify
from kovan_iterm2.attention import Item
from kovan_iterm2.plain import UNSAFE

RLO, LRI, PDI, ZWSP, BOM, ZWJ = "\u202e", "\u2066", "\u2069", "\u200b", "\ufeff", "\u200d"
LEFTOVER = re.compile("[\\x00-\\x1f\\x7f-\\x9f\\u2028\\u2029\\u061c\\u200b\\u200e\\u200f\\u202a-\\u202e\\u2060-\\u2069\\ufeff]")


class Plain(unittest.TestCase):
    def test_the_rule_drops_direction_characters_and_keeps_joiners(self):
        self.assertEqual(UNSAFE.sub("", f"{RLO}cba{PDI}{ZWSP}{BOM}\x07a{ZWJ}b"), f"cbaa{ZWJ}b")

    def test_a_badge_name_cannot_reverse_its_line(self):
        name, label = badges.badge_text(f"{RLO}gnp.exe{LRI}", "WORKING").split("\n")   # two lines by design
        self.assertEqual((name, label), ("gnp.exe", "WORKING"))
        self.assertIsNone(LEFTOVER.search(name))

    def test_a_notification_cannot_reverse_its_line(self):
        item = Item(kind="pane", state="blocked", session="studio", id="%1", task=f"{RLO}deliver{PDI}",
                    window=f"{LRI}1 work")
        title, body = notify.message(item)
        self.assertEqual(body, "studio / 1 work · deliver")
        self.assertIsNone(LEFTOVER.search(title + body))
        self.assertIsNone(LEFTOVER.search(notify.osc9(title, body)[4:-1].decode("utf-8")))
