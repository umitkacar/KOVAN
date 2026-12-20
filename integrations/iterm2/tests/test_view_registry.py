"""The one view registry (server.REGISTRY): names, Toolbelt order and titles, optional views and dispatch all come
from it, so a new view is one row and two PRs adding views no longer edit the same if-chain."""
from __future__ import annotations

import json
import unittest
from pathlib import Path

from kovan_iterm2 import server, toolbelt
from kovan_iterm2.server import REGISTRY, ViewServer, _render

FIXTURES = Path(__file__).parent / "fixtures"


def snapshot(name):
    files = {"sidebar": "views/list.json", "board": "views/list.json", "home": "views/home.json",
             "inbox": "views/inbox.json", "flow": "views/history.json", "review": "navigation/review.json"}
    if name not in files:
        return None
    return json.loads((FIXTURES / files[name]).read_text())


class Registry(unittest.TestCase):
    def test_names_are_unique_and_are_the_served_names(self):
        names = [view.name for view in REGISTRY]
        self.assertEqual(len(names), len(set(names)))
        self.assertEqual(server._VIEW_NAMES, frozenset(names))

    def test_toolbelt_views_follow_the_registry_order_without_optional_ones(self):
        self.assertEqual(toolbelt.VIEWS, tuple((v.name, v.title) for v in REGISTRY if not v.optional))
        self.assertEqual([name for name, _ in toolbelt.VIEWS], ["sidebar", "board", "home", "inbox", "flow", "desk"])

    def test_review_is_registered_only_with_its_source(self):
        plain = ViewServer(lambda name: [], lambda pane: True)
        with_review = ViewServer(lambda name: [], lambda pane: True, review_source=dict)
        self.assertNotIn("review", [v.name for v in plain.available_views()])
        self.assertEqual(with_review.available_views()[-1].name, "review")
        self.assertEqual([v.name for v in with_review.available_views()][:-1], [v.name for v in plain.available_views()])

    def test_every_registered_view_renders_through_dispatch(self):
        for view in REGISTRY:
            data = snapshot(view.name)
            if data is None:
                continue                      # desk has its own JSON tests; no shared fixture here
            with self.subTest(view=view.name):
                html = _render(view.name, data, "/token/focus", "", "/token/native")
                self.assertIn("<title>KOVAN / ", html)
                self.assertNotIn("<script", html)

    def test_an_unknown_view_is_refused(self):
        with self.assertRaisesRegex(ValueError, "Unknown view"):
            _render("nope", [], "/token/focus", "")
        with self.assertRaisesRegex(ValueError, "Unknown view"):
            ViewServer(lambda name: [], lambda pane: True).url("nope")
