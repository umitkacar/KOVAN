"""Fleet view (`kovan fleet HOST=FILE... --html`, cli.md `fleet`): KOVAN's own offline, script-free page is served as an
optional Toolbelt view, only with its source and only when it carries KOVAN's strict policy and no script."""
from __future__ import annotations

import json
import re
import subprocess
import unittest
from urllib.error import HTTPError
from urllib.request import urlopen

from kovan_iterm2 import core_link as cl
from kovan_iterm2.server import FleetSource, ViewServer, render_fleet_page
from tests.test_core_link import installed_kovan, private_dir

KOVAN = installed_kovan()


def _has_fleet_html(kovan) -> bool:
    if kovan is None:
        return False
    out = subprocess.run([str(kovan), "fleet", "--help"], capture_output=True, text=True, timeout=10, check=False)
    return "--html" in out.stdout + out.stderr


class PageRule(unittest.TestCase):
    PAGE = ('<!doctype html><html lang="en"><meta charset="utf-8">\n'
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n"
            "<title>KOVAN · Inbox snapshots</title><body>ok</body></html>")

    def test_kovans_page_is_served_as_it_is(self):
        self.assertEqual(render_fleet_page(self.PAGE), self.PAGE)

    def test_a_page_without_the_policy_or_with_script_is_refused(self):
        for bad in (self.PAGE.replace("default-src 'none'", "default-src *"),
                    self.PAGE.replace("ok", "<script>alert(1)</script>"),
                    self.PAGE.replace("<body>", '<body onload="x()">'),
                    self.PAGE.replace("ok", '<a href="javascript:x()">x</a>'),
                    self.PAGE[len("<!doctype html>"):], b"<!doctype html>", None):
            with self.subTest(bad=str(bad)[:40]), self.assertRaises(ValueError):
                render_fleet_page(bad)

    def test_fleet_arguments_are_checked(self):
        for pairs in ([], ["a=/x"] * 65, ["a=relative.json"], ["bad host=/x"], ["nofile"]):
            with self.subTest(pairs=pairs[:2]), self.assertRaises(ValueError):
                FleetSource("/bin/kovan", pairs)

    def test_fleet_is_offered_only_with_its_source(self):
        plain = ViewServer(lambda name: [], lambda pane: True)
        fleet = ViewServer(lambda name: [], lambda pane: True, fleet_source=lambda: self.PAGE)
        self.assertNotIn("fleet", [v.name for v in plain.available_views()])
        self.assertEqual([v.name for v in fleet.available_views()][-1], "fleet")


@unittest.skipUnless(_has_fleet_html(KOVAN), "NOT RUN: no installed kovan with `fleet --html` on PATH")
class FleetLive(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("kfl-")
        self.socket = str(self.dir / "s")
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        core = str(cl.checked_core(KOVAN))
        self.addCleanup(subprocess.run, [core, "-S", self.socket, "kill-server"], env=self.env, capture_output=True,
                        check=False)
        subprocess.run([str(KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env,
                       capture_output=True, timeout=30, check=True)
        snapshot = subprocess.run([str(KOVAN), "-S", self.socket, "inbox", "--all", "--json"], env=self.env,
                                  capture_output=True, text=True, timeout=30, check=False)
        self.studio = self.dir / "studio.json"
        self.studio.write_text(snapshot.stdout)

    def serve(self, source):
        server = ViewServer(lambda name: [], lambda pane: True, fleet_source=source, port=0)
        self.addCleanup(server.stop)
        server.start()
        return server

    def get(self, server):
        with urlopen(server.url("fleet"), timeout=20) as response:
            return response.status, response.read().decode("utf-8")

    def test_verb_fleet_l327(self):
        pairs = [f"studio={self.studio}"]
        status, body = self.get(self.serve(FleetSource(str(KOVAN), pairs)))
        direct = subprocess.run([str(KOVAN), "fleet", *pairs, "--html"], env=self.env, capture_output=True,
                                text=True, timeout=30, check=False)
        self.assertEqual(status, 200)
        clock = re.compile(r"[0-9]{13} Unix ms")                   # the page states when it was rendered
        self.assertEqual(clock.sub("T", body), clock.sub("T", direct.stdout))   # KOVAN's page, unchanged
        self.assertIn("studio", body)
        self.assertNotIn("<script", body.lower())

    def test_an_incomplete_snapshot_is_still_shown(self):
        data = json.loads(self.studio.read_text())
        data["complete"] = False
        partial = self.dir / "partial.json"
        partial.write_text(json.dumps(data))
        status, body = self.get(self.serve(FleetSource(str(KOVAN), [f"partial={partial}"])))
        self.assertEqual(status, 200)
        self.assertIn("partial", body)

    def test_a_server_without_fleet_answers_404(self):
        server = ViewServer(lambda name: [], lambda pane: True, port=0)
        self.addCleanup(server.stop)
        server.start()
        with self.assertRaises(HTTPError) as caught:
            urlopen(server.url("fleet"), timeout=10)
        self.assertEqual(caught.exception.code, 404)
        caught.exception.close()
