"""The live state loop's plain parts: session map, snapshot for the status bar, list reads (iTerm2 calls run live)."""
import json
import subprocess
import unittest
from pathlib import Path

from kovan_iterm2 import autolaunch, badges, live
from kovan_iterm2.toolbelt import StateLog

FIXTURES = Path(__file__).resolve().parent / "fixtures"


def list_doc():
    return (FIXTURES / "views" / "list.json").read_text()


class SessionMap(unittest.TestCase):
    def test_only_tmux_pane_numbers_map_and_the_first_session_wins(self):
        pairs = [(3, "s-a"), (None, "s-plain"), ("2", "s-str"), (True, "s-bool"), (-1, "s-neg"), (3, "s-b"), (0, "s-0")]
        self.assertEqual(live.sessions_from(pairs), {3: "s-a", 0: "s-0"})


class RouteClient(unittest.TestCase):
    BASE = ["/p/lib/kovan/tmux", "-f", "/dev/null", "-L", "kovan", "-CC", "attach-session"]

    def test_the_route_client_with_or_without_a_session(self):
        joined = " ".join(self.BASE)
        self.assertEqual(live.route_client(joined, self.BASE), self.BASE)
        self.assertEqual(live.route_client(joined + " -t =livecheck", self.BASE), [*self.BASE, "-t", "=livecheck"])

    def test_anything_else_is_not_ours(self):
        joined = " ".join(self.BASE)
        for other in (None, "", joined.replace("-L kovan", "-L other"), joined + " -t livecheck",
                      joined + " -t =bad;name", joined + " -t =a -r", joined + "x", "/q/tmux " + joined[18:],
                      joined + " -t =" + "x" * 49):
            with self.subTest(other=other):
                self.assertIsNone(live.route_client(other, self.BASE))


class Ownership(unittest.TestCase):
    BASE = RouteClient.BASE

    def test_process_and_marker_must_both_match(self):
        from kovan_iterm2 import core_link as cl

        joined = " ".join(self.BASE)
        argv = [*self.BASE, "-t", "=livecheck"]
        self.assertTrue(live.owns(joined + " -t =livecheck", cl.identity(argv), self.BASE))
        self.assertTrue(live.owns(joined, cl.identity(self.BASE), self.BASE))
        self.assertFalse(live.owns(joined + " -t =livecheck", None, self.BASE), "no marker: not ours")
        self.assertFalse(live.owns(joined + " -t =livecheck", cl.identity(self.BASE), self.BASE),
                         "a marker of another session's client: not ours")
        self.assertFalse(live.owns("/bin/zsh", cl.identity(argv), self.BASE), "a copied marker alone: not ours")


class SnapshotForStatusBar(unittest.TestCase):
    def test_each_session_sees_its_own_pane_and_nothing_else(self):
        from kovan_iterm2.state import parse_list

        panes = parse_list(list_doc())
        numbers = [badges.pane_number(p.id) for p in panes]
        snap = live.Snapshot()
        snap.update(panes, {numbers[0]: "s-first"})
        self.assertEqual(snap.pane_for("s-first").id, panes[0].id)
        self.assertIsNone(snap.pane_for("s-other"), "an unmapped session shows nothing")
        snap.update((), {})
        self.assertIsNone(snap.pane_for("s-first"), "a new snapshot replaces the old one")


class Reads(unittest.TestCase):
    def test_a_missing_server_is_reported_once_and_recovery_once(self):
        lines = []
        log = StateLog(lines.append)

        def missing():
            raise subprocess.CalledProcessError(1, ["kovan", "list"])

        for _ in range(4):
            self.assertIsNone(live.read_once(missing, log))
        self.assertEqual(len(lines), 1)
        panes = live.read_once(list_doc, log)
        self.assertEqual(len(panes), len(json.loads(list_doc())))
        self.assertEqual(len(lines), 2)
        self.assertIsNone(live.read_once(lambda: "{not json", log))
        self.assertEqual(len(lines), 3, "a new failure class is reported again")

    def test_the_live_loop_names_its_own_source(self):
        lines = []
        log = StateLog(lines.append, source="KOVAN list", waiting="badges and the status bar")
        live.read_once(lambda: (_ for _ in ()).throw(subprocess.CalledProcessError(1, ["kovan"])), log)
        live.read_once(list_doc, log)
        self.assertIn("KOVAN list unavailable", lines[0])
        self.assertIn("badges and the status bar wait", lines[0])
        self.assertIn("KOVAN list available again", lines[1])
        self.assertNotIn("inbox", " ".join(lines), "the badge loop never reports as the inbox")

    def test_badges_plan_from_a_read_snapshot(self):
        panes = live.read_once(list_doc)
        sessions = {badges.pane_number(panes[0].id): "s-first"}
        actions = badges.Tracker().plan(panes, sessions)
        self.assertEqual([a.session for a in actions], ["s-first"])

    def test_autolaunch_starts_the_live_state(self):
        import inspect

        self.assertIn("live", autolaunch.MODULES)
        self.assertTrue(inspect.iscoroutinefunction(live.autolaunch))


if __name__ == "__main__":
    unittest.main()


class ServerLifetime(unittest.TestCase):
    """KOVAN's Pin: %N is only meaningful within one server lifetime (pid, start time)."""

    def test_a_restarted_server_marks_the_old_tab_stale_instead_of_carrying_its_badge(self):
        panes = live.read_once(list_doc)
        number = badges.pane_number(panes[0].id)
        tracker, snap = badges.Tracker(), live.Snapshot()
        first = live.plan_round(tracker, snap, panes, {number: "tab-old"}, (100, 1))
        tracker.commit(first)
        self.assertIn("tab-old", [a.session for a in first])
        restarted = live.plan_round(tracker, snap, panes, {number: "tab-old"}, (200, 2))
        self.assertEqual({a.badge for a in restarted}, {badges.STALE_BADGE}, "old tabs stale, nothing carried over")
        tracker.commit(restarted)
        fresh = live.plan_round(tracker, snap, panes, {number: "tab-new"}, (200, 2))
        self.assertIn("tab-new", [a.session for a in fresh])

    def test_a_round_whose_server_changed_during_the_read_is_skipped(self):
        self.assertEqual(live.same_server((1, 2), (1, 2)), (1, 2))
        self.assertIs(live.same_server((1, 2), (3, 4)), False)
        self.assertIs(live.same_server(None, (3, 4)), False, "a server that appeared mid-read: skip")
        self.assertIsNone(live.same_server(None, None), "no server: plan without a lifetime")


class MixedRound(unittest.TestCase):
    def test_a_round_whose_server_changed_mid_read_plans_nothing_and_keeps_the_snapshot(self):
        panes = live.read_once(list_doc)
        number = badges.pane_number(panes[0].id)
        tracker, snap = badges.Tracker(), live.Snapshot()
        tracker.commit(live.plan_round(tracker, snap, panes, {number: "tab"}, (1, 1)))
        self.assertEqual(live.plan_round(tracker, snap, (), {}, live.same_server((1, 1), (2, 2))), ())
        self.assertEqual(snap.pane_for("tab").id, panes[0].id, "the last good snapshot stays")
        self.assertEqual(live.plan_round(tracker, snap, panes, {number: "tab"}, (1, 1)), (), "nothing marked stale")


class EverySession(unittest.TestCase):
    """KOVAN's list prints one session; the badge loop reads them all."""

    def doc(self, ids):
        base = json.loads(list_doc())[0]
        return json.dumps([dict(base, id=i) for i in ids])

    def test_every_session_is_read_and_ids_are_kept_once(self):
        docs = {"a": self.doc(["%0", "%1"]), "b": self.doc(["%2", "%1"])}
        panes = live.read_all(lambda name: docs[name], ["a", "b"])
        self.assertEqual([p.id for p in panes], ["%0", "%1", "%2"])

    def test_one_failing_session_is_skipped_and_all_failing_is_reported_once(self):
        import subprocess as sp

        def read(name):
            if name == "bad":
                raise sp.CalledProcessError(1, ["kovan"])
            return self.doc(["%5"])

        self.assertEqual([p.id for p in live.read_all(read, ["bad", "good"])], ["%5"])
        lines = []
        log = StateLog(lines.append, source="KOVAN list", waiting="badges")
        self.assertIsNone(live.read_all(read, ["bad"], log))
        self.assertIsNone(live.read_all(read, [], log))
        self.assertEqual(len(lines), 2, "one line per failure class (CalledProcessError, then no session)")


@unittest.skipUnless(__import__("tests.test_core_link", fromlist=["x"]).installed_kovan() is not None,
                     "NOT RUN: no installed kovan on PATH")
class EverySessionLive(unittest.TestCase):
    def test_two_sessions_on_one_server_are_both_read(self):
        import subprocess as sp

        from kovan_iterm2 import core_link as cl
        from tests.test_core_link import installed_kovan, private_dir

        kovan = installed_kovan()
        d = private_dir("kls-")
        sock = str(d / "s")
        env = {"PATH": f"{kovan.parent}:/usr/bin:/bin", "HOME": str(d), "TMUX_TMPDIR": str(d),
               "XDG_RUNTIME_DIR": str(d), "XDG_STATE_HOME": str(d / "state"), "TERM": "xterm-256color"}
        core = str(cl.checked_core(kovan))
        self.addCleanup(lambda: sp.run([core, "-S", sock, "kill-server"], env=env, capture_output=True, timeout=10))
        for name in ("one", "two"):
            sp.run([str(kovan), "-S", sock, "start", "--detach", name], env=env, capture_output=True, timeout=30,
                   check=True)
        target = cl.Target(None, sock, None)
        self.assertEqual(sorted(live.server_sessions(core, target)), ["one", "two"])
        panes = live.read_all(lambda n: sp.run([str(kovan), "-S", sock, "-t", n, "list"], env=env,
                                               capture_output=True, check=True, timeout=10).stdout,
                              live.server_sessions(core, target))
        single = sp.run([str(kovan), "-S", sock, "list"], env=env, capture_output=True, timeout=10).stdout
        self.assertGreater(len(panes), len(json.loads(single)), "every session, not only the one list picks")
