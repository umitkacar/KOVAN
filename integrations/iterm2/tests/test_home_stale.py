"""KOVAN desk STALE (desk.md:119): a session that did not answer shows its last good read, marked STALE. The view server
keeps the last readable panes of each (socket, session) from `home --groups --json`; the Home view marks them.
KOVAN makes a session `unavailable` only when its read misses the 2 s budget, which a test cannot provoke without
tampering, so the second read is the documented unavailable row; the first read comes from the installed kovan."""
from __future__ import annotations

import copy
import json
import subprocess
import unittest

from kovan_iterm2 import core_link as cl
from kovan_iterm2 import views
from kovan_iterm2.server import ViewServer
from tests.test_core_link import installed_kovan, private_dir
from tests.test_keys import fixture

KOVAN = installed_kovan()


def unavailable(row):
    return {**{k: v for k, v in row.items() if k != "panes"}, "panes": [], "unavailable": True}


class Memory(unittest.TestCase):
    def setUp(self):
        self.server = ViewServer(lambda name: [], lambda pane: True)
        self.home = fixture("home")

    def test_a_session_that_did_not_answer_gets_its_last_good_read(self):
        first = self.server._remember_home(copy.deepcopy(self.home))
        self.assertNotIn("stale_ms", first[0])
        second = self.server._remember_home([unavailable(self.home[0])] + copy.deepcopy(self.home[1:]))
        self.assertFalse(second[0]["unavailable"])
        self.assertEqual(second[0]["panes"], self.home[0]["panes"])
        self.assertIsInstance(second[0]["stale_ms"], int)
        self.assertNotIn("stale_ms", second[1])

    def test_without_a_previous_read_it_stays_unavailable(self):
        rows = self.server._remember_home([unavailable(self.home[0])])
        self.assertTrue(rows[0]["unavailable"])
        self.assertNotIn("stale_ms", rows[0])

    def test_another_server_with_the_same_session_name_is_not_mixed_in(self):
        self.server._remember_home(copy.deepcopy(self.home))
        other = dict(unavailable(self.home[0]), socket="/elsewhere/s")
        self.assertTrue(self.server._remember_home([other])[0]["unavailable"])


class ThroughTheServer(unittest.TestCase):
    def test_the_home_view_url_shows_the_stale_read_after_a_good_one(self):
        from urllib.request import urlopen
        home = fixture("home")
        reads = [copy.deepcopy(home), [unavailable(home[0])] + copy.deepcopy(home[1:])]
        server = ViewServer(lambda name: reads.pop(0) if name == "home" else [], lambda pane: True, port=0)
        self.addCleanup(server.stop)
        server.start()
        first = urlopen(server.url("home"), timeout=10).read().decode("utf-8")
        second = urlopen(server.url("home"), timeout=10).read().decode("utf-8")
        self.assertNotIn("STALE", first)
        self.assertIn("STALE · this session did not answer in time", second)


class View(unittest.TestCase):
    def test_stale_rows_are_marked_never_shown_as_live(self):
        row = dict(copy.deepcopy(fixture("home")[0]), stale_ms=1797741937000)
        html = views.render_home([row], focus_url="/token/focus", navigation={})
        self.assertIn('<p class="stale">STALE · this session did not answer in time · rows are its last good read '
                      "(04:45:37Z)</p>", html)
        self.assertIn('name="pane"', html)                                   # the rows are still there
        plain = views.render_home(fixture("home")[:1], focus_url="/token/focus", navigation={})
        self.assertNotIn("STALE", plain)

    def test_a_bad_stale_time_is_refused(self):
        for bad in (-1, "1", True, 1.5):
            row = dict(copy.deepcopy(fixture("home")[0]), stale_ms=bad)
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "stale_ms"):
                views.render_home([row], focus_url="/token/focus", navigation={})


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class StaleLive(unittest.TestCase):
    def test_state_stale_l119(self):
        d = private_dir("kst-")
        sock = str(d / "s")
        env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(d), "TMUX_TMPDIR": str(d),
               "XDG_RUNTIME_DIR": str(d), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        core = str(cl.checked_core(KOVAN))
        self.addCleanup(subprocess.run, [core, "-S", sock, "kill-server"], env=env, capture_output=True, check=False)
        subprocess.run([str(KOVAN), "-S", sock, "start", "--detach", "studio"], env=env, capture_output=True,
                       timeout=30, check=True)
        groups = d / "g.toml"
        groups.write_text('[[group]]\nname = "Studio"\nsession = "studio"\n')
        read = subprocess.run([str(KOVAN), "-S", sock, "home", "--groups", str(groups), "--json"], env=env,
                              capture_output=True, text=True, timeout=30, check=True)
        live = json.loads(read.stdout)
        server = ViewServer(lambda name: [], lambda pane: True)
        server._remember_home(copy.deepcopy(live))
        rows = server._remember_home([unavailable(live[0])])
        html = views.render_home(rows, focus_url="/token/focus", navigation={})
        self.assertIn("STALE · this session did not answer in time", html)
        self.assertIn(f'value="{live[0]["panes"][0]["id"]}"', html)
