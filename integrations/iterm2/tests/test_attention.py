import json
import unittest
from pathlib import Path

from kovan_iterm2.attention import NotificationPolicy, parse_inbox

FIXTURES = Path(__file__).parent / "fixtures" / "attention"


def capture(name):
    return (FIXTURES / (name + ".json")).read_bytes()


class AttentionTests(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(capture("attention"))
        self.full = parse_inbox(capture("attention"))
        self.empty = parse_inbox(capture("empty"))
        self.pane, self.request = self.full.items

    def test_captured_report(self):
        self.assertEqual(self.full.captured_ms, self.raw["captured_ms"])
        self.assertEqual(self.full.scope, "session")
        self.assertEqual((self.full.sessions[0].id, self.full.sessions[0].name), ("$0", "demo"))
        self.assertEqual(
            (self.pane.state, self.pane.name, self.pane.active), ("blocked", "Design", True)
        )
        self.assertEqual(
            (self.request.state, self.request.source, self.request.target), ("pending", "%0", "%1")
        )
        self.assertEqual(self.request.age_ms, self.raw["items"][1]["age_ms"])
        self.assertFalse(self.request.needs_review)
        self.assertEqual(
            (self.empty.items, self.empty.working, self.empty.idle, self.empty.unknown),
            ((), 0, 0, 2),
        )

    def test_priority_session_numeric_id_and_forward_compatibility(self):
        pane, request = self.raw["items"]
        rows = [
            dict(pane, id="%2"),
            dict(pane, id="%10"),
            dict(pane, session="z"),
            dict(pane, state="down", id="%3"),
            request,
            dict(pane, state="done", id="%4"),
        ]
        report = dict(
            self.raw,
            items=rows,
            scope="all",
            extra=True,
            sessions=self.raw["sessions"] + [{"id": "$1", "name": "z"}],
        )
        self.assertEqual(
            [i.id for i in parse_inbox(json.dumps(report)).items], [r["id"] for r in rows]
        )
        for pos in range(len(rows) - 1):
            swapped = rows.copy()
            swapped[pos : pos + 2] = reversed(swapped[pos : pos + 2])
            with self.subTest(pos=pos), self.assertRaises(ValueError):
                parse_inbox(dict(report, items=swapped))

    def test_handoff_variants(self):
        for state in ("expired", "orphaned"):
            row = dict(
                self.raw["items"][1],
                state=state,
                needs_review=True,
                reason="session gone",
                **{"from": "remote/%7"},
            )
            item = parse_inbox(dict(self.raw, items=[row])).items[0]
            self.assertEqual(
                (item.state, item.source, item.reason), (state, "remote/%7", "session gone")
            )

    def test_every_state_of_the_contract_is_read_and_a_new_one_hides_nothing(self):
        """docs/json-api.md, Inbox: one state that was not known here used to end every notification."""
        pane, request = self.raw["items"]
        for extra, announced in (
            (dict(pane, id="%9", state="turn failed"), True),
            (dict(pane, id="%9", state="unsent input"), False),      # the person is typing
            (dict(request, id="h9", state="assigning", needs_review=True), True),
            (dict(pane, id="%9", state="state of a later KOVAN"), False),
            (dict(pane, id="%9", kind="kind of a later KOVAN"), False),
        ):
            with self.subTest(state=extra["state"], kind=extra["kind"]):
                inbox = parse_inbox(dict(self.raw, items=[pane, extra]))
                told = NotificationPolicy().update(inbox, now=0).notifications
                self.assertEqual([i.id for i in told], [pane["id"]] + ([extra["id"]] if announced else []))

    def test_invalid_data(self):
        pane = self.raw["items"][0]
        for change in (
            {"working": True},
            {"idle": -1},
            {"complete": 1},
            {"items": [pane, pane]},
            {"items": [dict(pane, state="pending")]},
            {"items": [dict(pane, active=1)]},
            {"sessions": [{}]},
            {"items": [dict(pane, id="%invalid")]},
            {"errors": ["lost"]},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                parse_inbox(dict(self.raw, **change))

    def test_dedupe_metadata_changes_and_reentry(self):
        policy = NotificationPolicy()
        self.assertEqual(policy.update(self.full, now=0).notifications, self.full.items)
        self.raw["items"][1]["age_ms"] += 1000
        self.assertFalse(policy.update(parse_inbox(self.raw), now=1).notifications)
        policy.update(self.empty, now=2)
        self.assertEqual(policy.update(self.full, now=3).notifications, self.full.items)

    def test_state_change_and_return(self):
        policy = NotificationPolicy()
        policy.update(self.full, now=0)
        self.raw["items"][0]["state"] = "down"
        changed = parse_inbox(self.raw)
        self.assertEqual(policy.update(changed, now=1).notifications, changed.items[:1])
        self.assertEqual(policy.update(self.full, now=2).notifications, (self.pane,))

    def test_quiet_period_defers_in_order(self):
        policy = NotificationPolicy(5)
        self.assertEqual(policy.update(self.full, now=0).notifications, (self.pane,))
        self.assertFalse(policy.update(self.full, now=4.99).notifications)
        self.assertEqual(policy.update(self.full, now=5).notifications, (self.request,))
        self.assertFalse(policy.update(self.full, now=10).notifications)

    def test_removed_during_quiet_period(self):
        policy = NotificationPolicy(5)
        policy.update(self.full, now=0)
        policy.update(self.empty, now=1)
        self.assertFalse(policy.update(self.full, now=2).notifications)
        self.assertFalse(policy.update(self.empty, now=5).notifications)
        self.assertEqual(policy.update(self.full, now=6).notifications, (self.pane,))

    def test_incomplete_cannot_notify_or_reset_history(self):
        policy = NotificationPolicy(5)
        partial = parse_inbox(dict(self.raw, complete=False, errors=["read failed"]))
        self.assertEqual(partial.errors, ("read failed",))
        result = policy.update(partial, now=0)
        self.assertTrue(result.error)
        self.assertFalse(result.notifications)
        self.assertEqual(policy.update(self.full, now=1).notifications, (self.pane,))
        missing = parse_inbox(dict(self.raw, complete=False, items=[]))
        self.assertTrue(policy.update(missing, now=6).error)
        self.assertEqual(policy.update(self.full, now=6).notifications, (self.request,))

    def test_bad_interval(self):
        for interval in (-1, float("inf"), float("nan")):
            with self.assertRaises(ValueError):
                NotificationPolicy(interval)
