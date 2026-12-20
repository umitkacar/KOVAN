"""`kovan-iterm2 home`: with arguments KOVAN's own `home` (compared with kovan directly on a private server); without,
the registered Toolbelt Home view is revealed, found through the Toolbelt process's private record. The reveal itself
is recorded through cli.home's `reveal` seam so no tool is registered in a person's iTerm2 by the unit run."""
from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

from kovan_iterm2 import cli, toolbelt
from kovan_iterm2 import core_link as cl
from kovan_iterm2.server import ViewServer
from tests.test_core_link import installed_kovan, private_dir

HERE = Path(__file__).resolve().parents[1]
KOVAN = installed_kovan()


class _StateHome(unittest.TestCase):
    def setUp(self):
        self.home = private_dir("kch-")
        self.saved = os.environ.get("XDG_STATE_HOME")
        os.environ["XDG_STATE_HOME"] = str(self.home)
        self.addCleanup(self.restore)

    def restore(self):
        if self.saved is None:
            os.environ.pop("XDG_STATE_HOME", None)
        else:
            os.environ["XDG_STATE_HOME"] = self.saved

    def record(self, pid, views, mode=0o600, command=None):
        base = toolbelt.state_dir()
        path = base / toolbelt.VIEWS_FILE
        if command is None:
            command = toolbelt.process_command(pid) if type(pid) is int and pid > 0 else "x"
        path.write_text(json.dumps({"pid": pid, "command": command or "gone", "views": views}))
        os.chmod(path, mode)
        return path


class Record(_StateHome):
    def test_a_live_toolbelt_record_gives_the_view_url(self):
        self.record(os.getpid(), {"home": "http://127.0.0.1:5001/tok/view/home"})
        self.assertEqual(toolbelt.registered_view_url("home"), "http://127.0.0.1:5001/tok/view/home")

    def test_no_record_a_dead_process_or_a_loose_file_gives_nothing(self):
        self.assertIsNone(toolbelt.registered_view_url("home"))
        child = subprocess.Popen([sys.executable, "-c", "pass"])
        child.wait()
        cases = [(child.pid, {"home": "http://127.0.0.1:5001/x"}, 0o600),          # the process is gone
                 (os.getpid(), {"home": "http://127.0.0.1:5001/x"}, 0o644),        # readable by others
                 (os.getpid(), {"home": "http://evil.example/x"}, 0o600),          # not this machine's loopback
                 (os.getpid(), {"sidebar": "http://127.0.0.1:5001/x"}, 0o600),     # no Home view
                 (True, {"home": "http://127.0.0.1:5001/x"}, 0o600)]               # not a pid
        for pid, views, mode in cases:
            with self.subTest(pid=pid, views=views, mode=oct(mode)):
                self.record(pid, views, mode)
                self.assertIsNone(toolbelt.registered_view_url("home"))

    def test_a_pid_now_running_another_command_is_refused(self):
        # The recorded pid is alive but runs something else (a reused pid): not this Toolbelt.
        self.record(os.getpid(), {"home": "http://127.0.0.1:5001/x"}, command="/usr/bin/some-other-program")
        self.assertIsNone(toolbelt.registered_view_url("home"))

    def test_a_record_path_that_is_not_a_regular_file_is_refused(self):
        (toolbelt.state_dir() / toolbelt.VIEWS_FILE).mkdir(mode=0o700)
        self.assertIsNone(toolbelt.registered_view_url("home"))

    def test_the_toolbelt_writes_and_forgets_its_own_record(self):
        server = ViewServer(lambda name: [], lambda pane: True, port=0)
        self.addCleanup(server.stop)
        server.start()
        toolbelt.write_views_file(server, ["sidebar", "home"])
        path = toolbelt.state_dir() / toolbelt.VIEWS_FILE
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(toolbelt.registered_view_url("home"), server.url("home"))
        toolbelt.forget_views_file()
        self.assertFalse(path.exists())

    def test_forget_leaves_a_newer_toolbelts_record(self):
        path = self.record(os.getpid() + 1, {"home": "http://127.0.0.1:5001/x"})
        toolbelt.forget_views_file()
        self.assertTrue(path.exists())


class HomeVerb(_StateHome):
    def test_without_a_toolbelt_home_says_how_to_start_it(self):
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.home), "XDG_STATE_HOME": str(self.home)}
        out = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", "home"], cwd=HERE, env=env,
                             capture_output=True, text=True, timeout=30, check=False)
        self.assertEqual(out.returncode, 2)
        self.assertIn("kovan-iterm2 toolbelt", out.stderr)

    def test_with_a_toolbelt_home_reveals_its_registered_view(self):
        self.record(os.getpid(), {"home": "http://127.0.0.1:5002/tok/view/home"})
        revealed = []
        self.assertEqual(cli.home({"kovan": None}, [], reveal=revealed.append), 0)
        self.assertEqual(revealed, ["http://127.0.0.1:5002/tok/view/home"])

    def test_sidebar_reveals_the_sidebar_view_and_takes_no_arguments(self):
        self.record(os.getpid(), {"sidebar": "http://127.0.0.1:5003/tok/view/sidebar"})
        revealed = []
        self.assertEqual(cli.show_view("sidebar", reveal=revealed.append), 0)
        self.assertEqual(revealed, ["http://127.0.0.1:5003/tok/view/sidebar"])
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.home), "XDG_STATE_HOME": str(self.home)}
        out = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", "sidebar", "x"], cwd=HERE, env=env,
                             capture_output=True, text=True, timeout=30, check=False)
        self.assertEqual(out.returncode, 2)
        self.assertIn("sidebar takes no arguments", out.stderr)


class OpenStartsNoSidebar(unittest.TestCase):
    def test_open_attach_never_starts_kovans_sidebar_l173(self):
        # Row 8: in iTerm2 mode the Toolbelt Sidebar view replaces KOVAN's sidebar pane; the attach command that
        # `open` runs is the tmux -CC client only, so no sidebar split is ever started.
        target = cl.check_target(cl.Target(socket=str(private_dir("kos-") / "s"), session="studio"))
        argv = cl.attach_argv(Path("/opt/kovan/lib/kovan/tmux"), target)
        self.assertIn("-CC", argv)
        self.assertFalse(any("sidebar" in part for part in argv), argv)


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class HomePassThrough(unittest.TestCase):
    def test_verb_home_l88(self):
        # With arguments the verb is KOVAN's own `home`, with the global options, byte for byte.
        d = private_dir("khm-")
        sock = str(d / "s")
        env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(d), "TMUX_TMPDIR": str(d),
               "XDG_RUNTIME_DIR": str(d), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        core = str(cl.checked_core(KOVAN))
        self.addCleanup(subprocess.run, [core, "-S", sock, "kill-server"], env=env, capture_output=True, check=False)
        subprocess.run([str(KOVAN), "-S", sock, "start", "--detach", "studio"], env=env, capture_output=True,
                       timeout=30, check=True)
        groups = d / "g.toml"
        groups.write_text('[[group]]\nname = "Studio"\nsession = "studio"\n')
        args = ["-S", sock, "home", "--groups", str(groups), "--json"]
        mine = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE, env=env,
                              capture_output=True, text=True, timeout=60, check=False)
        theirs = subprocess.run([str(KOVAN), *args], env=env, capture_output=True, text=True, timeout=60, check=False)
        self.assertEqual(mine.returncode, theirs.returncode, mine.stderr)
        strip = [{k: v for k, v in g.items() if k != "panes"} | {"panes": [p["id"] for p in g["panes"]]}
                 for g in json.loads(mine.stdout)]
        self.assertEqual(strip, [{k: v for k, v in g.items() if k != "panes"} | {"panes": [p["id"] for p in g["panes"]]}
                                 for g in json.loads(theirs.stdout)])


class NoVerb(unittest.TestCase):
    def test_verb_kovan_l73(self):
        # KOVAN's bare `kovan` opens Home or the sidebar; the front end's bare call stays the help and names the two
        # verbs that show those Toolbelt views (exit 2, as before: no verb is not a request).
        out = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli"], cwd=HERE, env={"PATH": "/usr/bin:/bin"},
                             capture_output=True, text=True, timeout=30, check=False)
        self.assertEqual(out.returncode, 2)
        head = "\n".join(out.stdout.splitlines()[:5])
        self.assertIn("kovan-iterm2 home", head)
        self.assertIn("kovan-iterm2 sidebar", head)
