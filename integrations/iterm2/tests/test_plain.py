"""Text from KOVAN shown natively (badge, status bar, notification) loses the characters plain.UNSAFE names:
controls, separators and the invisible direction characters that could reverse the visible order of a line."""

import re
import unittest

from kovan_iterm2 import badges, notify, plain, views
from kovan_iterm2.attention import Item
from kovan_iterm2.plain import UNSAFE

RLO, LRI, PDI, ZWSP, BOM, ZWJ = "\u202e", "\u2066", "\u2069", "\u200b", "\ufeff", "\u200d"
LEFTOVER = re.compile("[\\x00-\\x1f\\x7f-\\x9f\\u2028\\u2029\\u061c\\u200b\\u200e\\u200f\\u202a-\\u202e\\u2060-\\u2069\\ufeff]")


def statusbar_line(reason):
    from dataclasses import replace
    from pathlib import Path

    from kovan_iterm2 import statusbar
    from kovan_iterm2.state import parse_list
    agent = parse_list((Path(__file__).with_name("fixtures") / "list-before.json").read_bytes())[2]
    return statusbar.explain(replace(agent, state_source="", state_reason="", activity_status=reason))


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

    def test_tag_characters_and_variation_selectors_go_too(self):
        # kadi #228 r1: the views' set also drops U+180B-F, U+FE00-F, tags U+E0000-7F and U+E0100-1EF.
        tags = "".join(chr(0xE0000 + c) for c in (0x01, 0x41, 0x42, 0x43, 0x7F, 0x20))
        hidden = f"ok{tags}\ufe0f\u180e\U000e0100!"
        self.assertEqual(plain.drop(hidden), "ok!")
        self.assertEqual(plain.spaced(hidden), "ok!")
        self.assertEqual(statusbar_line(hidden), "ok!")

    def test_views_and_native_text_share_one_set(self):
        self.assertIs(views._INVISIBLE, plain.INVISIBLE)
        sample = "a" + "".join(chr(c) for c in (0x061C, 0x180E, 0x200B, 0x200E, 0x202E, 0x2066, 0xFE0F, 0xFEFF,
                                                  0xE0041, 0xE0100)) + "b\u200dc"
        self.assertEqual(views._clean(sample), plain.drop(sample))
