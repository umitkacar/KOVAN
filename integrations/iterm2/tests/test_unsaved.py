"""The Sidebar view says when a layout is not saved: the real kovan on a private server, the real KovanSource and ViewServer."""
from __future__ import annotations

import subprocess
import time
import unittest
from urllib.request import urlopen

from kovan_iterm2 import core_link as cl
from kovan_iterm2 import views
from kovan_iterm2.server import _NOT_SAVED, KovanSource, ViewServer
from tests.test_core_link import installed_kovan, private_dir

KOVAN = installed_kovan()


class Words(unittest.TestCase):
    def test_a_row_is_taken_apart_and_a_saved_one_is_none(self):
        for line, want in (
            ("studio: NOT SAVED: no sidebar is open in it", ("studio", "no sidebar is open in it")),
            ("a b: NOT SAVED: disk full: /x, y, last change written 3 min ago", ("a b", "disk full: /x, y")),
            ("studio: saved, last change written just now", None),
            ("studio: no save yet", None),
            ("No session is open on this server.", None),
        ):
            row = _NOT_SAVED.fullmatch(line)
            self.assertEqual((row["session"], row["why"]) if row else None, want)

    def test_the_view_shows_it_escaped_and_nothing_when_all_is_saved(self):
        page = views.render_sidebar([], focus_url="/focus", unsaved=[("<b>", "full & closed")])
        self.assertIn("Layout not saved · &lt;b&gt; · full &amp; closed", page)
        self.assertNotIn("Layout not saved", views.render_sidebar([], focus_url="/focus"))

    def test_many_sessions_of_one_reason_are_one_line(self):
        plain = [(f"s{i}", "no sidebar is open in it") for i in range(10)]
        page = views.render_sidebar([], focus_url="/focus", unsaved=[*plain, ("studio", "disk full")])
        self.assertEqual(page.count("Layout not saved"), 2)
        self.assertIn("10 sessions · no sidebar is open in it", page)
        self.assertIn("studio · disk full", page)


def _tells(kovan) -> bool:
    if kovan is None:
        return False
    with open(kovan, "rb") as program:
        return b"NOT SAVED: " in program.read()


@unittest.skipUnless(_tells(KOVAN), "NOT RUN: no installed kovan that tells what is not saved on PATH")
class Unsaved(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("khu-")
        self.socket = str(self.dir / "s")
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "XDG_STATE_HOME": str(self.dir / "state"), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.core = str(cl.checked_core(KOVAN))
        self.addCleanup(self.core_cmd, "kill-server")

    def core_cmd(self, *args):
        return subprocess.run([self.core, "-S", self.socket, *args], env=self.env, capture_output=True, text=True, timeout=10, check=False)

    def begin(self, **more):
        self.env |= more
        subprocess.run([str(KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env, capture_output=True, timeout=30, check=True)
        return KovanSource([str(KOVAN), "-S", self.socket], None)

    def page(self, source):
        server = ViewServer(source, lambda pane: True, unsaved_source=source.unsaved, port=0)
        self.addCleanup(server.stop)
        server.start()
        with urlopen(server.url("sidebar"), timeout=10) as response:
            return response.read().decode("utf-8")

    def test_a_session_without_a_sidebar_is_not_saved_and_the_view_says_it(self):
        source = self.begin()
        self.core_cmd("new-session", "-d", "-s", "bare")
        self.assertEqual(source.unsaved(), [("bare", "no sidebar is open in it")])
        page = self.page(source)
        self.assertIn("Layout not saved · bare · no sidebar is open in it", page)
        self.assertNotIn("not saved · studio", page)
        self.assertIn('id="pane-0"', page)

    def test_whoever_has_switched_it_off_is_not_told(self):
        source = self.begin(KOVAN_CHECKPOINTS="off")
        deadline = time.monotonic() + 10
        while "KOVAN_CHECKPOINTS=off" not in (said := self.core_said()) and time.monotonic() < deadline:
            time.sleep(0.1)
        self.assertIn("NOT SAVED", said)
        self.assertEqual(source.unsaved(), [])

    def core_said(self):
        return subprocess.run([str(KOVAN), "-S", self.socket, "checkpoints"], env=self.env, capture_output=True, text=True, timeout=10, check=True).stdout

    def test_a_failed_second_reading_leaves_the_panes(self):
        source = self.begin()
        source.unsaved = lambda: 1 / 0
        page = self.page(source)
        self.assertIn('id="pane-0"', page)
        self.assertNotIn("Layout not saved", page)


if __name__ == "__main__":
    unittest.main()
