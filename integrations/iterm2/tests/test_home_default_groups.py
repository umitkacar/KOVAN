"""Home without a groups file (the AutoLaunch Toolbelt has none): one group per session, as KOVAN lists panes no group
claims. Plain parts here; the live class drives the installed kovan on a private server."""
from __future__ import annotations

import os
import subprocess
import unittest
from pathlib import Path

from kovan_iterm2 import core_link as cl
from kovan_iterm2 import toolbelt as tb
from kovan_iterm2.server import KovanSource
from tests.test_core_link import installed_kovan, private_dir

KOVAN = installed_kovan()


class SessionGroups(unittest.TestCase):
    def test_one_group_per_valid_session(self):
        text = tb.session_groups(["studio", "bad name", "qa-east_01", ""])
        self.assertEqual(text, '[[group]]\nname = "studio"\nsession = "studio"\n\n'
                               '[[group]]\nname = "qa-east_01"\nsession = "qa-east_01"\n\n')

    def test_no_session_is_refused_not_an_empty_file(self):
        with self.assertRaises(ValueError):          # KOVAN refuses a groups file without [[group]] entries
            tb.session_groups([])
        with self.assertRaises(ValueError):
            tb.session_groups(["-x", "a;b"])

    def test_a_given_groups_file_wins_over_the_default(self):
        called = []
        source = KovanSource(["/usr/bin/false"], "/given.toml", default_groups=lambda: called.append(1) or "/x")
        with self.assertRaises(subprocess.CalledProcessError):   # /usr/bin/false runs: the given file was used
            source("home")
        self.assertEqual(called, [], "the default is not built when a file is given")

    def test_without_file_or_default_home_is_refused(self):
        with self.assertRaises(ValueError):
            KovanSource(["/usr/bin/false"], None)("home")


@unittest.skipUnless(KOVAN is not None, "NOT RUN: no installed kovan on PATH")
class HomeDefaultGroupsLive(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("khg-")
        self.socket = str(self.dir / "s")
        self.core = str(cl.checked_core(KOVAN))
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "XDG_STATE_HOME": str(self.dir / "state"),
                    "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(lambda: subprocess.run([self.core, "-S", self.socket, "kill-server"], env=self.env,
                                               capture_output=True, timeout=10, check=False))
        for name in ("studio", "review"):
            subprocess.run([str(KOVAN), "-S", self.socket, "start", "--detach", name], env=self.env,
                           capture_output=True, timeout=30, check=True)
        self.old = dict(os.environ)
        os.environ.update(self.env)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(self.old)))

    def test_home_lists_every_session_without_a_groups_file(self):
        target = cl.Target(None, self.socket, None)
        source = KovanSource([str(KOVAN), "-S", self.socket], None,
                             default_groups=lambda: tb._session_groups_file(self.core, target))
        groups = source("home")
        self.assertEqual(sorted({g["group"] for g in groups}), ["review", "studio"])
        files = list((Path(self.env["XDG_STATE_HOME"]) / "kovan-iterm2").glob("home-*.toml"))
        self.assertEqual(len(files), 1, "one private file per route, replaced at each read")
        self.assertEqual(oct(files[0].stat().st_mode & 0o777), "0o600")


if __name__ == "__main__":
    unittest.main()
