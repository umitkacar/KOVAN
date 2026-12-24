# integrations/iterm2/tests/test_views.py
"""Fixture-based tests for the native KOVAN Toolbelt HTML views.

MEASURED (from the supplied reference files):
- board-print.txt:3-12 contains "TODO (2)", "DOING (0)", "REVIEW (1)",
  and "DONE (0)", with pane IDs %0, %3, and %2 in printed order.
- list-board.json:1 contains one pinned "lane":"review".
- inbox.json:1 contains "kind":"handoff", "age_ms":81, and "unknown":3.
- handoff.json:1 contains "note":"Check flags".
- home.json:1 contains "group":"Studio" and "session":"studio".

HYPOTHESIS:
- Synthetic inbox pane records exercise the expected pane-item shape because
  inbox.json:1 provides only a handoff example.

These tests have not been run.
"""

from __future__ import annotations

from copy import deepcopy
from datetime import UTC, datetime, timedelta
from html import escape
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess
import unittest

from kovan_iterm2 import core_link as _cl
from kovan_iterm2 import views
from kovan_iterm2.state import parse_list
from tests.test_core_link import installed_kovan, private_dir


_FIXTURES = Path(__file__).resolve().parent / "fixtures" / "views"
_FOCUS = "/focus"

_CSP = (
    "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'"
)


def fixture_text(name: str) -> str:
    return (_FIXTURES / name).read_text(encoding="utf-8")


def fixture(name: str):
    return json.loads(fixture_text(name))


class Document(HTMLParser):
    """Inspect generated HTML structurally, without a browser or mocks."""

    def __init__(self, document: str):
        super().__init__(convert_charrefs=True)
        self.tags = []
        self.declarations = []
        self.policies = []
        self.forms = []
        self.lanes = {}
        self.lane_headings = {}
        self.headings = []
        self.records = []
        self.times = []
        self.warnings = []
        self.visible_parts = []

        self._lane = None
        self._form = None
        self._record = None
        self._heading = None
        self._heading_parts = []
        self._warning_parts = None
        self._in_body = False
        self._in_button = False
        self._span_class = None

        self.feed(document)
        self.close()

    def handle_decl(self, decl):
        self.declarations.append(decl.lower())

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        classes = attributes.get("class", "").split()
        self.tags.append(tag)

        if tag == "body":
            self._in_body = True

        if (
            tag == "meta"
            and attributes.get("http-equiv") == "Content-Security-Policy"
        ):
            self.policies.append(attributes.get("content"))

        if tag == "section" and "lane" in classes:
            self._lane = attributes["data-lane"]
            self.lanes[self._lane] = []

        if tag in ("h1", "h2", "h3"):
            self._heading = tag
            self._heading_parts = []

        if tag == "form":
            self._form = {
                "attrs": attributes,
                "inputs": [],
                "buttons": [],
                "fields": {},
                "text": [],
            }
            self.forms.append(self._form)

            if self._lane is not None:
                self.lanes[self._lane].append(self._form)

        if tag == "input" and self._form is not None:
            self._form["inputs"].append(attributes)

        if tag == "button" and self._form is not None:
            self._form["buttons"].append(attributes)
            self._in_button = True

        if tag == "span" and self._in_button:
            self._span_class = attributes.get("class")

        if tag == "article":
            self._record = {"attrs": attributes, "text": []}
            self.records.append(self._record)

        if tag == "time":
            self.times.append(attributes)

        if tag == "aside" and attributes.get("role") == "alert":
            self._warning_parts = []

    def handle_endtag(self, tag):
        if tag == "body":
            self._in_body = False

        if tag == "section" and self._lane is not None:
            self._lane = None

        if tag == self._heading:
            text = "".join(self._heading_parts)
            self.headings.append((tag, text))
            if self._lane is not None and tag == "h2":
                self.lane_headings[self._lane] = text
            self._heading = None

        if tag == "form":
            self._form = None

        if tag == "button":
            self._in_button = False

        if tag == "span":
            self._span_class = None

        if tag == "article":
            self._record = None

        if tag == "aside" and self._warning_parts is not None:
            self.warnings.append("".join(self._warning_parts))
            self._warning_parts = None

    def handle_data(self, data):
        if self._in_body:
            self.visible_parts.append(data)

        if self._heading is not None:
            self._heading_parts.append(data)

        if self._form is not None and self._in_button:
            self._form["text"].append(data)
            if self._span_class:
                fields = self._form["fields"]
                key = self._span_class
                fields[key] = fields.get(key, "") + data

        if self._record is not None:
            self._record["text"].append(data)

        if self._warning_parts is not None:
            self._warning_parts.append(data)

    @property
    def visible_text(self):
        return " ".join(self.visible_parts)

    @property
    def pane_ids(self):
        return [
            form["inputs"][0]["value"]
            for form in self.forms
        ]


def printed_board():
    """Parse KOVAN's text board independently of the HTML implementation."""
    lanes = {}
    lane = None

    for line in fixture_text("board-print.txt").splitlines():
        if not line.strip() or line.startswith("KOVAN"):
            continue

        heading = re.fullmatch(
            r"(TODO|DOING|REVIEW|DONE) \((\d+)\)",
            line,
        )
        if heading:
            lane = heading.group(1).lower()
            lanes[lane] = {
                "heading": line,
                "count": int(heading.group(2)),
                "cards": [],
            }
            continue

        card = re.fullmatch(
            r"  (%[0-9]+)  \[([^\]]+)\]  (.*?)  ·  (.*?) / (.*)",
            line,
        )

        if card is None or lane is None:
            raise AssertionError(f"Unexpected board-print.txt line: {line!r}")

        pane_id, state, title, window, name = card.groups()
        lanes[lane]["cards"].append(
            {
                "id": pane_id,
                "state": state,
                "title": title,
                "window": window,
                "name": name,
            }
        )

    return lanes


class ViewTests(unittest.TestCase):
    def assert_document(self, html):
        self.assertIsInstance(html, str)
        self.assertTrue(html.startswith("<!doctype html>"))
        self.assertTrue(html.rstrip().endswith("</html>"))

        document = Document(html)
        self.assertEqual(document.declarations, ["doctype html"])
        self.assertEqual(document.policies, [_CSP])
        self.assertEqual(document.tags.count("html"), 1)
        self.assertEqual(document.tags.count("head"), 1)
        self.assertEqual(document.tags.count("body"), 1)
        self.assertEqual(document.tags.count("main"), 1)
        self.assertNotIn("script", document.tags)
        self.assertNotIn("iframe", document.tags)
        self.assertNotIn("link", document.tags)
        self.assertNotIn("img", document.tags)
        return document

    def assert_focus_forms(self, document, pane_ids, action=_FOCUS):
        self.assertEqual(document.pane_ids, pane_ids)
        self.assertEqual(len(document.forms), len(pane_ids))

        for form, pane_id in zip(document.forms, pane_ids, strict=True):
            self.assertEqual(form["attrs"]["method"], "post")
            self.assertEqual(form["attrs"]["action"], action)
            self.assertEqual(
                form["inputs"],
                [{"type": "hidden", "name": "pane", "value": pane_id}],
            )
            self.assertEqual(len(form["buttons"]), 1)
            self.assertEqual(form["buttons"][0]["type"], "submit")

    def test_every_view_is_a_complete_script_free_document(self):
        outputs = {
            "sidebar": views.render_sidebar(
                fixture("list.json"), focus_url=_FOCUS
            ),
            "board": views.render_board(
                fixture("list-board.json"), focus_url=_FOCUS
            ),
            "home": views.render_home(
                fixture("home.json"), focus_url=_FOCUS
            ),
            "inbox": views.render_inbox(fixture("inbox.json")),
            "flow": views.render_flow(fixture("history.json")),
        }

        for name, html in outputs.items():
            with self.subTest(view=name):
                document = self.assert_document(html)
                self.assertIn("KOVAN", document.visible_text)

    def test_sidebar_renders_one_focus_form_per_pane(self):
        panes = fixture("list.json")
        html = views.render_sidebar(panes, focus_url=_FOCUS)
        document = self.assert_document(html)

        self.assert_focus_forms(document, ["%0", "%2", "%3"])

        for pane, form in zip(panes, document.forms, strict=True):
            self.assertEqual(form["fields"]["title"], pane["name"])
            self.assertEqual(form["fields"]["meta"], pane["window"])
            self.assertEqual(form["fields"]["badge"], "Shell")

    def test_sidebar_prefers_nonblank_task_titles(self):
        panes = fixture("list-board.json")
        panes[2]["task"] = " \t\n "

        document = Document(
            views.render_sidebar(panes, focus_url=_FOCUS)
        )

        self.assertEqual(
            [form["fields"]["title"] for form in document.forms],
            ["Review the sidebar", "Run the API tests", "bash %3"],
        )

    def test_sidebar_attention_filter(self):
        source = fixture("list.json")[0]
        states = ["working", "blocked", "idle", "done", "down", "unknown"]
        panes = [
            dict(source, id=f"%{index}", state=state)
            for index, state in enumerate(states)
        ]

        document = Document(
            views.render_sidebar(
                panes,
                focus_url=_FOCUS,
                attention_only=True,
            )
        )

        self.assert_focus_forms(document, ["%1", "%3", "%4"])
        self.assertEqual(
            [form["fields"]["badge"] for form in document.forms],
            ["APPROVAL", "Done", "Down"],
        )

    def test_sidebar_attention_follows_kovan_flag_when_present(self):
        # KOVAN J2 (list --json "attention"): an unread working pane needs you; a seen done pane does not.
        source = fixture("list.json")[0]
        panes = [
            dict(source, id="%0", state="working", attention=True),
            dict(source, id="%1", state="done", attention=False),
            dict(source, id="%2", state="blocked", attention=True),
            dict(source, id="%3", state="idle", attention=False),
        ]
        document = Document(views.render_sidebar(panes, focus_url=_FOCUS, attention_only=True))
        self.assert_focus_forms(document, ["%0", "%2"])

    def test_sidebar_next_attention_key_moves_to_the_next_flagged_row(self):
        import re as _re

        source = fixture("list.json")[0]
        flags = [False, True, False, True, False]
        panes = [dict(source, id=f"%{i}", state="working", attention=f) for i, f in enumerate(flags)]

        def target(at):
            html = views.render_sidebar(panes, focus_url=_FOCUS, navigation={"at": str(at)})
            m = _re.search(r'<a accesskey="a" href="\?[^"]*?at=([0-9]+)[^"]*">Next attention</a>', html)
            self.assertIsNotNone(m, "the sidebar offers 'a'")
            return int(m.group(1))

        self.assertEqual(target(0), 1)
        self.assertEqual(target(1), 3)
        self.assertEqual(target(3), 1, "wraps to the first row that needs you")
        none = views.render_sidebar([dict(p, attention=False) for p in panes], focus_url=_FOCUS, navigation={"at": "0"})
        self.assertNotIn('accesskey="a"', none, "no row needs you: no 'a' link")

    def test_pane_attention_must_be_a_boolean(self):
        source = dict(fixture("list.json")[0], attention="yes")
        with self.assertRaises(ValueError):
            views.render_sidebar([source], focus_url=_FOCUS)

    def test_sidebar_query_matches_name_task_or_window(self):
        panes = fixture("list-board.json")
        cases = [
            ("ZsH", ["%0"]),
            ("sIdEbAr", ["%0"]),
            ("API TESTS", ["%2"]),
            ("0 WoRk", ["%0", "%2"]),
            ("1 TESTS", ["%3"]),
            ("BASH", ["%2", "%3"]),
            ("", ["%0", "%2", "%3"]),
            ("no such pane", []),
        ]

        for query, expected in cases:
            with self.subTest(query=query):
                document = Document(
                    views.render_sidebar(
                        panes,
                        focus_url=_FOCUS,
                        query=query,
                    )
                )
                self.assert_focus_forms(document, expected)

                if not expected:
                    self.assertIn("No matching panes.", document.visible_text)

    def test_sidebar_combines_filters_without_reordering(self):
        panes = fixture("list-board.json")
        panes[0]["state"] = "blocked"
        panes[1]["state"] = "working"
        panes[2]["state"] = "done"

        document = Document(
            views.render_sidebar(
                panes,
                focus_url=_FOCUS,
                attention_only=True,
                query="bash",
            )
        )

        self.assert_focus_forms(document, ["%3"])

    def test_sidebar_uses_unicode_casefold(self):
        panes = fixture("list.json")
        panes[0]["name"] = "Straße"

        document = Document(
            views.render_sidebar(
                panes, focus_url=_FOCUS, query="STRASSE"
            )
        )

        self.assert_focus_forms(document, ["%0"])

    def test_board_matches_native_print_lane_membership_order_and_text(self):
        expected = printed_board()
        html = views.render_board(
            fixture("list-board.json"),
            focus_url=_FOCUS,
        )
        document = self.assert_document(html)

        self.assertEqual(
            list(expected),
            ["todo", "doing", "review", "done"],
        )
        self.assertEqual(list(document.lanes), list(expected))

        for lane, reference in expected.items():
            with self.subTest(lane=lane):
                forms = document.lanes[lane]
                cards = reference["cards"]

                self.assertEqual(
                    document.lane_headings[lane],
                    reference["heading"],
                )
                self.assertEqual(len(forms), reference["count"])
                self.assertEqual(len(cards), reference["count"])
                self.assertEqual(
                    [form["inputs"][0]["value"] for form in forms],
                    [card["id"] for card in cards],
                )

                for form, card in zip(forms, cards, strict=True):
                    self.assertEqual(
                        form["fields"]["pane-id"], card["id"]
                    )
                    self.assertEqual(
                        form["fields"]["badge"], f'[{card["state"]}]'
                    )
                    self.assertEqual(
                        form["fields"]["title"], card["title"]
                    )
                    self.assertEqual(
                        form["fields"]["meta"],
                        f'· {card["window"]} / {card["name"]}',
                    )

        self.assert_focus_forms(document, ["%0", "%3", "%2"])

    def test_board_lane_is_manual_or_follows_the_state_like_kovan_board(self):
        # src/mux/tasks.rs:7-33: an exact manual lane wins; otherwise working -> doing, blocked/down -> review,
        # done -> done, anything else -> todo. Measured live: an unlaned working pane is DOING in `kovan board --print`.
        source = fixture("list.json")[0]
        cases = [
            ("done", "working"),
            ("doing", "done"),
            ("review", "idle"),
            ("todo", "down"),
            ("REVIEW", "blocked"),
            ("unknown-lane", "done"),
            ("", "working"),
            (" doing ", "unknown"),
            ("", "down"),
        ]
        panes = [
            dict(source, id=f"%{index}", lane=lane, state=state)
            for index, (lane, state) in enumerate(cases)
        ]

        document = Document(
            views.render_board(panes, focus_url=_FOCUS)
        )

        actual = {
            lane: [form["inputs"][0]["value"] for form in forms]
            for lane, forms in document.lanes.items()
        }

        self.assertEqual(
            actual,
            {
                "todo": ["%3", "%7"],
                "doing": ["%1", "%6"],
                "review": ["%2", "%4", "%8"],
                "done": ["%0", "%5"],
            },
        )

    def test_board_preserves_nonblank_titles_and_falls_back_for_blank(self):
        panes = fixture("list.json")
        panes[0]["task"] = "  Preserve padding  "
        panes[1]["task"] = "\t \n"
        panes[2]["task"] = "\u2003"

        document = Document(
            views.render_board(panes, focus_url=_FOCUS)
        )

        self.assertEqual(
            [form["fields"]["title"] for form in document.forms],
            ["  Preserve padding  ", "bash %2", "bash %3"],
        )

    def test_board_uses_terminal_state_palette_not_tab_colors(self):
        source = fixture("list.json")[0]
        colors = {
            "blocked": "#ffaf5f",
            "working": "#87d7ff",
            "idle": "#87ffaf",
            "done": "#d7afff",
            "down": "#ff8787",
            "unknown": "#b2b2b2",
        }
        panes = [
            dict(source, id=f"%{index}", state=state, lane="review")
            for index, state in enumerate(colors)
        ]

        document = Document(
            views.render_board(panes, focus_url=_FOCUS)
        )

        for form, color in zip(
            document.lanes["review"], colors.values(), strict=True
        ):
            self.assertEqual(
                form["buttons"][0]["style"],
                f"--state: {color}",
            )

    def test_pane_text_is_cleaned_and_escaped_in_all_focus_views(self):
        dangerous = (
            '<script>alert("x")</script> & \'quoted\''
            "\u202e"
            "\nnext\tline\x1b"
        )
        cleaned = (
            '<script>alert("x")</script> & \'quoted\''
            " next line "
        )
        panes = fixture("list.json")
        panes[0]["name"] = dangerous
        panes[0]["window"] = dangerous

        groups = fixture("home.json")
        groups[0]["panes"] = panes

        outputs = {
            "sidebar": views.render_sidebar(panes, focus_url=_FOCUS),
            "board": views.render_board(panes, focus_url=_FOCUS),
            "home": views.render_home(groups, focus_url=_FOCUS),
        }

        for name, html in outputs.items():
            with self.subTest(view=name):
                document = self.assert_document(html)
                self.assertNotIn("<script>", html)
                self.assertNotIn("\u202e", html)
                self.assertNotIn("\x1b", html)
                self.assertIn(escape(cleaned, quote=True), html)
                self.assertEqual(
                    document.forms[0]["fields"]["title"],
                    cleaned,
                )
                self.assertIn(
                    cleaned, document.forms[0]["fields"]["meta"]
                )

    def test_clean_matches_rust_invisible_ranges_and_preserves_joiners(self):
        removed = (
            "\u061c"
            "\u180b\u180c\u180d\u180e\u180f"
            "\u200b\u200e\u200f"
            "\u202a\u202b\u202c\u202d\u202e"
            "\u2060\u2061\u2062\u2063\u2064"
            "\u2065\u2066\u2067\u2068\u2069"
            "\ufe00\ufe0f\ufeff"
            "\U000e0000\U000e007f"
            "\U000e0100\U000e01ef"
        )
        preserved = "e\u0301\u200c\u200d"
        panes = fixture("list.json")
        panes[0]["name"] = "A" + removed + preserved + "B"

        document = Document(
            views.render_sidebar(panes, focus_url=_FOCUS)
        )

        self.assertEqual(
            document.forms[0]["fields"]["title"],
            "A" + preserved + "B",
        )

    def test_clean_replaces_each_control_and_whitespace_with_one_space(self):
        panes = fixture("list.json")
        panes[0]["name"] = "A\x00\x1b\x7f\x85\t\r\n\u00a0\u2028B"

        document = Document(
            views.render_sidebar(panes, focus_url=_FOCUS)
        )

        self.assertEqual(
            document.forms[0]["fields"]["title"],
            "A" + " " * 9 + "B",
        )

    def test_task_is_escaped_before_display(self):
        panes = fixture("list-board.json")
        panes[0]["task"] = '<img src=x onerror="bad()">\u202e & test'

        for renderer in (views.render_sidebar, views.render_board):
            with self.subTest(renderer=renderer.__name__):
                html = renderer(panes, focus_url=_FOCUS)
                document = self.assert_document(html)
                self.assertNotIn("\u202e", html)
                self.assertIn(
                    "&lt;img src=x onerror=&quot;bad()&quot;&gt; &amp; test",
                    html,
                )
                self.assertEqual(
                    document.forms[0]["fields"]["title"],
                    '<img src=x onerror="bad()"> & test',
                )

    def test_focus_url_is_escaped_in_attribute_context(self):
        action = '/focus?label="quoted"&value=\'other\''
        cases = (
            (views.render_sidebar, fixture("list.json")),
            (views.render_board, fixture("list-board.json")),
            (views.render_home, fixture("home.json")),
        )

        for renderer, data in cases:
            with self.subTest(renderer=renderer.__name__):
                html = renderer(data, focus_url=action)
                document = self.assert_document(html)
                self.assertIn(
                    f'action="{escape(action, quote=True)}"',
                    html,
                )
                self.assertTrue(document.forms)
                for form in document.forms:
                    self.assertEqual(form["attrs"]["action"], action)
                    self.assertNotIn("onclick", form["attrs"])

    def test_invalid_focus_urls_are_rejected_even_for_empty_data(self):
        invalid = [
            "",
            "focus",
            "https://example.invalid/focus",
            "javascript:alert(1)",
            "//example.invalid/focus",
            "/\\example.invalid/focus",
            "/focus\nother",
            "/\t/example.invalid",
            None,
            123,
        ]

        for renderer in (
            views.render_sidebar,
            views.render_board,
            views.render_home,
        ):
            for action in invalid:
                with self.subTest(renderer=renderer.__name__, action=action):
                    with self.assertRaisesRegex(ValueError, "focus_url"):
                        renderer([], focus_url=action)

    def test_home_renders_group_session_and_panes(self):
        document = self.assert_document(
            views.render_home(
                fixture("home.json"),
                focus_url=_FOCUS,
            )
        )

        self.assertIn(("h2", "Studio"), document.headings)
        self.assertIn(("h3", "studio"), document.headings)
        self.assert_focus_forms(document, ["%0", "%2", "%3"])
        self.assertEqual(
            document.forms[0]["fields"]["title"],
            "Review the sidebar",
        )

    def test_home_groups_sessions_and_marks_unavailable(self):
        available = fixture("home.json")[0]
        unavailable = {
            "group": "Studio",
            "session": "offline",
            "unavailable": True,
            "panes": [],
        }
        empty = {
            "group": "Other",
            "session": "empty",
            "unavailable": False,
            "panes": [],
        }

        document = Document(
            views.render_home(
                [available, unavailable, empty],
                focus_url=_FOCUS,
            )
        )

        self.assertEqual(
            [
                (tag, text)
                for tag, text in document.headings
                if tag in ("h2", "h3")
            ],
            [
                ("h2", "Studio"),
                ("h3", "studio"),
                ("h3", "offline"),
                ("h2", "Other"),
                ("h3", "empty"),
            ],
        )
        self.assertIn("unavailable", document.visible_text)
        self.assertIn("No panes.", document.visible_text)
        self.assert_focus_forms(document, ["%0", "%2", "%3"])

    def test_home_escapes_group_and_session_names(self):
        groups = fixture("home.json")
        groups[0]["group"] = '<script>"Studio"</script>'
        groups[0]["session"] = "one & 'two'\u202e"

        html = views.render_home(groups, focus_url=_FOCUS)
        document = self.assert_document(html)

        self.assertIn("&lt;script&gt;&quot;Studio&quot;&lt;/script&gt;", html)
        self.assertIn("one &amp; &#x27;two&#x27;", html)
        self.assertNotIn("\u202e", html)
        self.assertIn(("h3", "one & 'two'"), document.headings)

    def test_inbox_renders_fixture_handoff_and_counts(self):
        inbox = fixture("inbox.json")
        document = self.assert_document(views.render_inbox(inbox))

        self.assertEqual(len(document.records), 1)
        self.assertEqual(
            document.records[0]["attrs"]["data-kind"],
            "handoff",
        )
        self.assertFalse(document.warnings)

        for expected in (
            "working: 0",
            "idle: 0",
            "unknown: 3",
            "Review the sidebar",
            "h1797650622375000001",
            "pending",
            "verify",
            "studio",
            "81 ms",
            "%0 → %3",
        ):
            with self.subTest(expected=expected):
                self.assertIn(expected, document.visible_text)

    def test_inbox_preserves_server_order_for_mixed_kinds(self):
        inbox = fixture("inbox.json")
        handoff = inbox["items"][0]
        first = {
            "kind": "pane",
            "id": "%8",
            "name": "First pane",
            "state": "done",
            "session": "studio",
            "window": "4 work",
            "age_ms": 90000,
        }
        last = {
            "kind": "pane",
            "id": "%1",
            "name": "Last pane",
            "state": "blocked",
            "session": "studio",
            "age_ms": 200,
            "needs_review": True,
        }
        inbox["items"] = [first, handoff, last]

        document = Document(views.render_inbox(inbox))

        self.assertEqual(
            [record["attrs"]["data-kind"] for record in document.records],
            ["pane", "handoff", "pane"],
        )
        texts = [
            " ".join(record["text"])
            for record in document.records
        ]
        self.assertIn("First pane", texts[0])
        self.assertIn("1 m 30 s", texts[0])
        self.assertIn("Review the sidebar", texts[1])
        self.assertIn("Last pane", texts[2])
        self.assertIn("needs review", texts[2])

    def test_incomplete_inbox_has_visible_warning_and_escaped_errors(self):
        inbox = fixture("inbox.json")
        inbox["complete"] = False
        inbox["errors"] = [
            'Session <script>"offline"</script> & unavailable',
            {"session": "studio", "error": "connection lost"},
        ]

        html = views.render_inbox(inbox)
        document = self.assert_document(html)

        self.assertEqual(len(document.warnings), 1)
        warning = document.warnings[0]
        self.assertIn("Incomplete inbox", warning)
        self.assertIn("connection lost", warning)
        self.assertIn("studio", warning)
        self.assertIn('<script>"offline"</script>', warning)
        self.assertIn(
            "&lt;script&gt;&quot;offline&quot;&lt;/script&gt;",
            html,
        )
        self.assertIn("Review the sidebar", document.visible_text)

    def test_incomplete_inbox_warns_even_without_errors(self):
        inbox = fixture("inbox.json")
        inbox["complete"] = False
        inbox["errors"] = []

        document = Document(views.render_inbox(inbox))

        self.assertEqual(len(document.warnings), 1)
        self.assertIn("Incomplete inbox", document.warnings[0])

    def test_flow_renders_history_as_utc(self):
        history = fixture("history.json")
        record = history[0]
        document = self.assert_document(views.render_flow(history))

        self.assertEqual(len(document.records), 1)
        self.assertEqual(len(document.times), 1)

        for key in ("id", "state", "stage", "session"):
            with self.subTest(field=key):
                self.assertIn(record[key], document.visible_text)

        self.assertIn("%0 → %3", document.visible_text)

        expected_time = datetime(1970, 1, 1, tzinfo=UTC) + timedelta(
            milliseconds=record["created"]
        )
        expected = expected_time.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"

        self.assertEqual(document.times[0]["datetime"], expected)
        self.assertIn(expected, document.visible_text)

    def test_flow_excludes_notes_from_entire_document(self):
        handoff = fixture("handoff.json")
        self.assertEqual(handoff["note"], "Check flags")

        html = views.render_flow([handoff])
        document = self.assert_document(html)

        self.assertNotIn("Check flags", html)
        self.assertNotIn(handoff["target"]["server"], html)
        self.assertIn(handoff["id"], document.visible_text)
        self.assertIn(handoff["task"], document.visible_text)

    def test_flow_excludes_malicious_notes_even_as_escaped_text(self):
        handoff = fixture("handoff.json")
        private_note = '<script>private-note-123 & "secret"</script>'
        handoff["note"] = private_note
        handoff["notes"] = [private_note]

        html = views.render_flow([handoff])

        self.assertNotIn("private-note-123", html)
        self.assertNotIn(private_note, html)
        self.assertNotIn(escape(private_note, quote=True), html)
        self.assert_document(html)

    def test_flow_escapes_all_display_fields_and_preserves_order(self):
        first = fixture("history.json")[0]
        second = deepcopy(first)
        first["id"] = "z-first"
        first["stage"] = '<script>"stage"</script>'
        first["session"] = "A & B"
        first["task"] = "Task\u202e title"
        second["id"] = "a-second"
        second["created"] = first["created"] - 10000

        html = views.render_flow([first, second])
        document = self.assert_document(html)

        self.assertIn("z-first", "".join(document.records[0]["text"]))
        self.assertIn("a-second", "".join(document.records[1]["text"]))
        self.assertIn("&lt;script&gt;&quot;stage&quot;&lt;/script&gt;", html)
        self.assertIn("A &amp; B", html)
        self.assertNotIn("\u202e", html)

    def test_empty_views_render_empty_state_lines(self):
        inbox = fixture("inbox.json")
        inbox["items"] = []

        cases = [
            (
                views.render_sidebar([], focus_url=_FOCUS),
                "No panes.",
            ),
            (
                views.render_board([], focus_url=_FOCUS),
                "No panes.",
            ),
            (
                views.render_home([], focus_url=_FOCUS),
                "No sessions.",
            ),
            (
                views.render_inbox(inbox),
                "No inbox items.",
            ),
            (
                views.render_flow([]),
                "No handoffs.",
            ),
        ]

        for html, expected in cases:
            with self.subTest(expected=expected):
                document = self.assert_document(html)
                self.assertIn(expected, document.visible_text)
                self.assertFalse(document.forms)
                self.assertFalse(document.records)

    def test_empty_board_still_has_four_columns(self):
        document = Document(
            views.render_board([], focus_url=_FOCUS)
        )

        self.assertEqual(
            document.lane_headings,
            {
                "todo": "TODO (0)",
                "doing": "DOING (0)",
                "review": "REVIEW (0)",
                "done": "DONE (0)",
            },
        )

    def test_renderers_accept_complete_json_documents(self):
        focus_cases = [
            (views.render_sidebar, "list.json"),
            (views.render_board, "list-board.json"),
            (views.render_home, "home.json"),
        ]

        for renderer, filename in focus_cases:
            with self.subTest(renderer=renderer.__name__):
                expected = renderer(fixture(filename), focus_url=_FOCUS)
                self.assertEqual(
                    renderer(fixture_text(filename), focus_url=_FOCUS),
                    expected,
                )
                self.assertEqual(
                    renderer(
                        fixture_text(filename).encode("utf-8"),
                        focus_url=_FOCUS,
                    ),
                    expected,
                )

        for renderer, filename in (
            (views.render_inbox, "inbox.json"),
            (views.render_flow, "history.json"),
        ):
            with self.subTest(renderer=renderer.__name__):
                self.assertEqual(
                    renderer(fixture_text(filename)),
                    renderer(fixture(filename)),
                )

    def test_pane_renderers_accept_existing_state_snapshots(self):
        raw = fixture_text("list-board.json")
        snapshot = parse_list(raw)

        for renderer in (views.render_sidebar, views.render_board):
            with self.subTest(renderer=renderer.__name__):
                self.assertEqual(
                    renderer(snapshot, focus_url=_FOCUS),
                    renderer(json.loads(raw), focus_url=_FOCUS),
                )

    def test_pane_renderers_reuse_state_validation(self):
        source = fixture("list.json")[0]
        missing = deepcopy(source)
        del missing["window"]

        invalid = [
            ([missing], "window"),
            ([dict(source, id="bad-id")], "id"),
            ([dict(source, state="invented")], "state"),
            ([dict(source, active=1)], "active"),
            ([dict(source, job_count=True)], "job_count"),
            ([source, deepcopy(source)], "duplicate pane id"),
            ([None], "pane object"),
        ]

        for renderer in (views.render_sidebar, views.render_board):
            for data, message in invalid:
                with self.subTest(
                    renderer=renderer.__name__,
                    message=message,
                ):
                    with self.assertRaisesRegex(ValueError, message):
                        renderer(data, focus_url=_FOCUS)

    def test_invalid_json_and_root_types_raise_value_error(self):
        for renderer in (
            views.render_sidebar,
            views.render_board,
            views.render_home,
        ):
            for data in ("{not-json", {}, None, 42):
                with self.subTest(renderer=renderer.__name__, data=data):
                    with self.assertRaisesRegex(ValueError, r".+"):
                        renderer(data, focus_url=_FOCUS)

        for renderer, invalid_root in (
            (views.render_inbox, []),
            (views.render_flow, {}),
        ):
            for data in ("{not-json", invalid_root, None, 42):
                with self.subTest(renderer=renderer.__name__, data=data):
                    with self.assertRaisesRegex(ValueError, r".+"):
                        renderer(data)

    def test_invalid_sidebar_options_raise_value_error(self):
        panes = fixture("list.json")

        with self.assertRaisesRegex(ValueError, "attention_only"):
            views.render_sidebar(
                panes, focus_url=_FOCUS, attention_only=1
            )

        with self.assertRaisesRegex(ValueError, "query"):
            views.render_sidebar(
                panes, focus_url=_FOCUS, query=None
            )

    def test_invalid_home_records_raise_value_error(self):
        record = fixture("home.json")[0]
        cases = [
            ([None], "object"),
            ([{}], "group"),
            ([dict(record, group=42)], "group"),
            ([dict(record, session=None)], "session"),
            ([dict(record, unavailable=0)], "unavailable"),
            ([dict(record, panes={})], "panes"),
            ([dict(record, panes=[{}])], "panes"),
        ]

        for data, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    views.render_home(data, focus_url=_FOCUS)

    def test_inbox_renders_real_pane_items_without_age(self):
        # A real `kovan inbox --json` capture: pane items carry no age_ms (docs/json-api.md item table).
        inbox = fixture("inbox-panes.json")
        self.assertTrue(all("age_ms" not in item for item in inbox["items"]))
        document = Document(views.render_inbox(inbox))
        self.assertEqual([r["attrs"]["data-kind"] for r in document.records], ["pane", "pane"])
        texts = [" ".join(r["text"]) for r in document.records]
        self.assertIn("1 inbox", texts[0])
        self.assertIn("2 archive", texts[1])

    def test_a_handoff_still_needs_its_age(self):
        inbox = fixture("inbox.json")
        handoff = deepcopy(inbox["items"][0])
        del handoff["age_ms"]
        with self.assertRaisesRegex(ValueError, "age_ms"):
            views.render_inbox(dict(inbox, items=[handoff]))

    def test_invalid_inbox_records_raise_value_error(self):
        inbox = fixture("inbox.json")
        item = inbox["items"][0]
        missing_destination = deepcopy(item)
        del missing_destination["to"]

        cases = [
            (dict(inbox, complete=1), "complete"),
            (dict(inbox, working=True), "working"),
            (dict(inbox, unknown=-1), "unknown"),
            (dict(inbox, errors="error"), "errors"),
            (dict(inbox, errors=[42]), "errors"),
            (dict(inbox, items={}), "items"),
            (dict(inbox, items=[None]), "object"),
            (dict(inbox, items=[dict(item, kind="other")]), "kind"),
            (dict(inbox, items=[dict(item, age_ms=-1)]), "age_ms"),
            (dict(inbox, items=[dict(item, age_ms=True)]), "age_ms"),
            (dict(inbox, items=[missing_destination]), "to"),
        ]

        for data, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    views.render_inbox(data)

    def test_invalid_flow_records_raise_value_error(self):
        handoff = fixture("history.json")[0]
        missing_stage = deepcopy(handoff)
        del missing_stage["stage"]

        cases = [
            ([None], "object"),
            ([{}], "id"),
            ([missing_stage], "stage"),
            ([dict(handoff, created=True)], "created"),
            ([dict(handoff, created=-1)], "created"),
            ([dict(handoff, created=10**30)], "created"),
            ([dict(handoff, session=None)], "session"),
            ([dict(handoff, to=42)], "to"),
        ]

        for data, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    views.render_flow(data)

    def test_rendering_is_deterministic_and_does_not_mutate_input(self):
        cases = [
            (
                views.render_sidebar,
                fixture("list.json"),
                {"focus_url": _FOCUS},
            ),
            (
                views.render_board,
                fixture("list-board.json"),
                {"focus_url": _FOCUS},
            ),
            (
                views.render_home,
                fixture("home.json"),
                {"focus_url": _FOCUS},
            ),
            (views.render_inbox, fixture("inbox.json"), {}),
            (views.render_flow, fixture("history.json"), {}),
        ]

        for renderer, data, kwargs in cases:
            with self.subTest(renderer=renderer.__name__):
                original = deepcopy(data)
                first = renderer(data, **kwargs)
                second = renderer(data, **kwargs)

                self.assertEqual(first, second)
                self.assertEqual(data, original)


class APlainShell(unittest.TestCase):
    """KOVAN says SHELL for a pane without an agent, in the sidebar, on Home and on the board (docs/json-api.md, `kind`)."""

    def test_the_panels_say_shell_and_keep_unknown_for_an_agent(self):
        row = {"id": "%1", "name": "zsh %1", "window": "work", "agent": None, "state": "unknown", "detail": "", "active": False,
               "task": "", "lane": "", "pane_state": "unknown", "codename": None, "job_count": None,
               "activity_status": "disabled", "state_source": "pane", "state_reason": ""}
        home = [{"group": "work", "session": "work", "unavailable": False, "panes": [row]}]
        agent = dict(row, agent="claude")
        for name, page in (("sidebar", lambda r: views.render_sidebar([r], focus_url="/t/focus")),
                           ("home", lambda r: views.render_home([dict(home[0], panes=[r])], focus_url="/t/focus")),
                           ("board", lambda r: views.render_board([r], focus_url="/t/focus"))):
            with self.subTest(view=name):
                self.assertRegex(page(row), r'class="badge">\[?[Ss]hell\]?<')
                self.assertRegex(page(agent), r'class="badge">\[?[Uu]nknown\]?<')


if __name__ == "__main__":
    unittest.main()


def _kovan_has_review_json() -> bool:
    from tests.test_core_link import installed_kovan
    kovan = installed_kovan()
    if kovan is None:
        return False
    out = subprocess.run([str(kovan), "review", "--help"], capture_output=True, text=True, timeout=10, check=False)
    return "--json" in out.stdout + out.stderr


@unittest.skipUnless(_kovan_has_review_json(), "NOT RUN: no installed kovan with `review --json` (KOVAN J4) on PATH")
class ReviewLive(unittest.TestCase):
    """`kovan review` as the Review view: the installed kovan in a private Git repository, through the real
    ReviewSource and the loopback ViewServer. The view never changes the repository."""

    def setUp(self):
        from tests.test_core_link import installed_kovan, private_dir
        self.kovan = installed_kovan()
        self.dir = private_dir("krv-")
        self.repo = self.dir / "repo"
        self.env = {"PATH": "/usr/bin:/bin", "HOME": str(self.dir), "GIT_CONFIG_GLOBAL": "/dev/null",
                    "GIT_CONFIG_NOSYSTEM": "1"}
        self.git("init", "-q", str(self.repo), cwd=self.dir)
        for key, value in (("user.name", "operator"), ("user.email", "operator@example.invalid")):
            self.git("config", key, value)
        (self.repo / "guide.md").write_text("Guide\nStep one\n")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "base")

    def git(self, *args, cwd=None):
        subprocess.run(["git", *args], cwd=cwd or self.repo, env=self.env, capture_output=True, timeout=30,
                       check=True)

    def body(self, query=""):
        from urllib.request import urlopen

        from kovan_iterm2.server import ReviewSource, ViewServer
        server = ViewServer(lambda name: [], lambda pane: True,
                            review_source=ReviewSource(str(self.kovan), str(self.repo)), port=0)
        self.addCleanup(server.stop)
        server.start()
        with urlopen(server.url("review") + query, timeout=20) as response:
            return response.status, response.read().decode("utf-8")

    def test_verb_review_l507(self):
        (self.repo / "guide.md").write_text("Guide\nStep 1 <done> & checked\n")
        status, body = self.body()
        self.assertEqual(status, 200)
        self.assertIn('<h2 data-file="0">guide.md (modified)</h2>', body)
        self.assertIn("-Step one", body)
        self.assertIn("+Step 1 &lt;done&gt; &amp; checked", body)
        self.assertEqual((self.repo / "guide.md").read_text(), "Guide\nStep 1 <done> & checked\n")   # untouched

    def test_review_of_a_clean_tree_says_no_changes(self):
        status, body = self.body()
        self.assertEqual(status, 200)
        self.assertIn("No changes.", body)

    def test_review_needs_an_absolute_existing_directory(self):
        from kovan_iterm2.server import ReviewSource
        for bad in ("repo", str(self.dir / "missing")):
            with self.subTest(directory=bad), self.assertRaises(ValueError):
                ReviewSource(str(self.kovan), bad)

    def test_a_server_without_review_answers_404(self):
        from urllib.error import HTTPError
        from urllib.request import urlopen

        from kovan_iterm2.server import ViewServer
        server = ViewServer(lambda name: [], lambda pane: True, port=0)
        self.addCleanup(server.stop)
        server.start()
        with self.assertRaises(HTTPError) as caught:
            urlopen(server.url("review"), timeout=10)
        self.assertEqual(caught.exception.code, 404)
        caught.exception.close()


# ---------------------------------------------------------------------------------------------------------------
# Planned CLI rows: the verbs stay KOVAN's CLI; the views show their effect. Every test drives the installed KOVAN
# against a private server (own HOME, TMUX_TMPDIR and -S socket) and renders what KOVAN prints. No stand-ins.
_KOVAN = installed_kovan()


@unittest.skipUnless(_KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class LiveVerbs(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("kvv-")
        self.socket = str(self.dir / "s")
        self.core = str(_cl.checked_core(_KOVAN))
        self.env = {"PATH": f"{_KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(self.run_core, "-S", self.socket, "kill-server")
        self.kovan_ok("start", "--detach", "t1", scoped=False)
        for _ in range(2):
            self.run_core("-S", self.socket, "split-window", "-t", "t1")
        self.panes = [pane.id for pane in parse_list(self.kovan_ok("list"))]
        self.assertEqual(len(self.panes), 3)

    def run_core(self, *args):
        return subprocess.run([self.core, *args], env=self.env, capture_output=True, text=True, timeout=10,
                              check=False)

    def kovan(self, *args, scoped=True):
        route = ["-S", self.socket] + (["-t", "t1"] if scoped else [])
        return subprocess.run([str(_KOVAN), *route, *args], env=self.env, capture_output=True, text=True, timeout=60,
                              check=False)

    def kovan_ok(self, *args, scoped=True):
        out = self.kovan(*args, scoped=scoped)
        self.assertEqual(out.returncode, 0, f"kovan {' '.join(args)}: {out.stderr}")
        return out.stdout

    def board(self):
        return Document(views.render_board(self.kovan_ok("list"), focus_url=_FOCUS))

    def lane_titles(self, document, lane):
        return [(form["fields"]["pane-id"], form["fields"]["title"]) for form in document.lanes[lane]]

    def handoff(self, title="Write the CLI reference"):
        source, target = self.panes[0], self.panes[1]
        self.kovan_ok("task", source, title)
        record = json.loads(self.kovan_ok("handoff", source, target, "--note", "Check flags", "--stage", "verify",
                                          "--json"))
        return record["id"], source, target

    def inbox(self):
        return Document(views.render_inbox(self.kovan_ok("inbox", "--json")))

    def test_verb_board_l232(self):
        # The Board view takes its lanes from KOVAN's own list: a pinned lane wins, else the state's lane.
        self.kovan_ok("task", self.panes[0], "Draft")
        self.kovan_ok("task", self.panes[1], "Ship")
        self.kovan_ok("lane", self.panes[1], "done")
        document = self.board()
        self.assertEqual(list(document.lanes), ["todo", "doing", "review", "done"])
        self.assertIn((self.panes[1], "Ship"), self.lane_titles(document, "done"))
        self.assertNotIn((self.panes[1], "Ship"), self.lane_titles(document, "todo"))

    def test_verb_task_l242(self):
        self.kovan_ok("task", self.panes[0], "Write the CLI reference")
        titles = [title for lane in ("todo", "doing", "review", "done") for _, title in self.lane_titles(self.board(), lane)]
        self.assertIn("Write the CLI reference", titles)
        self.kovan_ok("task", "--clear", self.panes[0])
        titles = [title for lane in ("todo", "doing", "review", "done") for _, title in self.lane_titles(self.board(), lane)]
        self.assertNotIn("Write the CLI reference", titles)

    def test_verb_lane_l253(self):
        self.kovan_ok("task", self.panes[0], "Check flags")
        self.kovan_ok("lane", self.panes[0], "review")
        self.assertIn((self.panes[0], "Check flags"), self.lane_titles(self.board(), "review"))
        self.kovan_ok("lane", self.panes[0], "auto")
        self.assertNotIn((self.panes[0], "Check flags"), self.lane_titles(self.board(), "review"))

    def test_verb_handoff_l344(self):
        record, _source, _target = self.handoff()
        document = self.inbox()
        handoffs = [r for r in document.records if r["attrs"].get("data-kind") == "handoff"]
        self.assertEqual(len(handoffs), 1)
        text = " ".join(handoffs[0]["text"])
        self.assertIn("Write the CLI reference", text)
        self.assertIn(record, text)
        self.assertNotIn("Check flags", text)                  # notes never reach a view

    def test_verb_accept_l359(self):
        record, _, target = self.handoff()
        self.kovan_ok("accept", record)
        self.assertEqual([r for r in self.inbox().records if r["attrs"].get("data-kind") == "handoff"], [])
        titles = {pane: title for lane in ("todo", "doing", "review", "done")
                  for pane, title in self.lane_titles(self.board(), lane)}
        self.assertEqual(titles.get(target), "Write the CLI reference")

    def test_verb_cancel_l369(self):
        record, _, target = self.handoff()
        self.kovan_ok("cancel", record)
        self.assertEqual([r for r in self.inbox().records if r["attrs"].get("data-kind") == "handoff"], [])
        titles = {pane: title for lane in ("todo", "doing", "review", "done")
                  for pane, title in self.lane_titles(self.board(), lane)}
        self.assertNotEqual(titles.get(target), "Write the CLI reference")   # no pane changed: name fallback stays

    def test_verb_restore_l379(self):
        record, _, _ = self.handoff()
        self.kovan_ok("accept", record)
        child = json.loads(self.kovan_ok("restore", record, self.panes[2], "--json"))
        self.assertEqual(child["parent"], record)
        titles = {pane: title for lane in ("todo", "doing", "review", "done")
                  for pane, title in self.lane_titles(self.board(), lane)}
        self.assertEqual(titles.get(self.panes[2]), "Write the CLI reference")

    def test_verb_history_l395(self):
        record, _, _ = self.handoff()
        self.kovan_ok("accept", record)
        self.run_core("-S", self.socket, "kill-server")
        out = self.kovan("history", "--json", scoped=False)      # the journal needs no tmux server
        self.assertEqual(out.returncode, 0, out.stderr)
        document = Document(views.render_flow(out.stdout))
        texts = [" ".join(r["text"]) for r in document.records]
        self.assertTrue(any(record in text for text in texts), texts)
        self.assertFalse(any("Check flags" in text for text in texts))

    def report_in(self, pane, state):
        # `kovan report` runs inside the pane (docs/cli.md); this types only into this test's private pane.
        self.run_core("-S", self.socket, "send-keys", "-t", pane, f"kovan report codex {state}", "Enter")

    def wait_state(self, pane, state):
        import time
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if {p.id: p.state for p in parse_list(self.kovan_ok("list"))}.get(pane) == state:
                return
            time.sleep(0.1)
        self.fail(f"{pane} never reported {state}")

    def active(self):
        return next(p.id for p in parse_list(self.kovan_ok("list")) if p.active)

    def test_verb_next_l183(self):
        # The sidebar's "Next" control targets exactly the pane `kovan next` focuses.
        self.report_in(self.panes[1], "done")
        self.report_in(self.panes[2], "blocked")
        self.wait_state(self.panes[1], "done")
        self.wait_state(self.panes[2], "blocked")
        self.run_core("-S", self.socket, "select-pane", "-t", self.panes[0])
        before = self.kovan_ok("list")
        expected = views.next_attention(before)
        self.assertEqual(expected, self.panes[2])                      # blocked wins over done
        html = views.render_sidebar(before, focus_url=_FOCUS, navigation={})
        row = re.search(r'<button id="next" type="submit" form="(pane-[0-9]+)">', html).group(1)
        self.assertRegex(html, rf'<form id="{row}" [^>]*><input type="hidden" name="pane" value="{expected}">')
        self.kovan_ok("next")
        self.assertEqual(self.active(), expected)
        # From the blocked pane itself: no other blocked pane, so the done one, wrapping past the end of the list.
        again = views.next_attention(self.kovan_ok("list"))
        self.assertEqual(again, self.panes[1])
        self.kovan_ok("next")
        self.assertEqual(self.active(), again)

    def test_verb_next_with_nothing_to_do_l183(self):
        listing = self.kovan_ok("list")
        self.assertIsNone(views.next_attention(listing))
        self.assertIn("No other pane needs attention.", self.kovan_ok("next"))
        self.assertNotIn('id="next"', views.render_sidebar(listing, focus_url=_FOCUS, navigation={}))

    def test_verb_next_counts_from_the_active_pane_l183(self):
        # Blocked panes before AND after the active one: `kovan next` takes the one after it, not the first.
        first, middle, last = self.panes
        self.report_in(first, "blocked")
        self.report_in(last, "blocked")
        self.wait_state(first, "blocked")
        self.wait_state(last, "blocked")
        self.run_core("-S", self.socket, "select-pane", "-t", middle)
        expected = views.next_attention(self.kovan_ok("list"))
        self.assertEqual(expected, last)
        self.kovan_ok("next")
        self.assertEqual(self.active(), expected)
        expected = views.next_attention(self.kovan_ok("list"))     # from the last pane it wraps to the first
        self.assertEqual(expected, first)
        self.kovan_ok("next")
        self.assertEqual(self.active(), expected)
