"""machines: KOVAN's machines-file rules, the per-machine control-mode command, and the remote core probe.

The probe runs the real `test -x` on a temporary tree laid out like the remote host (the ssh hop itself is not run here:
`local_probe` executes the command after the host argument, which is exactly what ssh would run there)."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))

from kovan_iterm2 import machines as mm  # noqa: E402
from kovan_iterm2.core_link import LinkError  # noqa: E402


def write(path, text):
    path.write_text(text)
    return path


def local_probe(argv, **kwargs):
    """Run what ssh would run on the remote side: everything after the host argument."""
    command = argv[argv.index("--") + 2:]
    return subprocess.run(command, **kwargs)


class Load(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="km-"))
        os.chmod(self.root, 0o700)

    def load(self, text):
        return mm.load(write(self.root / "machines.toml", text))

    def test_the_documented_example_loads(self):
        machines = self.load(f"""
[[machine]]
input = true
name = "local"
socket = "{self.root}/local.sock"

[[machine]]
name = "east"
ssh = "lab-east"
server = "qa-east-01"
program = "/opt/lab/bin/kovan"
""")
        self.assertEqual([(m.name, m.input) for m in machines], [("local", True), ("east", False)])
        self.assertEqual(machines[1].server_name(), "qa-east-01")

    def test_kovan_refusals(self):
        one = '[[machine]]\nname = "a"\n'
        cases = {
            "no machine": 'title = "x"\n',
            "extra top-level key": one + 'other = 1\n',
            "unknown machine key": '[[machine]]\nname = "a"\ncolor = "red"\n',
            "missing name": '[[machine]]\nssh = "h"\n',
            "input not a bool": '[[machine]]\nname = "a"\ninput = "yes"\n',
            "bad name": '[[machine]]\nname = "a b"\n',
            "bad server": '[[machine]]\nname = "a"\nserver = "-x"\n',
            "duplicate name, any case": one + '[[machine]]\nname = "A"\nssh = "h"\n',
            "duplicate route": '[[machine]]\nname = "a"\n[[machine]]\nname = "b"\n',
            "operator without input": '[[machine]]\nname = "a"\noperator = true\n',
            "bad host": '[[machine]]\nname = "a"\nssh = "-oProxyCommand=x"\n',
            "program without ssh": '[[machine]]\nname = "a"\nprogram = "/opt/bin/kovan"\n',
            "relative program": '[[machine]]\nname = "a"\nssh = "h"\nprogram = "bin/kovan"\n',
            "program not kovan": '[[machine]]\nname = "a"\nssh = "h"\nprogram = "/opt/bin/sh"\n',
            "program with ..": '[[machine]]\nname = "a"\nssh = "h"\nprogram = "/opt/../bin/kovan"\n',
            "socket with ssh": '[[machine]]\nname = "a"\nssh = "h"\nsocket = "/tmp/s"\n',
            "socket with server": '[[machine]]\nname = "a"\nserver = "x"\nsocket = "/tmp/s"\n',
            "relative socket": '[[machine]]\nname = "a"\nsocket = "s"\n',
            "seventeen machines": "".join(f'[[machine]]\nname = "m{i}"\nserver = "s{i}"\n' for i in range(17)),
            "not TOML": "[[machine\n",
        }
        for name, text in cases.items():
            with self.subTest(case=name), self.assertRaises(LinkError):
                self.load(text)

    def test_file_rules(self):
        with self.assertRaises(LinkError):
            mm.load(write(self.root / "big.toml", "#" * (mm.LIMIT + 1)))
        (self.root / "dir.toml").mkdir()
        with self.assertRaises(LinkError):
            mm.load(self.root / "dir.toml")

    def test_host_rule(self):
        for good in ("lab-east", "ops@lab.example", "10.0.0.1"):
            self.assertTrue(mm.host_name(good), good)
        for bad in ("", "-x", "a@b@c", "a b", "a;b", ".hidden", "x" * 255):
            self.assertFalse(mm.host_name(bad), bad)


class Commands(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="km-cmd-"))
        os.chmod(self.root, 0o700)
        self.env_before = os.environ.pop("KOVAN_SSH_CONFIG", None)
        self.addCleanup(self.restore)

    def restore(self):
        os.environ.pop("KOVAN_SSH_CONFIG", None)
        if self.env_before is not None:
            os.environ["KOVAN_SSH_CONFIG"] = self.env_before

    def remote_tree(self, program):
        """Lay out a 'remote' kovan and its core under self.root; return the program path as the file names it."""
        target = self.root / program.lstrip("/")
        target.parent.mkdir(parents=True)
        target.write_text("")
        return str(target)

    def test_local_machines_use_the_local_core_and_honour_input(self):
        sock = mm.Machine(name="local", socket="/s/x.sock", input=True)
        named = mm.Machine(name="lab", server="lab")
        self.assertEqual(mm.machine_argv(sock, "/core/tmux"),
                         ["/core/tmux", "-S", "/s/x.sock", "-CC", "attach-session"])
        self.assertEqual(mm.machine_argv(named, "/core/tmux", "main"),
                         ["/core/tmux", "-L", "lab", "-CC", "attach-session", "-t", "main", "-r"])

    def test_remote_bin_layout_probes_lib_kovan_tmux(self):
        program = self.remote_tree("/opt/lab/bin/kovan")
        core = Path(program).parent.parent / "lib/kovan/tmux"
        core.parent.mkdir(parents=True)
        core.write_text("#!/bin/sh\n")
        core.chmod(0o755)
        m = mm.Machine(name="east", ssh="lab-east", server="qa-east-01", program=program, input=True)
        argv = mm.machine_argv(m, "", run=local_probe)
        self.assertEqual(argv[:2], ["ssh", "-tt"])
        self.assertEqual(argv[2:10], mm.SSH_OPTIONS)
        self.assertEqual(argv[10:12], ["--", "lab-east"])
        self.assertEqual(argv[12:], [str(core), "-L", "qa-east-01", "-CC", "attach-session"])

    def test_remote_checkout_layout_falls_back_and_read_only_without_input(self):
        program = self.remote_tree("/srv/kovan/release/kovan")
        above = Path(program).parent.parent / "core/tmux"
        above.parent.mkdir(parents=True)
        above.write_text("#!/bin/sh\n")
        above.chmod(0o755)
        m = mm.Machine(name="west", ssh="lab-west", program=program)
        argv = mm.machine_argv(m, "", "main", run=local_probe)
        self.assertEqual(argv[12:], [str(above), "-L", "kovan", "-CC", "attach-session", "-t", "main", "-r"])

    def test_remote_without_program_or_core_is_refused(self):
        with self.assertRaises(LinkError) as caught:
            mm.machine_argv(mm.Machine(name="x", ssh="h"), "", run=local_probe)
        self.assertIn("program", str(caught.exception))
        program = self.remote_tree("/opt/empty/bin/kovan")
        with self.assertRaises(LinkError):
            mm.machine_argv(mm.Machine(name="y", ssh="h", program=program), "", run=local_probe)

    def test_ssh_config_is_honoured_like_kovan(self):
        config = write(self.root / "ssh_config", "")
        os.environ["KOVAN_SSH_CONFIG"] = str(config)
        self.assertEqual(mm.ssh_prefix("h", tty=True)[:3], ["ssh", "-F", str(config)])
        os.environ["KOVAN_SSH_CONFIG"] = "relative"
        with self.assertRaises(LinkError):
            mm.ssh_prefix("h", tty=True)

    def test_dry_run_lists_one_window_per_machine(self):
        cfg = write(self.root / "m.toml", f'[[machine]]\nname = "local"\ninput = true\nsocket = "{self.root}/s"\n'
                                          '[[machine]]\nname = "lab"\nserver = "lab"\n')
        kovan = self.root / "inst/bin/kovan"
        kovan.parent.mkdir(parents=True)
        kovan.write_text("#!/bin/sh\n")
        kovan.chmod(0o755)
        core = self.root / "inst/lib/kovan/tmux"
        core.parent.mkdir(parents=True)
        core.write_text("#!/bin/sh\n")
        core.chmod(0o755)
        run = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.machines", str(cfg), "--kovan", str(kovan),
                              "--dry-run"], capture_output=True, text=True, cwd=HERE, timeout=20,
                             env={"PATH": "/usr/bin:/bin", "HOME": str(self.root), "PYTHONPATH": str(HERE)})
        self.assertEqual(run.returncode, 0, run.stderr)
        lines = run.stdout.splitlines()
        self.assertEqual([line.split("\t")[:2] for line in lines], [["local", "input"], ["lab", "read-only"]])
        self.assertTrue(lines[1].endswith(f"{core} -L lab -CC attach-session -r"))


if __name__ == "__main__":
    unittest.main()
