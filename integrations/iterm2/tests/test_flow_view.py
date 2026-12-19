"""Read-only Flow views of status, tick, show and mail CLI results."""

import unittest

from kovan_iterm2.server import _render
from tests.test_keys import fixture


class FlowView(unittest.TestCase):
    def check_view(self, name, *words):
        data = {"report": fixture("tick" if name == "tick" else "status")}
        if name in ("mail", "muted"):
            data["mail"] = fixture(name)
        elif name in ("guide", "again"):
            data["thread"] = fixture(name)
        html = _render("flow", data, "/token/focus", "")
        for word in words:
            self.assertIn(word, html)
        self.assertNotIn("<script", html)
        self.assertNotIn("method=\"post\"", html)
        self.assertIn("Content-Security-Policy", html)

    def test_action_enroll_name_skill_pane_l482(self):
        self.check_view("tick", "editor", "review", "%0", "Enabled")

    def test_action_pause_name_l483(self):
        self.check_view("status", "Paused", "editor")

    def test_action_submit_id_origin_skill_title_l484(self):
        self.check_view("status", "Read notes", "waiting", "author")

    def test_action_status_l485(self):
        self.check_view("status", "studio", "Workers", "Tasks", "editor", "guide")
        self.assertIn("No handoffs", _render("flow", fixture("history"), "/token/focus", ""))

    def test_action_tick_l486(self):
        self.check_view("tick", "recorded", "Attempt 1", "Unread 1")

    def test_action_show_id_l487(self):
        self.check_view("guide", "Which section?", "All sections", "Back to tasks")

    def test_action_mail_name_l488(self):
        self.check_view("mail", "Unread 7", "seen", "decline")

    def test_action_read_id_name_seq_l489(self):
        self.check_view("guide", "editor read through 2")

    def test_action_quiet_name_from_to_l490(self):
        self.skipTest("Mail reports current quiet state only. Configured start and end are absent from read-only JSON.")

    def test_action_seen_l491(self):
        self.check_view("guide", "seen", "accepted", "started", "verified")

    def test_action_ask_l492(self):
        self.check_view("guide", "question", "Which section?", "answer", "All sections")

    def test_action_result_id_worker_attempt_status_summary__l493(self):
        self.check_view("guide", "failed", "Missing page", "Section two")

    def test_action_retry_id_origin_attempt_new_id_l494(self):
        self.check_view("again", "Previous: guide", "Attempt 2", "declined")

    def test_action_jump_name_l495(self):
        self.skipTest("Flow jump needs a verified native worker binding. A status pane ID alone is insufficient.")

    def test_action_desk_l496(self):
        self.skipTest("Workers, tasks and thread are visible. Native Escape and quit cannot be bound by HTML.")

    def test_action_watch_name_seconds_l497(self):
        self.skipTest("watch and serve are active schedulers. No read-only Toolbelt notification stream.")

    def test_lost_response_l44(self):
        self.check_view("guide", "guide", "Attempt 1", "verified", "Missing page")

    def test_read_a_notification_l45(self):
        self.check_view("mail", "guide", "seen", "editor", "Sequence 3")

    def test_quiet_hours_l46(self):
        self.check_view("mail", "Quiet now: no", "Unread 7")
        self.check_view("muted", "Quiet now: yes", "Unread 0")

    def test_no_progress_l47(self):
        before = _render("flow", {"report": fixture("overdue")}, "/token/focus", "")
        self.assertIn("Overdue", before)
        data = {"report": fixture("stall"), "thread": fixture("stalled-thread")}
        after = _render("flow", data, "/token/focus", "")
        self.assertIn("uncertain", after)
        self.assertIn("stalled", after)
        self.assertIn("No current heartbeat", after)
        self.assertNotIn("Overdue", after)

    def test_stop_l48(self):
        self.check_view("status", "editor", "Paused", "waiting")

    def test_decline_or_cancel_l49(self):
        self.check_view("status", "declined", "cancelled")

    def test_try_again_l50(self):
        self.check_view("again", "Previous: guide", "again", "Attempt 2")

    def test_report_failure_l51(self):
        self.check_view("guide", "failed", "Missing page", "Section two")
