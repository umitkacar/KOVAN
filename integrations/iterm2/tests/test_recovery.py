"""Workspace recovery through the front end (docs/workspace-recovery.md; PARITY rows 199-202), against the installed
KOVAN on a private server, HOME and state directory. A recovered session reopens as native iTerm2 tabs: the attach
command is tmux -CC on the KOVAN core, exactly that session; nothing is typed into any pane."""
import json
import subprocess
import sys
import unittest
from pathlib import Path

from kovan_iterm2 import core_link as cl
from tests.test_core_link import installed_kovan, private_dir

HERE = Path(__file__).resolve().parents[1]
KOVAN = installed_kovan()


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class Recovery(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("krc-")
        self.core = str(cl.checked_core(KOVAN))
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_STATE_HOME": str(self.dir / "state"), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.sock = str(self.dir / "s")
        self.addCleanup(self.kill)

    def kill(self):
        subprocess.run([self.core, "-S", self.sock, "kill-server"], env=self.env, capture_output=True)

    def cli(self, *args):
        return subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE, env=self.env,
                              capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)

    def kovan(self, *args):
        return subprocess.run([str(KOVAN), *args], env=self.env, capture_output=True, text=True, timeout=60,
                              stdin=subprocess.DEVNULL)

    def windows(self, session):
        out = subprocess.run([self.core, "-S", self.sock, "list-windows", "-t", f"={session}", "-F", "#{window_name}"],
                             env=self.env, capture_output=True, text=True)
        return out.stdout.split()

    def checkpoint(self):
        self.assertEqual(self.cli("-S", self.sock, "start", "studio", "--no-attach").returncode, 0)
        subprocess.run([self.core, "-S", self.sock, "new-window", "-d", "-t", "=studio:", "-n", "tests"], env=self.env)
        saved = self.cli("-S", self.sock, "-t", "studio", "save-workspace", "before-review")
        self.assertEqual(saved.returncode, 0, saved.stderr)
        return saved

    def test_recovery_save_workspace_l30(self):
        saved = self.checkpoint()
        self.assertIn("before-review", saved.stdout)
        files = list((self.dir / "state/kovan").glob("workspace-v1-before-review.json"))
        self.assertEqual(len(files), 1, "KOVAN's private checkpoint file")
        self.assertEqual(oct(files[0].stat().st_mode & 0o077), "0o0", "private to its owner")
        again = self.cli("-S", self.sock, "-t", "studio", "save-workspace", "before-review")
        self.assertNotEqual(again.returncode, 0, "a save never overwrites a checkpoint")
        self.assertEqual(again.returncode, self.kovan("-S", self.sock, "-t", "studio", "save-workspace",
                                                      "before-review").returncode)

    def test_recovery_recover_workspace_l38(self):
        self.checkpoint()
        before = self.windows("studio")
        self.kill()                                                   # the server is lost
        out = self.cli("-S", self.sock, "recover-workspace", "before-review", "recovered", "--no-attach")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertEqual(self.windows("recovered"), before, "the same windows, in a fresh session")
        self.assertIn("-CC attach-session", out.stdout)
        self.assertIn("=recovered", out.stdout, "exactly the recovered session")
        self.assertIn(self.core, out.stdout, "the KOVAN core, never PATH tmux")
        panes = json.loads(self.kovan("-S", self.sock, "-t", "recovered", "list").stdout)
        self.assertTrue(panes and all(p["kind"] == "terminal" for p in panes), "fresh shells only")
        dry = self.cli("-S", self.sock, "recover-workspace", "before-review", "other", "--dry-run")
        self.assertIn("recover-workspace before-review other", dry.stdout)
        self.assertEqual(self.windows("other"), [], "--dry-run runs nothing")
        self.assertEqual(self.cli("-S", self.sock, "-t", "x", "recover-workspace", "before-review", "y").returncode, 2)
        self.assertEqual(self.cli("-S", self.sock, "recover-workspace", "before-review").returncode, 2)
        self.assertIn("recover-workspace before-review r2", self.cli("recover-workspace", "before-review", "r2",
                                                                     "--dry-run").stdout)
        self.assertIn("-L default", self.cli("recover-workspace", "before-review", "r2", "--dry-run").stdout,
                      "without -L or -S KOVAN recovers on the core's default server; the attach follows it")

    def test_recovery_start_l29(self):
        self.checkpoint()
        self.kill()
        self.assertEqual(self.cli("-S", self.sock, "recover-workspace", "before-review", "recovered",
                                  "--no-attach").returncode, 0)
        out = self.cli("-S", self.sock, "start", "recovered", "--no-attach")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertIn("=recovered", out.stdout)
        self.assertIn("-CC", out.stdout, "the recovered session reopens as native iTerm2 tabs")

    def test_recovery_launch_l10(self):
        out = self.cli("launch", "--print", "shell", str(self.dir), "Review the sidebar")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertIn(f"{KOVAN} launch shell {self.dir} 'Review the sidebar'", out.stdout)
        self.assertIn("-u TMUX", out.stdout, "KOVAN's launch runs outside tmux")
        for bad in (("bash", str(self.dir), "t"), ("shell", "relative", "t"), ("shell", str(self.dir / "no"), "t"),
                    ("shell", str(self.dir), "-x"), ("shell", str(self.dir), "a;"), ("shell", str(self.dir), "x" * 121),
                    ("shell", str(self.dir), "a\tb"), ("shell", str(self.dir))):
            self.assertEqual(self.cli("launch", "--print", *bad).returncode, 2, bad)
        self.assertEqual(self.cli("-L", "kovan", "launch", "--print", "shell", str(self.dir), "t").returncode, 2)

    def test_launch_print_after_task_as_in_help(self):
        first = self.cli("launch", "--print", "shell", str(self.dir), "Review the sidebar")
        last = self.cli("launch", "shell", str(self.dir), "Review the sidebar", "--print")
        self.assertEqual((last.returncode, last.stderr), (0, ""), "the help says launch AGENT DIR TASK [--print]")
        self.assertEqual(last.stdout, first.stdout)
        for bad in (("--print", "shell", str(self.dir), "t", "--print"), ("shell", str(self.dir), "--print"),
                    ("shell", str(self.dir), "t", "--print", "x"), ("shell", "--print", str(self.dir), "t")):
            self.assertEqual(self.cli("launch", *bad).returncode, 2, bad)
