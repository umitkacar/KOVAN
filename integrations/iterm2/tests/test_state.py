"""Contract tests for snapshots from a private KOVAN 0.9.0-alpha.3 server."""

import json
import re
import subprocess
import unittest
from dataclasses import replace
from pathlib import Path

from kovan_iterm2 import core_link as _cl
from kovan_iterm2 import views as _views
from kovan_iterm2.state import Event, Pane, SnapshotError, STYLES, diff, parse_list
from tests.test_core_link import installed_kovan, private_dir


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
            "blocked": ("APPROVAL", (217, 119, 6)),
            "idle": ("STANDBY", (13, 148, 136)),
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


# ---------------------------------------------------------------------------------------------------------------
# Groups file keys (docs/desk.md "Groups file"): the installed kovan reads the file; the Home view shows its groups.
_KOVAN = installed_kovan()


@unittest.skipUnless(_KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class GroupsFileLive(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("kgr-")
        self.socket = str(self.dir / "s")
        self.core = str(_cl.checked_core(_KOVAN))
        self.env = {"PATH": f"{_KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(self.core_cmd, "kill-server")
        subprocess.run([str(_KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env,
                       capture_output=True, timeout=30, check=True)
        self.core_cmd("rename-window", "-t", "studio:0", "web")
        self.core_cmd("new-window", "-t", "studio", "-n", "api")
        self.core_cmd("new-window", "-t", "studio", "-n", "docs")

    def core_cmd(self, *args):
        return subprocess.run([self.core, "-S", self.socket, *args], env=self.env, capture_output=True, text=True,
                              timeout=10, check=False)

    def home(self, toml):
        groups = self.dir / "groups.toml"
        groups.write_text(toml)
        out = subprocess.run([str(_KOVAN), "-S", self.socket, "home", "--groups", str(groups), "--json"],
                             env=self.env, capture_output=True, text=True, timeout=30, check=False)
        return out

    def headings_and_windows(self, out):
        self.assertEqual(out.returncode, 0, out.stderr)
        html = _views.render_home(out.stdout, focus_url="/token/focus", navigation={})
        sections = re.findall(r'<section class="group"><h2>([^<]*)</h2>(.*?)</section></section>', html, re.DOTALL)
        return [(name, re.findall(r'<span class="meta">([^<]*)</span>', body)) for name, body in sections]

    def test_groups_key_name_l145(self):
        # `name` is the heading, in file order.
        out = self.home('[[group]]\nname = "Frontend"\nsession = "studio"\nwindows = ["web"]\n\n'
                        '[[group]]\nname = "Backend"\nsession = "studio"\n')
        self.assertEqual([name for name, _ in self.headings_and_windows(out)], ["Frontend", "Backend"])

    def test_groups_key_session_l146(self):
        # `session` picks the panes; a group for a session that does not exist shows no heading, and the panes stay
        # under their own session's heading.
        out = self.home('[[group]]\nname = "Ghost"\nsession = "nope"\n')
        groups = self.headings_and_windows(out)
        self.assertNotIn("Ghost", [name for name, _ in groups])
        self.assertEqual([name for name, _ in groups], ["studio"])

    def test_groups_key_windows_l147(self):
        # `windows` takes exactly those windows in order; the next group without it takes the remaining panes.
        out = self.home('[[group]]\nname = "Frontend"\nsession = "studio"\nwindows = ["web"]\n\n'
                        '[[group]]\nname = "Backend"\nsession = "studio"\n')
        groups = dict(self.headings_and_windows(out))
        self.assertEqual(groups["Frontend"], ["0 web"])
        self.assertEqual(groups["Backend"], ["1 api", "2 docs"])

    def test_an_unknown_groups_key_is_refused_by_kovan(self):
        out = self.home('[[group]]\nname = "X"\nsession = "studio"\ncolour = "red"\n')
        self.assertEqual(out.returncode, 1)
        self.assertIn("expected [[group]] entries", out.stderr)


@unittest.skipUnless(_KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class ReportLive(unittest.TestCase):
    """Pane option `@kovan-report` (cli.md, KOVAN J1): `kovan report` inside a pane, read back from `list --json`."""

    def setUp(self):
        self.dir = private_dir("krp-")
        self.socket = str(self.dir / "s")
        self.core = str(_cl.checked_core(_KOVAN))
        self.env = {"PATH": f"{_KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(subprocess.run, [self.core, "-S", self.socket, "kill-server"], env=self.env,
                        capture_output=True, check=False)
        subprocess.run([str(_KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env,
                       capture_output=True, timeout=30, check=True)

    def panes(self):
        out = subprocess.run([str(_KOVAN), "-S", self.socket, "-t", "studio", "list"], env=self.env,
                             capture_output=True, timeout=30, check=True)
        return parse_list(out.stdout)

    def test_option_report_l587(self):
        import time

        from kovan_iterm2 import statusbar
        pane = self.panes()[0]
        if "report" not in json.loads(subprocess.run(
                [str(_KOVAN), "-S", self.socket, "-t", "studio", "list"], env=self.env, capture_output=True,
                timeout=30, check=True).stdout)[0]:
            self.skipTest("NOT RUN: this kovan predates the list `report` field (KOVAN J1)")
        self.assertIsNone(pane.report)
        subprocess.run([self.core, "-S", self.socket, "send-keys", "-t", pane.id, "kovan report codex blocked",
                        "Enter"], env=self.env, capture_output=True, timeout=10, check=True)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and not self.panes()[0].report:
            time.sleep(0.1)
        report = self.panes()[0].report
        self.assertRegex(report or "", r"^[0-9]{13}/codex/blocked$")
        line = statusbar.explain(self.panes()[0])
        self.assertRegex(line, r"last report [0-9]{2}:[0-9]{2}:[0-9]{2}Z codex blocked")
