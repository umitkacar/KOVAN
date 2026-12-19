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


_TEMPS = []


def private_dir(prefix):
    """A 0700 temporary directory, removed when the module's tests end."""
    holder = tempfile.TemporaryDirectory(prefix=prefix)
    _TEMPS.append(holder)
    d = Path(holder.name)
    os.chmod(d, 0o700)
    return d


def tearDownModule():
    for holder in _TEMPS:
        holder.cleanup()


def write(path, text):
    path.write_text(text)
    return path


def local_probe(argv, **kwargs):
    """Run what ssh would run on the remote side: everything after the host argument."""
    command = argv[argv.index("--") + 2:]
    return subprocess.run(command, **kwargs)



class Load(unittest.TestCase):
    def setUp(self):
        self.root = private_dir("km-")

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
            "empty server": '[[machine]]\nname = "a"\nserver = ""\n',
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
        self.root = private_dir("km-cmd-")
        self.env_before = os.environ.pop("KOVAN_SSH_CONFIG", None)
        self.addCleanup(self.restore)

    def restore(self):
        os.environ.pop("KOVAN_SSH_CONFIG", None)
        if self.env_before is not None:
            os.environ["KOVAN_SSH_CONFIG"] = self.env_before

    def exe(self, relative, executable=True):
        path = self.root / relative.lstrip("/")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("#!/bin/sh\n")
        path.chmod(0o755 if executable else 0o644)
        return str(path)

    def test_local_machines_use_the_local_core_or_kovans_monitor(self):
        sock = mm.Machine(name="local", socket=str(self.root / "x.sock"), input=True)
        named = mm.Machine(name="lab", server="lab")
        self.assertEqual(mm.machine_argv(sock, "/i/bin/kovan", "/core/tmux"),
                         ["/core/tmux", "-f", "/dev/null", "-S", str(self.root / "x.sock"), "-CC", "attach-session"])
        self.assertEqual(mm.machine_argv(named, "/i/bin/kovan", "/core/tmux", "main"),
                         ["/i/bin/kovan", "-L", "lab", "desk"], "input = false opens KOVAN's read-only monitor")

    def test_a_local_socket_gets_the_full_socket_rule(self):
        shared = self.root / "shared"
        shared.mkdir()
        shared.chmod(0o777)
        with self.assertRaises(LinkError):
            mm.machine_argv(mm.Machine(name="l", socket=str(shared / "s"), input=True), "/k", "/c")

    def test_remote_bin_layout(self):
        program = self.exe("/opt/lab/bin/kovan")
        core = self.exe("/opt/lab/lib/kovan/tmux")
        m = mm.Machine(name="east", ssh="lab-east", server="qa-east-01", program=program, input=True)
        argv = mm.machine_argv(m, "", "", run=local_probe)
        self.assertEqual(argv, ["ssh", "-tt", "-o", "BatchMode=yes", "-o", "ConnectTimeout=4",
                                "-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2", "--", "lab-east",
                                core, "-f", "/dev/null", "-L", "qa-east-01", "-CC", "attach-session"])

    def test_remote_checkout_layout_follows_core_path_order(self):
        program = self.exe("/srv/kovan/release/kovan")
        above = self.exe("/srv/kovan/core/tmux")
        m = mm.Machine(name="west", ssh="lab-west", program=program, input=True)
        self.assertEqual(mm.machine_argv(m, "", "", "main", run=local_probe)[12:],
                         [above, "-f", "/dev/null", "-L", "kovan", "-CC", "attach-session", "-t", "=main"])
        self.exe("/srv/kovan/release/core/tmux", executable=False)      # beside wins, as in core_path, then fails
        with self.assertRaises(LinkError):
            mm.machine_argv(m, "", "", run=local_probe)

    def test_a_directory_is_not_a_core_and_the_program_must_exist(self):
        program = self.exe("/opt/d/bin/kovan")
        (self.root / "opt/d/lib/kovan/tmux").mkdir(parents=True)
        with self.assertRaises(LinkError):
            mm.machine_argv(mm.Machine(name="d", ssh="h", program=program, input=True), "", "", run=local_probe)
        missing = str(self.root / "opt/none/bin/kovan")
        with self.assertRaises(LinkError) as caught:
            mm.machine_argv(mm.Machine(name="n", ssh="h", program=missing, input=True), "", "", run=local_probe)
        self.assertIn("not an executable file", str(caught.exception))
        with self.assertRaises(LinkError) as caught:
            mm.machine_argv(mm.Machine(name="x", ssh="h", input=True), "", "", run=local_probe)
        self.assertIn("program", str(caught.exception))

    def test_an_unreachable_host_is_named_as_such(self):
        program = self.exe("/opt/u/bin/kovan")
        unreachable = lambda argv, **kw: subprocess.CompletedProcess(argv, 255)
        with self.assertRaises(LinkError) as caught:
            mm.machine_argv(mm.Machine(name="u", ssh="h", program=program, input=True), "", "", run=unreachable)
        self.assertIn("cannot reach", str(caught.exception))

    def test_a_remote_monitor_runs_the_remote_kovan_without_probing(self):
        m = mm.Machine(name="m", ssh="lab", program="/opt/lab/bin/kovan")
        never = lambda *a, **k: self.fail("a monitor needs no probe")
        self.assertEqual(mm.machine_argv(m, "", "", run=never)[12:], ["/opt/lab/bin/kovan", "-L", "kovan", "desk"])

    def test_a_managed_local_socket_gets_the_monitor_even_with_input(self):
        kovan = self.exe("/inst/bin/kovan")
        core = self.exe("/inst/lib/kovan/tmux")
        sock = str(self.root / "x.sock")
        m = mm.Machine(name="local", socket=sock, input=True)
        os.environ["KOVAN_ACTIVITY_FILE"] = "/x"
        self.addCleanup(os.environ.pop, "KOVAN_ACTIVITY_FILE", None)
        self.assertEqual(mm.machine_argv(m, kovan, core), [kovan, "-S", sock, "desk"])

    def test_a_managed_remote_gets_the_monitor_even_with_input(self):
        program = self.exe("/opt/lab/bin/kovan")
        self.exe("/opt/lab/lib/kovan/tmux")
        m = mm.Machine(name="east", ssh="lab-east", program=program, input=True)
        os.environ.pop("KOVAN_ACTIVITY_FILE", None)
        self.assertIn("-CC", mm.machine_argv(m, "", "", run=local_probe), "not managed: a control client")
        config = self.root / "opt/lab/lib/kovan/activity.toml"
        config.write_text("")                        # present on the remote side: monitor, without parsing it
        self.assertEqual(mm.machine_argv(m, "", "", run=local_probe)[12:], [program, "-L", "kovan", "desk"])
        config.unlink()
        os.environ["KOVAN_ACTIVITY_FILE"] = "/x"      # what `printenv` sees on the remote side (local here)
        self.addCleanup(os.environ.pop, "KOVAN_ACTIVITY_FILE", None)
        self.assertEqual(mm.machine_argv(m, "", "", run=local_probe)[12:], [program, "-L", "kovan", "desk"])

    def test_a_remote_probe_that_cannot_tell_counts_as_managed(self):
        # Only exit 1 means "absent". A missing printenv (127) or a failing test (2) cannot rule the feed out.
        program = self.exe("/opt/lab/bin/kovan")
        self.exe("/opt/lab/lib/kovan/tmux")
        m = mm.Machine(name="east", ssh="lab-east", program=program, input=True)
        os.environ.pop("KOVAN_ACTIVITY_FILE", None)

        def answering(printenv=None, activity=None):
            def run(argv, **kwargs):
                words = argv[argv.index("--") + 2:]
                if words[0] == "printenv" and printenv is not None:
                    return subprocess.CompletedProcess(argv, printenv)
                if words[:2] == ["test", "-e"] and activity is not None:
                    return subprocess.CompletedProcess(argv, activity)
                return local_probe(argv, **kwargs)
            return run

        monitor = [program, "-L", "kovan", "desk"]
        self.assertEqual(mm.machine_argv(m, "", "", run=answering(printenv=127))[12:], monitor)
        self.assertEqual(mm.machine_argv(m, "", "", run=answering(activity=2))[12:], monitor)
        self.assertIn("-CC", mm.machine_argv(m, "", "", run=answering(printenv=1, activity=1)), "both absent: control")

    def test_ssh_config_is_honoured_like_kovan(self):
        config = write(self.root / "ssh_config", "")
        os.environ["KOVAN_SSH_CONFIG"] = str(config)
        self.assertEqual(mm.ssh_prefix("h", tty=True)[:3], ["ssh", "-F", str(config)])
        for bad in ("relative", ""):
            os.environ["KOVAN_SSH_CONFIG"] = bad
            with self.subTest(bad=bad), self.assertRaises(LinkError):
                mm.ssh_prefix("h", tty=True)

    def test_dry_run_lists_one_window_per_machine_without_network(self):
        cfg = write(self.root / "m.toml", f'[[machine]]\nname = "local"\ninput = true\nsocket = "{self.root}/s"\n'
                                          '[[machine]]\nname = "lab"\nserver = "lab"\n'
                                          '[[machine]]\nname = "far"\ninput = true\nssh = "far.invalid"\n'
                                          'program = "/opt/far/bin/kovan"\n')
        kovan = self.exe("/inst/bin/kovan")
        core = self.exe("/inst/lib/kovan/tmux")
        run = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.machines", str(cfg), "--kovan", kovan,
                              "--dry-run"], capture_output=True, text=True, cwd=HERE, timeout=20,
                             env={"PATH": "/usr/bin:/bin", "HOME": str(self.root), "PYTHONPATH": str(HERE)})
        self.assertEqual(run.returncode, 0, run.stderr)
        lines = run.stdout.splitlines()
        self.assertEqual([line.split("\t")[:2] for line in lines],
                         [["local", "input"], ["lab", "monitor"], ["far", "input"]])
        self.assertTrue(lines[0].endswith(f"{core} -f /dev/null -S {self.root}/s -CC attach-session"))
        self.assertTrue(lines[1].endswith(f"{kovan} -L lab desk"))
        self.assertIn("probed when opened", lines[2], "a dry run makes no ssh connection")


if __name__ == "__main__":
    unittest.main()
