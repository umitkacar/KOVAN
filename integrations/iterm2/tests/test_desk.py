"""KOVAN's desk modes in iTerm2 (docs/desk.md "Which desk do I want?"; PARITY rows 159-165), against the installed KOVAN.

The read-only forms never attach a tmux client: the Toolbelt Desk view renders KOVAN's `machines FILE --json` with no
form and no posting link, and a request sent to it changes nothing in KOVAN's own `list`. `--interactive` is the only
form that attaches (tmux -CC, native splits that take typing), on a personal server only."""
import json
import os
import subprocess
import sys
import unittest
import urllib.error
import urllib.request
from pathlib import Path

from kovan_iterm2 import core_link as cl
from kovan_iterm2 import machines as mm
from kovan_iterm2 import toolbelt
from kovan_iterm2.server import KovanSource, ViewServer
from tests.test_core_link import installed_kovan, private_dir

HERE = Path(__file__).resolve().parents[1]
KOVAN = installed_kovan()


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class Desk(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("kdk-")
        self.core = str(cl.checked_core(KOVAN))
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_STATE_HOME": str(self.dir / "state"), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.sock = str(self.dir / "s")
        self.addCleanup(subprocess.run, [self.core, "-S", self.sock, "kill-server"], env=self.env, capture_output=True)
        for name in ("studio", "review"):
            self.assertEqual(self.kovan("-S", self.sock, "start", "--detach", name).returncode, 0)

    def kovan(self, *args, env=None):
        return subprocess.run([str(KOVAN), *args], env=env or self.env, capture_output=True, text=True, timeout=60,
                              stdin=subprocess.DEVNULL)

    def cli(self, *args, env=None):
        return subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE, env=env or self.env,
                              capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)

    def desk_page(self, target, machines_file=None):
        """The Desk view as the Toolbelt serves it, for this target: config, KOVAN source, view server, one GET."""
        old = dict(os.environ)
        os.environ.clear()
        os.environ.update(self.env)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(old)))
        config = toolbelt.desk_config(target, KOVAN, cl.checked_core(KOVAN), machines_file)
        source = KovanSource([str(KOVAN)], None, config)
        server = ViewServer(source, lambda pane: False)
        server.start()
        self.addCleanup(server.stop)
        url = server.url("desk")
        with urllib.request.urlopen(url, timeout=10) as reply:
            return reply.read().decode("utf-8"), url, config

    def listing(self, session):
        return json.loads(self.kovan("-S", self.sock, "-t", session, "list").stdout)

    def assert_read_only(self, page, url):
        self.assertNotIn("<form", page)
        self.assertNotIn('method="post"', page.lower())
        self.assertIn("Read only", page)
        before = [self.listing("studio"), self.listing("review")]
        request = urllib.request.Request(url, data=b"keys=echo+typed%0D", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as refused:
            urllib.request.urlopen(request, timeout=10)
        refused.exception.close()
        self.assertEqual([self.listing("studio"), self.listing("review")], before, "nothing reached a pane")

    def test_mode_kovan_desk_l31(self):
        dry = self.cli("desk", "--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertIn("toolbelt -L default", dry.stdout, "kovan desk reads tmux's default server")
        self.assertIn("KOVAN Desk (read only)", dry.stdout)
        page, url, _ = self.desk_page(cl.Target(socket=self.sock))
        self.assertIn("studio", page)
        self.assertIn("review", page, "one rail across the sessions of one server")
        self.assert_read_only(page, url)

    def test_mode_kovan_desk_interactive_l32(self):
        dry = self.cli("-S", self.sock, "desk", "--interactive", "--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertIn("-CC attach-session", dry.stdout)
        self.assertIn(self.sock, dry.stdout)
        managed = self.cli("-S", self.sock, "desk", "--interactive", "--dry-run",
                           env={**self.env, "KOVAN_ACTIVITY_FILE": str(self.dir / "feed")})
        self.assertEqual(managed.returncode, 1)
        self.assertIn("Managed desks are read-only. Use the authorized input client.", managed.stderr)
        self.assertNotIn("-CC", managed.stdout, "no typing client on a managed socket")
        for bad in (("--interactive", "--monitor"), ("--interactive", "--machines", "m.toml")):
            self.assertEqual(self.cli("-S", self.sock, "desk", *bad).returncode, 2, bad)

    def test_mode_kovan_l_kovan_desk_l33(self):
        dry = self.cli("-L", "kovan", "desk", "--dry-run")
        self.assertIn("toolbelt -L kovan", dry.stdout)
        page, url, config = self.desk_page(cl.Target(socket=self.sock))
        self.assertEqual(mm.load(config["file"], KOVAN)[0].socket, self.sock, "the named route, as given")
        self.assert_read_only(page, url)

    def test_mode_kovan_l_kovan_t_studio_desk_l34(self):
        dry = self.cli("-L", "kovan", "-t", "studio", "desk", "--dry-run")
        self.assertIn("-L kovan -t studio", dry.stdout)
        page, url, _ = self.desk_page(cl.Target(socket=self.sock, session="review"))
        self.assertLess(page.index("review ▶"), page.index("· studio"), "the start session comes first and is marked")
        self.assertIn("studio", page, "the rail still lists every session")
        self.assert_read_only(page, url)

    def groups_file(self):
        path = self.dir / "teams.toml"
        path.write_text('[[group]]\nname = "Frontend"\nsession = "studio"\n')
        return path

    def test_mode_kovan_desk_groups_teams_toml_l35(self):
        groups = self.groups_file()
        dry = self.cli("-S", self.sock, "desk", "--groups", str(groups), "--dry-run")
        self.assertIn(f"--groups {groups}", dry.stdout)
        self.assertIn("KOVAN Home (desk rail) (read only)", dry.stdout)
        own = json.loads(self.kovan("-S", self.sock, "home", "--groups", str(groups), "--json").stdout)
        source = KovanSource([str(KOVAN), "-S", self.sock], str(groups))
        os.environ.update(self.env)
        self.assertEqual(source("home"), own, "the grouped rail reads KOVAN's own grouping JSON")

    def test_mode_kovan_desk_machines_machines_toml_l36(self):
        other = str(self.dir / "o")
        self.addCleanup(subprocess.run, [self.core, "-S", other, "kill-server"], env=self.env, capture_output=True)
        self.assertEqual(self.kovan("-S", other, "start", "--detach", "remote").returncode, 0)
        file = self.dir / "m.toml"
        file.write_text(f'[[machine]]\nname = "mine"\nsocket = "{self.sock}"\ninput = true\n\n'
                        f'[[machine]]\nname = "watch"\nsocket = "{other}"\n\n'
                        f'[[machine]]\nname = "gone"\nsocket = "{self.dir / "missing"}"\n')
        dry = self.cli("desk", "--machines", str(file), "--dry-run")
        self.assertIn(f"--desk-machines {file}", dry.stdout)
        self.assertEqual(self.cli("-S", self.sock, "desk", "--machines", str(file)).returncode, 2)
        page, url, config = self.desk_page(cl.Target(socket=self.sock), str(file))
        self.assertEqual(config["inputs"], {"mine": True, "watch": False, "gone": False})
        self.assertIn("watch · Host · RO", page)
        self.assertIn("SHELL %", page, "a row you can only watch ends with %")
        self.assertIn("gone · Host", page)
        self.assertIn("OFFLINE", page, "an unreachable machine stays listed")
        self.assertNotIn("mine · Host · RO", page)
        self.assert_read_only(page, url)

    def test_mode_kovan_s_socket_desk_groups_file_monitor_l37(self):
        groups = self.groups_file()
        dry = self.cli("-S", self.sock, "desk", "--groups", str(groups), "--monitor", "--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertNotIn("-CC", dry.stdout, "the monitor attaches nothing")
        self.assertIn("(read only)", dry.stdout)
        for bad in (("--monitor",), ("--groups", str(groups), "--monitor", "-x")):
            self.assertEqual(self.cli("-S", self.sock, "desk", *bad).returncode, 2, bad)
        self.assertEqual(self.cli("-L", "kovan", "desk", "--groups", str(groups), "--monitor").returncode, 2,
                         "the monitor needs -S, as kovan desk")


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class DeskFile(unittest.TestCase):
    """The #219 read's LATER items: a managed socket is never shown writable, one file per route (no directory left per
    start), and a socket path is written as an escaped TOML string."""

    def setUp(self):
        self.dir = private_dir("kdf-")
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_STATE_HOME": str(self.dir / "state"), "LANG": "C.UTF-8"}
        old = dict(os.environ)
        os.environ.clear()
        os.environ.update(self.env)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(old)))
        self.core = cl.checked_core(KOVAN)

    def test_a_managed_local_socket_is_shown_read_only(self):
        file = self.dir / "m.toml"
        file.write_text(f'[[machine]]\nname = "mine"\nsocket = "{self.dir / "s"}"\ninput = true\n')
        self.assertEqual(toolbelt.desk_config(cl.Target(), KOVAN, self.core, str(file))["inputs"], {"mine": True})
        os.environ["KOVAN_ACTIVITY_FILE"] = str(self.dir / "feed")
        self.assertEqual(toolbelt.desk_config(cl.Target(), KOVAN, self.core, str(file))["inputs"], {"mine": False},
                         "an activity feed makes the socket monitor only, so the rail shows RO and %")

    def test_one_server_is_judged_by_its_own_route_and_without_the_configuration_document(self):
        """The kovan here is a script that knows no `--config`, as 0.9.0-alpha.2: the file is the front end's own."""
        old = self.dir / "inst/bin/kovan"
        feed = self.dir / "inst/lib/kovan/activity.toml"
        for path, text in ((old, "#!/bin/sh\necho 'kovan: see kovan --help for machine commands' >&2\nexit 1\n"),
                           (feed, "")):
            path.parent.mkdir(parents=True)
            path.write_text(text)
        old.chmod(0o755)
        lab, own = cl.Target(server="lab"), cl.Target(socket=str(self.dir / "own.sock"))
        for server in ("lab", cl.DEFAULT_SERVER):       # a server that does not answer counts as managed
            tmux = [str(self.core), "-f", "/dev/null", "-L", server]
            self.addCleanup(subprocess.run, [*tmux, "kill-server"], env=self.env, capture_output=True)
            subprocess.run([*tmux, "new-session", "-d", "-s", "studio"], env=self.env, check=True, timeout=30)
        for managed in (lab, own):
            feed.write_text(f'socket = "{cl.socket_path(self.core, managed)}"\nfile = "/x/activity.json"\n')
            for target in (lab, own, cl.Target()):
                with self.subTest(managed=managed, target=target):
                    inputs = toolbelt.desk_config(target, old, self.core, None)["inputs"]
                    self.assertEqual(list(inputs.values()), [target != managed], "only the managed server is read only")

    def test_one_file_per_route_and_the_socket_path_escaped(self):
        odd = self.dir / 'with "quote" and \\ back'
        odd.mkdir(mode=0o700)
        target = cl.Target(socket=str(odd / "s"))
        first = toolbelt.desk_config(target, KOVAN, self.core, None)["file"]
        second = toolbelt.desk_config(target, KOVAN, self.core, None)["file"]
        self.assertEqual(first, second, "the same route reuses its file")
        state = self.dir / "state" / "kovan-iterm2"
        self.assertEqual(sorted(p.name for p in state.iterdir()), [Path(first).name], "nothing left behind per start")
        self.assertEqual(oct(state.stat().st_mode & 0o777), "0o700")
        self.assertEqual(oct(Path(first).stat().st_mode & 0o777), "0o600")
        self.assertEqual(mm.load(first, KOVAN)[0].socket, str(odd / "s"), "the quote and backslash survive as data")
        for route in (target, cl.Target(server="lab"), cl.Target()):
            config = toolbelt.desk_config(route, KOVAN, self.core, None)
            read = mm.load(config["file"], KOVAN)
            self.assertEqual((config["inputs"], config["kinds"]),
                             ({m.name: m.input for m in read}, {m.name: "local" for m in read}),
                             "what the front end holds for its own file is what KOVAN reads in it")
        other = toolbelt.desk_config(cl.Target(server="kovan"), KOVAN, self.core, None)["file"]
        self.assertNotEqual(other, first)
        os.chmod(state, 0o755)
        with self.assertRaises(cl.LinkError):
            toolbelt.desk_config(target, KOVAN, self.core, None)
