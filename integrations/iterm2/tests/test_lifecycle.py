"""Lifecycle rows 209-211 (PARITY, PLAN mapping), against the KOVAN core on a private server.

211: after a server restart the same pane ids come back for other panes; the front end tells lifetimes apart by
(server PID, start time), KOVAN's Pin identity, marks every tab of the old lifetime stale and never maps the new %N
onto an old tab. 209 detach/reattach is evidenced live against the HPZ endpoint (reports/E2E-hpz-machines-...)."""
import subprocess
import unittest

from kovan_iterm2 import badges
from kovan_iterm2 import core_link as cl
from kovan_iterm2.state import parse_list
from tests.test_core_link import installed_kovan, private_dir

KOVAN = installed_kovan()


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class Lifecycle(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("klc-")
        self.core = cl.checked_core(KOVAN)
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_STATE_HOME": str(self.dir / "state"), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.target = cl.Target(socket=str(self.dir / "s"), session="studio")
        self.addCleanup(self.kill)

    def kill(self):
        subprocess.run([str(self.core), "-S", self.target.socket, "kill-server"], env=self.env, capture_output=True)

    def start(self):
        done = subprocess.run([str(KOVAN), "-S", self.target.socket, "start", "--detach", "studio"], env=self.env,
                              capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr)
        listed = subprocess.run([str(KOVAN), "-S", self.target.socket, "-t", "studio", "list"], env=self.env,
                                capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=60)
        return parse_list(listed.stdout)

    def lifetime(self):
        import os
        old = dict(os.environ)
        os.environ.update(self.env)
        try:
            return cl.server_lifetime(self.core, self.target)
        finally:
            os.environ.clear()
            os.environ.update(old)

    def test_server_restart_invalidates_ids(self):
        self.assertIsNone(self.lifetime(), "no server, no lifetime")
        first_panes = self.start()
        first = self.lifetime()
        self.assertIsNotNone(first)
        tracker = badges.Tracker()
        actions = tracker.plan(first_panes, {0: "tab-old"}, lifetime=first)
        tracker.commit(actions)
        self.assertEqual([a.session for a in actions], ["tab-old"])

        self.kill()
        second_panes = self.start()
        second = self.lifetime()
        self.assertNotEqual(second, first, "a restarted server is another lifetime")
        self.assertIn(first_panes[0].id, {p.id for p in second_panes}, "the same %N is handed out again")

        stale = tracker.plan(second_panes, {0: "tab-old"}, lifetime=second)
        self.assertEqual([(a.session, a.badge) for a in stale], [("tab-old", badges.STALE_BADGE)],
                         "the old tab is marked stale, nothing is carried over")
        tracker.commit(stale)
        fresh = tracker.plan(second_panes, {0: "tab-new"}, lifetime=second)
        self.assertEqual([a.session for a in fresh], ["tab-new"], "the new pane gets its own tab; the stale tab is left")
        tracker.commit(fresh)
        self.assertEqual(tracker.plan(second_panes, {0: "tab-new"}, lifetime=second), (), "steady state: no writes")

    def test_without_a_lifetime_the_tracker_behaves_as_before(self):
        panes = self.start()
        tracker = badges.Tracker()
        tracker.commit(tracker.plan(panes, {0: "a"}))
        self.assertEqual(tracker.plan(panes, {0: "a"}), ())
