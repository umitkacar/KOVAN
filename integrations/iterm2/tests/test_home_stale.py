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


def current_home():
    """The navigation fixture plus `socket`, which current KOVAN prints on every Home row (older KOVAN did not; then
    the server cannot be identified and nothing is remembered)."""
    return [dict(row, socket="/private/tmp/kvs/s") for row in fixture("home")]


def unavailable(row):
    return {**{k: v for k, v in row.items() if k != "panes"}, "panes": [], "unavailable": True}


class Memory(unittest.TestCase):
    def setUp(self):
        self.lifetime = (4242, 1797741937)
        self.server = ViewServer(lambda name: [], lambda pane: True, lifetime_of=lambda socket: self.lifetime)
        self.home = current_home()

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

    def test_a_restarted_server_shows_nothing_stale(self):
        # poseidon ruling 2345: drop the memory when the server lifetime changes (pane ids are reused).
        self.server._remember_home(copy.deepcopy(self.home))
        self.lifetime = (4243, 1797742000)
        rows = self.server._remember_home([unavailable(self.home[0])])
        self.assertTrue(rows[0]["unavailable"])
        self.lifetime = (4242, 1797741937)                       # and the entry is gone, not just hidden
        self.assertTrue(self.server._remember_home([unavailable(self.home[0])])[0]["unavailable"])

    def test_a_malformed_unavailable_flag_is_not_turned_into_a_stale_read(self):
        # kadi #253 LATER: only a JSON true marks a session unavailable; "yes" or 1 is left for render_home to refuse.
        self.server._remember_home(copy.deepcopy(self.home))
        for flag in ("yes", 1):
            row = dict(unavailable(self.home[0]), unavailable=flag)
            with self.subTest(flag=flag):
                self.assertEqual(self.server._remember_home([row]), [row])

    def test_a_row_without_its_socket_is_not_remembered(self):
        self.server._remember_home(fixture("home"))                      # an older KOVAN: no socket field
        self.assertTrue(self.server._remember_home([unavailable(fixture("home")[0])])[0]["unavailable"])

    def test_without_a_lifetime_source_nothing_is_remembered(self):
        server = ViewServer(lambda name: [], lambda pane: True)
        server._remember_home(copy.deepcopy(self.home))
        self.assertTrue(server._remember_home([unavailable(self.home[0])])[0]["unavailable"])

    def test_another_server_with_the_same_session_name_is_not_mixed_in(self):
        self.server._remember_home(copy.deepcopy(self.home))
        other = dict(unavailable(self.home[0]), socket="/elsewhere/s")
        self.assertTrue(self.server._remember_home([other])[0]["unavailable"])


class ThroughTheServer(unittest.TestCase):
    def test_the_home_view_url_shows_the_stale_read_after_a_good_one(self):
        from urllib.request import urlopen
        home = current_home()
        reads = [copy.deepcopy(home), [unavailable(home[0])] + copy.deepcopy(home[1:])]
        server = ViewServer(lambda name: reads.pop(0) if name == "home" else [], lambda pane: True, port=0,
                            lifetime_of=lambda socket: (1, 2))
        self.addCleanup(server.stop)
        server.start()
        first = urlopen(server.url("home"), timeout=10).read().decode("utf-8")
        second = urlopen(server.url("home"), timeout=10).read().decode("utf-8")
        self.assertNotIn("STALE", first)
        self.assertIn("STALE · last read", second)


class View(unittest.TestCase):
    def test_stale_rows_are_marked_never_shown_as_live(self):
        row = dict(copy.deepcopy(fixture("home")[0]), stale_ms=1797741937000)
        html = views.render_home([row], focus_url="/token/focus", navigation={})
        self.assertIn('<p class="stale">STALE · last read 04:45:37Z · this session did not answer in time</p>', html)
        self.assertIn('<p class="stale-row">', html)                         # the rows are shown as text
        self.assertNotIn('name="pane"', html)                                # never a focus form
        self.assertIsNone(views.home_selection([row], {}))                   # never selectable or previewed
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
        server = ViewServer(lambda name: [], lambda pane: True,
                            lifetime_of=lambda socket: cl.server_lifetime(core, cl.Target(None, socket, None)))
        server._remember_home(copy.deepcopy(live))
        rows = server._remember_home([unavailable(live[0])])
        html = views.render_home(rows, focus_url="/token/focus", navigation={})
        self.assertIn("STALE · last read", html)
        self.assertIn(f'<p class="stale-row">{live[0]["panes"][0]["id"]} · ', html)
        subprocess.run([core, "-S", sock, "kill-server"], env=env, capture_output=True, check=False)
        subprocess.run([str(KOVAN), "-S", sock, "start", "--detach", "studio"], env=env, capture_output=True,
                       timeout=30, check=True)                      # a new server lifetime on the same socket
        self.assertNotIn("STALE", views.render_home(server._remember_home([unavailable(live[0])]),
                                                    focus_url="/token/focus", navigation={}))
