"""kovan-iterm2's single entry point against the installed KOVAN (no stand-ins).

Every test runs the CLI as a separate process with its own HOME, its own TMUX_TMPDIR (so `-L` servers live in a
private directory) and its own socket; the user's tmux servers are never touched. Passed-through verbs are compared
with the same call made to kovan directly.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import time
import unittest
from pathlib import Path

from kovan_iterm2 import __version__
from kovan_iterm2 import core_link as cl
from tests.test_core_link import installed_kovan, private_dir

HERE = Path(__file__).resolve().parents[1]
KOVAN = installed_kovan()


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class Cli(unittest.TestCase):
    def setUp(self):
        self.dir = private_dir("kcli-")
        self.socket = str(self.dir / "s")
        self.core = str(cl.checked_core(KOVAN))
        self.env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir), "TMUX_TMPDIR": str(self.dir),
                    "XDG_RUNTIME_DIR": str(self.dir), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.addCleanup(self.core_cmd, "-S", self.socket, "kill-server")

    def core_cmd(self, *args):
        return subprocess.run([self.core, *args], env=self.env, capture_output=True, text=True, timeout=10)

    def cli(self, *args, stdin=None):
        return subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE, env=self.env,
                              input=stdin, capture_output=True, text=True, timeout=60)

    def kovan(self, *args, stdin=None):
        return subprocess.run([str(KOVAN), *args], env=self.env, input=stdin, capture_output=True, text=True,
                              timeout=60)

    def started(self, name="t1"):
        out = self.cli("-S", self.socket, "start", name, "--no-attach")
        self.assertEqual(out.returncode, 0, out.stderr)
        return out

    # ------------------------------------------------------------------ verbs that open iTerm2
    def test_verb_start_l143(self):
        out = self.started("t1")
        self.assertEqual(self.core_cmd("-S", self.socket, "has-session", "-t", "=t1").returncode, 0)
        self.assertIn(self.core, out.stdout)                 # the core next to kovan, never PATH tmux
        self.assertIn(self.socket, out.stdout)
        self.assertIn("=t1", out.stdout)                     # exact session name, no prefix match
        self.assertIn("-CC", out.stdout)
        dry = self.cli("-S", self.socket, "start", "t2", "--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertIn("start --detach t2", dry.stdout)
        self.assertNotEqual(self.core_cmd("-S", self.socket, "has-session", "-t", "=t2").returncode, 0,
                            "--dry-run must not create the session")
        self.assertEqual(self.cli("-S", self.socket, "-t", "t1", "start", "x").returncode, 2)
        self.assertEqual(self.cli("-S", self.socket, "start", "bad name").returncode, 2)

    def test_verb_demo_l162(self):
        self.addCleanup(self.core_cmd, "-L", "kovan-demo", "kill-server")
        out = self.cli("demo", "--no-attach")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertEqual(self.core_cmd("-L", "kovan-demo", "has-session", "-t", "=demo").returncode, 0)
        self.assertIn("kovan-demo", out.stdout)
        self.assertIn("=demo", out.stdout)
        self.assertTrue((self.dir / f"tmux-{os.getuid()}" / "kovan-demo").exists(),
                        "the demo server must live under the test's own TMUX_TMPDIR")
        self.assertEqual(self.cli("-L", "x", "demo").returncode, 2)

    # ------------------------------------------------------------------ verbs passed through to kovan
    def test_verb_list_l193(self):
        self.started("t1")
        mine = self.cli("-S", self.socket, "list")
        theirs = self.kovan("-S", self.socket, "list")
        self.assertEqual(mine.returncode, theirs.returncode)
        self.assertEqual(self.ids_states(mine.stdout), self.ids_states(theirs.stdout))
        self.assertTrue(self.ids_states(mine.stdout), "the started session has panes")

    def test_verb_classify_l206(self):
        screen = "Claude Code\n\n> \n? for shortcuts\n"
        mine = self.cli("classify", "--agent", "claude", stdin=screen)
        theirs = self.kovan("classify", "--agent", "claude", stdin=screen)
        self.assertEqual((mine.returncode, mine.stdout), (theirs.returncode, theirs.stdout))

    def test_verb_report_l219(self):
        mine = self.cli("report", "codex", "working")
        theirs = self.kovan("report", "codex", "working")
        self.assertEqual((mine.returncode, mine.stdout), (theirs.returncode, theirs.stdout))

    def test_verb_preview_passes_through(self):
        # KOVAN J3: `kovan -S SOCKET -t SESSION preview %ID --json` is read only; the front end passes it unchanged.
        # The verb's own usage line, not the word: an older kovan's help says "previews" on the home line.
        if "preview %ID" not in self.kovan("--help").stdout:
            self.skipTest("NOT RUN: this kovan has no preview verb (KOVAN J3)")
        self.started("t1")
        pane = self.ids_states(self.kovan("-S", self.socket, "-t", "t1", "list").stdout)[0][0]
        args = ("-S", self.socket, "-t", "t1", "preview", pane, "--json", "--lines", "3")
        mine, theirs = self.cli(*args), self.kovan(*args)
        self.assertEqual(mine.returncode, theirs.returncode, mine.stderr)
        self.assertEqual(json.loads(mine.stdout)["pane"], json.loads(theirs.stdout)["pane"])
        self.assertEqual(self.cli("-S", self.socket, "-t", "t1", "preview", "%999999", "--json").returncode,
                         self.kovan("-S", self.socket, "-t", "t1", "preview", "%999999", "--json").returncode,
                         "a missing pane fails exactly as KOVAN fails")

    def test_verb_snapshot_l74(self):
        # docs/json-api.md `snapshot` (PARITY 175): read only, no consumer in the front end, so it passes through
        # unchanged. Compared by schema version and by the set of pane pins (times differ between two reads).
        if "snapshot" not in self.kovan("--help").stdout:
            self.skipTest("NOT RUN: this kovan has no snapshot verb")
        self.started("t1")
        mine, theirs = self.cli("-S", self.socket, "snapshot"), self.kovan("-S", self.socket, "snapshot")
        self.assertEqual(mine.returncode, theirs.returncode, mine.stderr)
        a, b = json.loads(mine.stdout), json.loads(theirs.stdout)
        self.assertEqual((a["version"], b["version"]), (1, 1))
        pins = lambda doc: sorted(json.dumps(p["pin"], sort_keys=True) for p in doc["panes"])
        self.assertTrue(pins(b), "the started session has panes")
        self.assertEqual(pins(a), pins(b))

    def test_verb_timeline_l121(self):
        # docs/json-api.md `timeline` (PARITY 176): read only, no consumer in the front end, so it passes through.
        if "timeline" not in self.kovan("--help").stdout:
            self.skipTest("NOT RUN: this kovan has no timeline verb")
        self.started("t1")
        pin = json.loads(self.kovan("-S", self.socket, "snapshot").stdout)["panes"][0]["pin"]
        encoded = ".".join(str(pin[k]) for k in ("server", "started", "session", "window", "pane", "pid"))
        mine = self.cli("-S", self.socket, "timeline", encoded)
        theirs = self.kovan("-S", self.socket, "timeline", encoded)
        self.assertEqual(mine.returncode, theirs.returncode, mine.stderr)
        if theirs.returncode == 0:
            a, b = json.loads(mine.stdout), json.loads(theirs.stdout)
            self.assertEqual((a["version"], a["pin"]), (b["version"], b["pin"]))
            self.assertTrue(a["segments"], "at least one segment")
        gone = "1.1.1.1.999999.1"
        self.assertEqual(self.cli("-S", self.socket, "timeline", gone).returncode,
                         self.kovan("-S", self.socket, "timeline", gone).returncode,
                         "a pin that is gone fails exactly as KOVAN fails")

    # What Codex shows when it starts in a new folder: a made-up screen, as in KOVAN's own tests/questions.
    CODEX_ASKS = (
        "  Folder access\n"
        "  /home/someone/projects/garden\n"
        "\n"
        "  Trust this folder? Codex can read, edit, and run files here, subject to your\n"
        "  permission settings. Continue only if you trust these files.\n"
        "\n"
        "› 1. Trust and continue\n"
        "  2. Go back\n"
        "\n"
        "  enter continue · esc back · ^c quit\n"
    )

    def test_verb_question_l258(self):
        # docs/json-api.md `question`: read only, no consumer in the front end, so it passes through unchanged.
        if "] question PIN" not in self.kovan("--help").stdout:
            self.skipTest("NOT RUN: this kovan has no question verb")
        self.started("t1")
        agent, screen, script = self.dir / "codex", self.dir / "screen.txt", self.dir / "agent.sh"
        shutil.copyfile("/bin/bash", agent)              # a stand-in with the name of the program
        agent.chmod(0o755)
        if sys.platform == "darwin":                     # macOS ends a copy of its own bash; signed again it runs
            subprocess.run(["codesign", "-s", "-", "-f", str(agent)], capture_output=True, check=True, timeout=30)
        screen.write_text(self.CODEX_ASKS, encoding="utf-8")
        script.write_text(f"stty -echo; printf '\\033[H\\033[2J'; printf '%s' \"$(cat '{screen}')\"; while read -r _; do :; done\n")
        made = self.core_cmd("-S", self.socket, "new-window", "-d", "-P", "-F", "#{pane_id}", "-t", "=t1:", f"'{agent}' '{script}'")
        self.assertEqual(made.returncode, 0, made.stderr)

        def pin(pane):
            found = [p["pin"] for p in json.loads(self.kovan("-S", self.socket, "snapshot").stdout)["panes"]
                     if p["pin"]["pane"] == int(pane.lstrip("%"))]
            return ".".join(str(found[0][k]) for k in ("server", "started", "session", "window", "pane", "pid"))

        asks = pin(made.stdout.strip())
        for _ in range(100):
            theirs = self.kovan("-S", self.socket, "question", asks)
            if theirs.returncode == 0 and json.loads(theirs.stdout).get("question"):
                break
            time.sleep(0.05)
        a, b = json.loads(self.cli("-S", self.socket, "question", asks).stdout), json.loads(theirs.stdout)
        self.assertEqual((a.pop("captured_ms") > 0, b.pop("captured_ms") > 0), (True, True))
        self.assertEqual(a, b, "the front end adds nothing and leaves nothing out")
        self.assertEqual(a["version"], 1)
        self.assertGreaterEqual(len(a["question"]["choices"]), 2)
        shell = pin(self.ids_states(self.kovan("-S", self.socket, "-t", "t1", "list").stdout)[0][0])
        for other in (shell, "1.1.1.1.999999.1"):
            mine, theirs = self.cli("-S", self.socket, "question", other), self.kovan("-S", self.socket, "question", other)
            self.assertEqual((mine.returncode, mine.stdout), (theirs.returncode, theirs.stdout), "no agent, or gone: as KOVAN")
            self.assertEqual((mine.returncode, mine.stdout), (1, ""))

    def test_verb_hook_l305(self):
        # docs/cli.md `hook`: it prints settings that name KOVAN itself, or takes one document of an agent and is silent.
        for args in (("--print", "claude"), ("--print", "codex"), ("--print", "nobody"), ()):
            mine, theirs = self.cli("hook", *args), self.kovan("hook", *args)
            self.assertEqual((mine.returncode, mine.stdout, mine.stderr), (theirs.returncode, theirs.stdout, theirs.stderr), args)
        mine = self.cli("hook", "--print", "claude")
        self.assertEqual(mine.returncode, 0, mine.stderr)
        self.assertIn("hooks", json.loads(mine.stdout))
        self.assertNotIn("kovan-iterm2", mine.stdout, "an agent waits for its hooks: they call KOVAN, not the front end")

    def test_verb_wait_l265(self):
        self.started("t1")
        pane = self.ids_states(self.kovan("-S", self.socket, "-t", "t1", "list").stdout)[0][0]
        args = ("wait", pane, "--until", "working,blocked,idle,done,down,unknown", "--timeout-ms", "800", "--json")
        mine = self.cli("-S", self.socket, "-t", "t1", *args)
        theirs = self.kovan("-S", self.socket, "-t", "t1", *args)
        self.assertEqual(mine.returncode, theirs.returncode, mine.stderr)
        self.assertEqual(json.loads(mine.stdout)["id"], json.loads(theirs.stdout)["id"])

    def test_global_flags_pass_through(self):
        self.started("t1")
        mine = self.cli("-S", self.socket, "-t", "t1", "list")
        theirs = self.kovan("-S", self.socket, "-t", "t1", "list")
        self.assertEqual(self.ids_states(mine.stdout), self.ids_states(theirs.stdout))
        attach = self.cli("-t", "t1", "-S", self.socket, "open", "--dry-run")   # any order in, KOVAN's order out
        self.assertEqual(attach.returncode, 0, attach.stderr)
        self.assertIn(self.socket, attach.stdout)
        self.assertIn("=t1", attach.stdout)
        self.assertEqual(self.cli("-L", "a", "-S", self.socket, "list").returncode, 2)
        self.assertEqual(self.cli("-S", self.socket, "-S", self.socket, "list").returncode, 2)
        self.assertEqual(self.cli("-t", "a b", "list").returncode, 2)

    # ------------------------------------------------------------------ version and help
    def test_version_l565(self):
        out = self.cli("--version")
        self.assertEqual(out.returncode, 0, out.stderr)
        lines = out.stdout.splitlines()
        self.assertEqual(lines[0], f"kovan-iterm2 {__version__}")
        self.assertEqual(lines[1], self.kovan("--version").stdout.strip())

    def test_help_l566(self):
        out = self.cli("--help")
        self.assertEqual(out.returncode, 0)
        self.assertIn("kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION]", out.stdout)
        self.assertEqual(self.cli().returncode, 2)
        self.assertEqual(self.cli("nonsense").returncode, 2)

    @staticmethod
    def ids_states(text):
        data = json.loads(text)
        panes = data if isinstance(data, list) else data.get("panes", [])
        return sorted((p["id"], p["state"]) for p in panes)


class ASlowKovan(unittest.TestCase):
    def test_no_answer_in_time_is_a_sentence_and_not_a_traceback(self):
        import contextlib
        import io
        import os
        import subprocess
        import tempfile
        from pathlib import Path

        from kovan_iterm2 import cli
        real = subprocess.run
        with tempfile.TemporaryDirectory() as base:
            slow = Path(base) / "kovan"
            slow.write_text("#!/bin/sh\nexec sleep 20\n")
            os.chmod(slow, 0o755)
            subprocess.run = lambda *a, **k: real(*a, **{**k, "timeout": 0.2})     # the real child, a shorter wait
            try:
                for argv, word in ((["roster"], "did not answer"), (["check-up"], "did not answer"),
                                   (["transfer", "f", "a", "b", "--id", "r1", "--note", "n"], "may have been stored")):
                    err = io.StringIO()
                    with self.subTest(verb=argv[0]), contextlib.redirect_stderr(err):
                        self.assertEqual(cli.main(["--kovan", str(slow), *argv]), 1)
                        self.assertIn(word, err.getvalue())
            finally:
                subprocess.run = real


if __name__ == "__main__":
    unittest.main()
