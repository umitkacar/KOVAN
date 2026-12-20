"""Home preview end to end: the installed kovan (with `preview --json`, J3) on a private server, the real KovanSource
and the real loopback ViewServer. Nothing is typed into a user's pane; the test types only into its own private one."""
from __future__ import annotations

import json
import subprocess
import time
import unittest
from urllib.request import urlopen

from kovan_iterm2 import core_link as cl
from kovan_iterm2.server import KovanSource, ViewServer
from tests.test_core_link import installed_kovan, private_dir

KOVAN = installed_kovan()


def _has_preview(kovan) -> bool:
    if kovan is None:
        return False
    out = subprocess.run([str(kovan), "preview", "--help"], capture_output=True, text=True, timeout=10, check=False)
    return out.returncode == 0 and "--lines" in out.stdout + out.stderr


@unittest.skipUnless(_has_preview(KOVAN), "NOT RUN: no installed kovan with `preview --json` (KOVAN J3) on PATH")
class HomePreviewLive(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("khp-")
        self.socket = str(self.dir / "s")
        self.core = str(cl.checked_core(KOVAN))
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(self.core_cmd, "kill-server")
        subprocess.run([str(KOVAN), "-S", self.socket, "start", "--detach", "studio"], env=self.env,
                       capture_output=True, timeout=30, check=True)
        self.core_cmd("split-window", "-t", "studio")
        groups = self.dir / "groups.toml"
        groups.write_text('[[group]]\nname = "Studio"\nsession = "studio"\n')
        self.source = KovanSource([str(KOVAN), "-S", self.socket], str(groups))
        self.first, self.second = [pane["id"] for pane in self.source("sidebar")][:2]   # ids as kovan lists them
        for pane, text in ((self.first, "first <pane> & ready"), (self.second, "second pane output")):
            self.core_cmd("send-keys", "-t", pane, f"printf '%s\\n' '{text}'", "Enter")
        self.wait_for(self.second, "second pane output")

    def core_cmd(self, *args):
        return subprocess.run([self.core, "-S", self.socket, *args], env=self.env, capture_output=True, text=True,
                              timeout=10, check=False)

    def wait_for(self, pane, text):
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if any(text in line for line in self.source.preview("studio", pane)["lines"]):
                return
            time.sleep(0.1)
        self.fail(f"{pane} never showed {text!r}")

    def serve(self, preview_source):
        server = ViewServer(self.source, lambda pane: True, preview_source=preview_source, port=0)
        self.addCleanup(server.stop)
        server.start()
        return server

    def get(self, server, query):
        with urlopen(server.url("home") + "?" + query, timeout=10) as response:
            return response.status, response.read().decode("utf-8")

    def test_preview_shows_the_selected_pane_escaped(self):
        status, body = self.get(self.serve(self.source.preview), "preview=1&at=0")
        self.assertEqual(status, 200)
        self.assertIn(f'<section class="preview" data-pane="{self.first}">', body)
        self.assertIn("first &lt;pane&gt; &amp; ready", body)
        self.assertNotIn("second pane output", body.split("</section>", 1)[0])

    def test_moving_previews_the_next_pane(self):
        status, body = self.get(self.serve(self.source.preview), "preview=1&at=1")
        self.assertEqual(status, 200)
        self.assertIn(f'data-pane="{self.second}"', body)
        self.assertIn("second pane output", body)

    def test_a_failed_preview_read_keeps_home_working(self):
        wrong = KovanSource([str(KOVAN), "-S", self.socket + "-missing"], None)
        status, body = self.get(self.serve(wrong.preview), "preview=1")
        self.assertEqual(status, 200)
        self.assertIn("Preview unavailable.", body)
        self.assertIn(f'name="pane" value="{self.first}"', body)          # the list still renders

    def test_without_preview_no_kovan_preview_runs(self):
        calls = []
        status, body = self.get(self.serve(lambda s, p: calls.append((s, p))), "at=0")
        self.assertEqual((status, calls), (200, []))
        self.assertIn('accesskey="p"', body)

    def test_preview_json_is_the_documented_shape(self):
        data = self.source.preview("studio", self.first)
        self.assertEqual(set(data), {"version", "pane", "lines", "truncated"})
        self.assertEqual((data["version"], data["pane"], data["truncated"]), (1, self.first, False))
        json.dumps(data)
