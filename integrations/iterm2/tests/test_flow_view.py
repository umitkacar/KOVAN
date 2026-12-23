"""Read-only Flow views of status, tick, show and mail CLI results."""

import subprocess
import unittest

from kovan_iterm2 import core_link as _cl
from kovan_iterm2.server import KovanSource, _render
from tests.test_core_link import installed_kovan, private_dir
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
        # KOVAN J5: mail carries the configured window; the Flow view shows it next to "Quiet now".
        base = {"report": fixture("status")}
        for window, text in (([22, 7], "Quiet hours: 22:00–07:00 UTC (overnight)"), ([9, 17], "09:00–17:00 UTC"),
                             (None, "Quiet hours: none")):
            mail = {"unread": 0, "quiet": False, "quiet_window": window, "items": []}
            with self.subTest(window=window):
                self.assertIn(text, _render("flow", dict(base, mail=mail), "/token/focus", ""))
        for bad in ([22], [24, 1], [True, 7], "22-7", [1.0, 2]):
            mail = {"unread": 0, "quiet": False, "quiet_window": bad, "items": []}
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "quiet_window"):
                _render("flow", dict(base, mail=mail), "/token/focus", "")
        older = {"unread": 0, "quiet": True, "items": []}                 # an older KOVAN prints no window
        self.assertNotIn("Quiet hours", _render("flow", dict(base, mail=older), "/token/focus", ""))

    def test_action_seen_l491(self):
        self.check_view("guide", "seen", "accepted", "started", "verified")

    def test_action_ask_l492(self):
        self.check_view("guide", "question", "Which section?", "answer", "All sections")

    def test_action_result_id_worker_attempt_status_summary__l493(self):
        self.check_view("guide", "failed", "Missing page", "Section two")

    def thread_page(self, name):
        html = _render("flow", {"report": fixture("status"), "thread": fixture(name)}, "/token/focus", "")
        self.assertNotIn("<script", html)
        self.assertIn("Content-Security-Policy", html)
        return html

    def test_action_result_id_worker_attempt_status_summary__l576(self):
        # Real kovan (main) output: result ... ok ... --subject v1.2, then verify --subject v1.2 by a third pane.
        html = self.thread_page("subject-thread")
        self.assertIn("Version: v1.2 · Review: names this version", html)
        self.assertIn("Section two fixed", html)
        self.assertIn("Evidence: commit abc123", html)
        self.assertIn("subject", html, "the subject event is listed in the thread")
        # Without --subject: the review says so, the failed result stays visible.
        html = self.thread_page("nosubject-thread")
        self.assertIn("Version: not named · Review: no version given", html)
        self.assertIn("Links broken", html)
        # An older KOVAN sends neither field: no line, nothing invented.
        self.assertNotIn("Version:", self.thread_page("guide"))

    def test_offer_not_accepted_l72(self):
        # Real kovan (main) output after an offer stayed unaccepted for five minutes: the next tick sent one
        # `unopened` event to the origin; the job stays `recorded` (docs/flow.md, Offer not accepted).
        data = {"report": fixture("status"), "mail": fixture("unopened-mail")}
        html = _render("flow", data, "/token/focus", "")
        self.assertIn("unopened · system → author", html)
        self.assertIn("Offer to editor was still unaccepted after 310 seconds at the last check.", html)
        self.assertIn("Unread 1", html)
        thread = self.thread_page("unopened-thread")
        self.assertIn("Thread · offer", thread)
        self.assertIn("unopened · system → author", thread)
        self.assertIn("Version: not named · Review: not reviewed yet", thread, "a waiting offer: nothing reviewed")
        self.assertEqual(fixture("unopened-thread")["state"], "recorded", "the offer is not changed by the reminder")

    def test_subject_line_refuses_wrong_types(self):
        from kovan_iterm2.views import _subject_line
        with self.assertRaises(ValueError):
            _subject_line({"subject": 3, "review": "subject"})
        with self.assertRaises(ValueError):
            _subject_line({"subject": "v1", "review": ["subject"]})
        self.assertEqual(_subject_line({"subject": "<b>v2</b>", "review": "later-word"}),
                         "<p>Version: &lt;b&gt;v2&lt;/b&gt; · Review: later-word</p>")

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

_KOVAN = installed_kovan()


@unittest.skipUnless(_KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class FlowQuietLive(unittest.TestCase):
    """`kovan flow PROJECT quiet NAME FROM TO` on a private server, read back through the real KovanSource.flow."""

    def setUp(self):
        self.dir = private_dir("kfq-")
        self.socket = str(self.dir / "s")
        self.env = {"PATH": f"{_KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "XDG_STATE_HOME": str(self.dir / "state"),
                    "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        core = str(_cl.checked_core(_KOVAN))
        self.addCleanup(subprocess.run, [core, "-S", self.socket, "kill-server"], env=self.env, capture_output=True,
                        check=False)
        subprocess.run([str(_KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env,
                       capture_output=True, timeout=30, check=True)
        self.flow("enroll", "alpha", "build", "%0")

    def flow(self, *args):
        out = subprocess.run([str(_KOVAN), "-S", self.socket, "flow", "guide", *args], env=self.env,
                             capture_output=True, text=True, timeout=30, check=False)
        self.assertEqual(out.returncode, 0, out.stderr)
        return out.stdout

    def page(self):
        import os
        saved = {k: os.environ.get(k) for k in ("HOME", "TMUX_TMPDIR", "XDG_STATE_HOME")}
        os.environ.update({k: self.env[k] for k in saved})
        try:
            snapshot = KovanSource([str(_KOVAN), "-S", self.socket], None).flow("guide", "alpha", "")
        finally:
            for k, v in saved.items():
                os.environ.pop(k, None) if v is None else os.environ.__setitem__(k, v)
        return snapshot, _render("flow", snapshot, "/token/focus", "")

    def test_the_configured_window_reaches_the_flow_view(self):
        snapshot, html = self.page()
        if "quiet_window" not in snapshot["mail"]:
            self.skipTest("NOT RUN: this kovan predates mail quiet_window (KOVAN J5)")
        self.assertIn("Quiet hours: none", html)
        self.flow("quiet", "alpha", "22", "7")
        snapshot, html = self.page()
        self.assertEqual(snapshot["mail"]["quiet_window"], [22, 7])
        self.assertIn("Quiet hours: 22:00–07:00 UTC (overnight)", html)
        self.flow("quiet", "alpha", "0", "0")                             # 0 0 clears
        self.assertIn("Quiet hours: none", self.page()[1])
