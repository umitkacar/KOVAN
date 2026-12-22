"""Status bar text for one pane, built from KOVAN list fields only (docs/cli.md:591-616)."""

import unittest
from dataclasses import replace
from pathlib import Path

from kovan_iterm2 import statusbar
from kovan_iterm2.state import parse_list

FIXTURES = Path(__file__).with_name("fixtures")
AGENT = parse_list((FIXTURES / "list-before.json").read_bytes())[2]  # %2, codex, working
SHELL = parse_list((FIXTURES / "list-before.json").read_bytes())[0]  # %0, bash, no agent


def pane(**changes):
    return replace(AGENT, **changes)


class Rail(unittest.TestCase):
    def test_in_the_rail_l613(self):
        # N JOB / N JOBS, N◆ when narrow
        self.assertEqual(statusbar.text(pane(job_count=1)), "Working · 1 JOB")
        self.assertEqual(statusbar.text(pane(job_count=3)), "Working · 3 JOBS")
        self.assertEqual(statusbar.text(pane(job_count=3), narrow=True), "Working 3◆")
        # ◇ before the label: a recognized agent whose window is missing from a valid feed
        self.assertTrue(statusbar.text(pane(activity_status="unmapped")).startswith("◇ "))
        # ? before the label: the feed is unavailable
        self.assertTrue(statusbar.text(pane(activity_status="unavailable")).startswith("? "))
        # ? after the label: an idle title without a confirmed empty composer
        idle_title = pane(state="unknown", state_reason="idle_title_without_empty_composer")
        self.assertEqual(statusbar.text(idle_title), "Unknown?")

    def test_markers_need_a_recognized_agent(self):
        self.assertEqual(statusbar.text(replace(SHELL, activity_status="unmapped")), "Shell")
        self.assertEqual(statusbar.text(replace(SHELL, activity_status="unavailable")), "Shell")

    def test_no_jobs_shows_no_job_badge(self):
        self.assertEqual(statusbar.text(pane(job_count=0)), "Working")
        self.assertEqual(statusbar.text(pane(job_count=None)), "Working")


class Feed(unittest.TestCase):
    def test_the_activity_feed_l593(self):
        # a fresh observation names its time and count; no feed says so; null is not zero
        fresh = pane(activity_status="fresh", job_count=2, activity_observed_at=1_700_000_000)
        self.assertIn("2 jobs", statusbar.explain(fresh))
        self.assertIn("fresh", statusbar.explain(fresh))
        self.assertIn("feed off", statusbar.explain(pane(activity_status="disabled")))
        missing = statusbar.explain(pane(activity_status="fresh", job_count=None))
        zero = statusbar.explain(pane(activity_status="fresh", job_count=0))
        self.assertIn("no count", missing)
        self.assertIn("0 jobs", zero)
        self.assertNotEqual(missing, zero)

    def test_an_out_of_range_observation_time_does_not_break_the_line(self):
        line = statusbar.explain(pane(activity_status="fresh", job_count=1, activity_observed_at=10**18))
        self.assertIn("t=1000000000000000000", line)

    def test_unavailable_and_unmapped_are_explained(self):
        self.assertIn("feed unavailable", statusbar.explain(pane(activity_status="unavailable")))
        self.assertIn("window missing from the feed", statusbar.explain(pane(activity_status="unmapped")))


    def test_an_unknown_feed_status_is_shown_plain(self):
        # A status this client does not map (a newer KOVAN) is shown as text, with control characters removed.
        line = statusbar.explain(pane(activity_status="\u202epaused\x07\x1b\u2066"))
        self.assertTrue(line.endswith("paused"), repr(line))
        self.assertNotRegex(line, "[\x00-\x1f\x7f\u200e\u200f\u202a-\u202e\u2066-\u2069]")


class Report(unittest.TestCase):
    def test_a_report_is_the_last_report_with_its_time_agent_and_state(self):
        line = statusbar.explain(pane(report="1797741937000/codex/blocked"))
        self.assertIn("last report 04:45:37Z codex blocked", line)       # an old fixture time: also "(expired)"

    def test_a_report_older_than_its_30_second_effect_is_marked_expired(self):
        import time
        now = int(time.time() * 1000)
        fresh = statusbar.explain(pane(report=f"{now - 5_000}/codex/blocked"))
        old = statusbar.explain(pane(report=f"{now - 31_000}/codex/blocked"))
        self.assertRegex(fresh, r"last report [0-9:]{8}Z codex blocked(?! \(expired\))")
        self.assertRegex(old, r"last report [0-9:]{8}Z codex blocked \(expired\)")
        edge = statusbar._report("1000/codex/idle", now_ms=1000 + statusbar.REPORT_EFFECT_MS)
        self.assertFalse(edge.endswith("(expired)"))                      # exactly 30 s is still the effect window

    def test_malformed_numeric_report_is_shown_as_plain_text(self):
        for stamp in ("²", "١٢٣"):
            with self.subTest(length=len(stamp)):
                raw = f"{stamp}/codex/idle"
                self.assertIn(f"last report {raw}", statusbar.explain(pane(report=raw)))

    def test_long_numeric_report_still_renders(self):
        # Python's integer digit limit is configurable. Both the plain fallback
        # and the out-of-range timestamp rendering must keep the supplied digits.
        stamp = "9" * 5000
        self.assertIn(stamp, statusbar.explain(pane(report=f"{stamp}/codex/idle")))

    def test_no_report_adds_nothing_and_an_odd_one_is_plain(self):
        self.assertNotIn("last report", statusbar.explain(pane(report=None)))
        self.assertIn("last report 99999999999999999999 x", statusbar.explain(pane(report="99999999999999999999 x")))
        odd = statusbar.explain(pane(report="\u202ehello\x07/a"))
        self.assertIn("last report hello/a", odd)
        self.assertIn("t=", statusbar.explain(pane(report=f"{10**30}/codex/idle")))


class Combined(unittest.TestCase):
    def test_combined_state_l605(self):
        # state is the combined state; pane_state, source and reason say why
        p = pane(state="working", pane_state="idle", state_source="background",
                 state_reason="active_background_jobs", activity_status="fresh", job_count=1)
        line = statusbar.explain(p)
        self.assertTrue(statusbar.text(p).startswith("Working"))
        self.assertIn("screen idle", line)
        self.assertIn("background", line)
        self.assertIn("active_background_jobs", line)

    def test_screen_state_is_omitted_when_equal(self):
        line = statusbar.explain(pane(state="idle", pane_state="idle", state_source="pane", state_reason="ready"))
        self.assertNotIn("screen", line)

    def test_reason_text_is_plain(self):
        line = statusbar.explain(pane(state_reason="a\nb\x1b[31m"))
        self.assertNotIn("\n", line)
        self.assertNotIn("\x1b", line)


if __name__ == "__main__":
    unittest.main()
