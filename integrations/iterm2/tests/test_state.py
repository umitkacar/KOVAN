"""Contract tests for snapshots from a private KOVAN 0.9.0-alpha.3 server."""

import json
import unittest
from dataclasses import replace
from pathlib import Path

from kovan_iterm2.state import Event, Pane, SnapshotError, STYLES, diff, parse_list


FIXTURES = Path(__file__).parent / "fixtures"
BEFORE = (FIXTURES / "list-before.json").read_bytes()
AFTER = (FIXTURES / "list-after.json").read_bytes()


class StateTests(unittest.TestCase):
    def test_parse_list(self):
        panes = parse_list(BEFORE)
        self.assertEqual(panes, parse_list(BEFORE.decode()))
        self.assertEqual(len(panes), 5)
        self.assertTrue(all(isinstance(p, Pane) for p in panes))
        self.assertTrue(panes[0].active)
        self.assertIsNone(panes[0].agent)
        self.assertTrue(panes[1].name.startswith("cat "))
        self.assertEqual(panes[2].codename, "editor")
        for pane, raw in zip(panes, json.loads(BEFORE), strict=True):
            for field, value in raw.items():
                self.assertEqual(getattr(pane, field), value)
        self.assertEqual(parse_list(AFTER)[1].detail, "pane process exited")

    def test_styles(self):
        observed = {p.state: (p.badge, p.color) for p in parse_list(BEFORE) + parse_list(AFTER)}
        self.assertEqual(observed, {
            "working": ("Working", (37, 99, 235)),
            "blocked": ("Blocked", (217, 119, 6)),
            "idle": ("Idle", (13, 148, 136)),
            "done": ("Done", (22, 163, 74)),
            "down": ("Down", (220, 38, 38)),
            "unknown": ("Unknown", (100, 116, 139)),
        })
        self.assertEqual(set(STYLES), set(observed))

    def test_diff(self):
        self.assertEqual(diff(parse_list(BEFORE), parse_list(AFTER)), (
            Event("vanished", "%4", "unknown", None),
            Event("state_changed", "%1", "unknown", "down"),
            Event("went_down", "%1", "unknown", "down"),
            Event("state_changed", "%2", "working", "blocked"),
            Event("became_blocked", "%2", "working", "blocked"),
            Event("state_changed", "%3", "idle", "done"),
            Event("became_done", "%3", "idle", "done"),
            Event("appeared", "%5", None, "unknown"),
        ))

    def test_empty_and_first_snapshot(self):
        empty = parse_list("[]")
        after = parse_list(AFTER)
        self.assertEqual(diff(empty, empty), ())
        self.assertEqual([e.kind for e in diff(empty, after)], ["appeared"] * 5)
        self.assertEqual([e.kind for e in diff(after, empty)], ["vanished"] * 5)

    def test_reordering_and_metadata_do_not_repeat_notifications(self):
        panes = parse_list(AFTER)
        self.assertEqual(diff(panes, tuple(replace(p, active=False, detail="other")
                                           for p in reversed(panes))), ())

    def test_combined_state_and_null_job_count(self):
        row = json.loads(BEFORE)[3]
        self.assertIsNone(parse_list(BEFORE)[3].job_count)
        row.update(activity_status="fresh", job_count=0, activity_observed_at=100, extra=True)
        idle = parse_list(json.dumps([row]))
        self.assertEqual(idle[0].job_count, 0)
        row.update(state="working", state_source="background", job_count=2,
                   state_reason="active_background_jobs")
        busy = parse_list(json.dumps([row]))
        self.assertEqual(busy[0].pane_state, "idle")
        self.assertEqual(busy[0].badge, "Working")
        self.assertEqual(diff(idle, busy), (Event("state_changed", "%3", "idle", "working"),))

    def test_missing_fields(self):
        for key in ("id", "state"):
            rows = json.loads(BEFORE)
            del rows[2][key]
            with self.subTest(key=key), self.assertRaisesRegex(SnapshotError, r"\[2\].*" + key):
                parse_list(json.dumps(rows))

    def test_reject_malformed_fields(self):
        for field, value in [
            *(("id", bad) for bad in ("12", "%", "%-1", "%١", "%2\n", "%1x", 1, None)),
            ("state", "ready"), ("pane_state", None), ("state", []), ("active", 1),
            ("job_count", True), ("job_count", -1), ("job_count", 1.5), ("agent", {}),
            ("activity_observed_at", False), ("detail", None),
        ]:
            row = json.loads(BEFORE)[0]
            row[field] = value
            with self.subTest(field=field, value=value), self.assertRaisesRegex(SnapshotError, field):
                parse_list(json.dumps([row]))

    def test_reject_invalid_documents(self):
        for raw in ("", "[", "{}", "null", "[null]", "[] []", b"\xff", "[NaN]"):
            with self.subTest(raw=raw), self.assertRaises(SnapshotError):
                parse_list(raw)

    def test_duplicate_identity_refused(self):
        row = json.loads(BEFORE)[0]
        with self.assertRaisesRegex(SnapshotError, "duplicate.*id"):
            parse_list(json.dumps([row, row]))
        with self.assertRaisesRegex(SnapshotError, "duplicate.*state"):
            parse_list('[{"state":"idle","state":"done"}]')

    def test_unknown_fields_are_additive(self):
        row = json.loads(BEFORE)[0]
        expected = parse_list(json.dumps([row]))
        row.pop("activity_observed_at")
        row["future_metadata"] = {"version": 3}
        self.assertEqual(parse_list(json.dumps([row])), expected)

    def test_invalid_refresh_does_not_change_previous_snapshot(self):
        good = parse_list(BEFORE)
        with self.assertRaisesRegex(SnapshotError, r"\[4\].*id"):
            rows = json.loads(AFTER)
            rows[-1]["id"] = "bad"
            parse_list(json.dumps(rows))
        self.assertEqual(good, parse_list(BEFORE))
        with self.assertRaisesRegex(SnapshotError, "duplicate pane id"):
            diff(good, good + good)

    def test_leaving_alert_states_does_not_raise_entry_alerts(self):
        events = diff(parse_list(AFTER), parse_list(BEFORE))
        self.assertEqual([e.kind for e in events],
                         ["vanished", "state_changed", "state_changed", "state_changed", "appeared"])
