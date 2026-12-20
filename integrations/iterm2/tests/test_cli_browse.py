"""`kovan-iterm2 browse URL`: KOVAN's browse rule, then the person's default macOS browser (row 28). The rule is compared
with KOVAN's own src/browser.py allowed_url on one table; `open` is recorded, never run, so no browser opens."""
from __future__ import annotations

import importlib.util
import subprocess
import sys
import unittest
from pathlib import Path

from kovan_iterm2 import cli

HERE = Path(__file__).resolve().parents[1]
KOVAN_BROWSER = HERE.parents[1] / "src" / "browser.py"

ACCEPT = ["https://example.org", "https://example.org:8443/a?b=c#d", "http://localhost:3000",
          "http://127.0.0.1:8080/x", "http://127.5.5.5/", "http://[::1]:9/"]
REFUSE = ["", "http://example.org", "ftp://example.org", "file:///etc/passwd", "javascript:alert(1)",
          "https://user@example.org", "https://user:pw@example.org", "https://a b.example", "https://x\\y",
          "https://example.org/\x07", "http://localhost:0", "-a", "--args", "https://", "http://[::1%25lo0]/",
          "http://10.0.0.1/", "https://example.org\n"]


def kovan_allowed_url():
    spec = importlib.util.spec_from_file_location("kovan_browser_rule", KOVAN_BROWSER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)              # the module only defines things at import; GTK loads in main()
    return module.allowed_url


class Rule(unittest.TestCase):
    def test_the_rule_accepts_https_and_loopback_http_only(self):
        for url in ACCEPT:
            with self.subTest(url=url):
                self.assertTrue(cli.allowed_url(url))
        for url in REFUSE:
            with self.subTest(url=url):
                self.assertFalse(cli.allowed_url(url))

    @unittest.skipUnless(KOVAN_BROWSER.is_file(), "NOT RUN: KOVAN's src/browser.py is not beside this checkout")
    def test_the_rule_is_kovans_rule(self):
        theirs = kovan_allowed_url()
        for url in ACCEPT + REFUSE:
            with self.subTest(url=url):
                self.assertEqual(cli.allowed_url(url), theirs(url))


class Browse(unittest.TestCase):
    def test_an_allowed_url_goes_to_open_as_argv(self):
        calls = []
        self.assertEqual(cli.browse(["https://example.org"], opener=lambda argv: calls.append(argv) or 0), 0)
        self.assertEqual(calls, [["/usr/bin/open", "https://example.org"]])

    def test_anything_else_is_refused_before_open(self):
        calls = []
        for rest in ([], ["http://example.org"], ["https://a.example", "https://b.example"], ["-a"]):
            with self.subTest(rest=rest):
                self.assertEqual(cli.browse(rest, opener=lambda argv: calls.append(argv) or 0), 2)
        self.assertEqual(calls, [])

    def test_the_cli_refuses_with_kovans_wording_and_takes_no_server_option(self):
        for args, wording in ((["browse", "ftp://example.org"], "HTTPS URL or loopback HTTP URL"),
                              (["-S", "/private/tmp/s", "browse", "https://example.org"], "no server or session")):
            with self.subTest(args=args):
                out = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE,
                                     env={"PATH": "/usr/bin:/bin"}, capture_output=True, text=True, timeout=30,
                                     check=False)
                self.assertEqual(out.returncode, 2)
                self.assertIn(wording, out.stderr)
