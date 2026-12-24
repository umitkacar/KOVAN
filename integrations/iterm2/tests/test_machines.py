"""machines: KOVAN's machines-file rules, the per-machine control-mode command, and the remote core probe.

The probe runs the real `test -x` on a temporary tree laid out like the remote host (the ssh hop itself is not run here:
`local_probe` executes the command after the host argument, which is exactly what ssh would run there)."""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))

from kovan_iterm2 import machines as mm  # noqa: E402
from kovan_iterm2.core_link import LinkError, checked_core  # noqa: E402
from tests.test_core_link import installed_kovan  # noqa: E402

KOVAN = installed_kovan()
NEEDS_KOVAN = "NOT RUN: no installed kovan with its core on PATH"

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



@unittest.skipUnless(KOVAN, NEEDS_KOVAN)
class Load(unittest.TestCase):
    """The installed KOVAN reads the file; the front end takes its answer."""

    def setUp(self):
        self.root = private_dir("km-")

    def load(self, text):
        return mm.load(write(self.root / "machines.toml", text), KOVAN)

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

    def test_a_file_that_kovan_accepts_is_accepted_here(self):
        """Each of these was refused by the front end's own copy of the file rules."""
        for name, text in {"operator without input": '[[machine]]\nname = "a"\noperator = true\n',
                           "TOML 1.1 inline table": 'machine = [{name = "a",\n}]\n',
                           "TOML 1.1 escape": '[[machine]]\nname = "\\x61"\n',
                           "byte order mark": '\ufeff[[machine]]\nname = "a"\n'}.items():
            with self.subTest(case=name):
                (m,) = self.load(text)
                self.assertEqual((m.name, m.server_name(), m.input), ("a", "kovan", False))

    def test_file_rules(self):
        (self.root / "dir.toml").mkdir()
        for path in (write(self.root / "big.toml", "#" * 65537), self.root / "dir.toml"):
            with self.subTest(path=path.name), self.assertRaises(LinkError) as caught:
                mm.load(path, KOVAN)
            self.assertIn(f"{path}: expected a regular machines file", str(caught.exception))
        missing = self.root / "none.toml"
        with self.assertRaises(LinkError) as caught:
            mm.load(missing, KOVAN)
        self.assertIn(f"{missing}: No such file", str(caught.exception), "the file is missing, not the kovan")

    def test_the_front_end_holds_what_kovan_prints(self):
        file = write(self.root / "m.toml", f"""
[[machine]]
name = "Mac"
colony = "ours"
ssh = ["wired", "wifi"]
program = "/opt/lab/bin/kovan"
input = true
operator = true

[[machine]]
name = "bare"
ssh = "lab"

[[machine]]
name = "here"
socket = "{self.root}/a \\"b\\" ö.sock"
""")
        mac, bare, here = mm.load(file, KOVAN)
        self.assertEqual(mac, mm.Machine(name="Mac", colony="ours", ssh=("wired", "wifi"), server="kovan",
                                         program="/opt/lab/bin/kovan", input=True, operator=True))
        self.assertEqual(bare, mm.Machine(name="bare", ssh=("lab",), server="kovan"),
                         "no program in the file stays unset: the core next to it is unknown")
        self.assertEqual(here, mm.Machine(name="here", socket=f'{self.root}/a "b" ö.sock'))

    def test_host_rule(self):
        for good in ("lab-east", "ops@lab.example", "10.0.0.1"):
            self.assertTrue(mm.host_name(good), good)
        for bad in ("", "-x", "a@b@c", "a b", "a;b", ".hidden", "x" * 255):
            self.assertFalse(mm.host_name(bad), bad)


class OldKovan(unittest.TestCase):
    def test_a_kovan_without_the_configuration_document_is_named(self):
        """A script that answers as 0.9.0-alpha.2 did (exit 1 and its usage line)."""
        root = private_dir("ko-")
        old = write(root / "kovan", "#!/bin/sh\necho 'kovan: see kovan --help for machine commands' >&2\nexit 1\n")
        old.chmod(0o755)
        with self.assertRaisesRegex(LinkError, "too old for this front end"):
            mm.load(root / "m.toml", old)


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

    def test_the_questions_go_through_the_ssh_that_kovan_names(self):
        program, core = self.exe("/opt/lab/bin/kovan"), self.exe("/opt/lab/lib/kovan/tmux")
        m = mm.Machine(name="east", ssh=("east-a", "east-b"), program=program, input=True)
        own, outside, asked = self.root / "own", self.root / "outside", self.root / "asked"
        for folder, words in ((own, "exit 1"), (outside, 'while [ "$1" != -- ]; do shift; done; shift 2; exec "$@"')):
            folder.mkdir()
            ssh = write(folder / "ssh", f'#!/bin/sh\necho "{folder.name} $PATH" >> "{asked}"\n{words}\n')
            ssh.chmod(0o755)
        kovan = write(self.root / "kovan", f"""#!/bin/sh
echo "kovan $*" >> "{asked}"
printf '%s\\0%s\\0' "{outside}/ssh" "{outside}:/usr/bin:/bin"
""")
        kovan.chmod(0o755)
        path = os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", path)
        os.environ["PATH"] = f"{own}:/usr/bin:/bin"
        self.assertEqual(asked.exists(), False)
        [(_, first), (_, second)] = mm.plan([m, m], kovan, "")
        self.assertEqual(first[-6:], [core, "-f", "/dev/null", "-L", "kovan", "-CC", "attach-session"][-6:])
        self.assertEqual(first, second)
        said = asked.read_text().splitlines()
        self.assertEqual(said[0], "kovan internal-program ssh")
        self.assertGreater(len(said), 6)
        self.assertEqual(set(said[1:]), {f"outside {outside}:/usr/bin:/bin"}, "KOVAN is asked once, and its ssh runs")

    def test_ssh_does_not_get_what_kovan_takes_out(self):
        log = self.root / "log"
        ssh = write(self.root / "their-ssh", f'#!/bin/sh\necho "[$SSH_ASKPASS] [$KEPT]" >> {log}\nexit 255\n')
        kovan = write(self.root / "kovan", f"#!/bin/sh\nprintf '{ssh}\\0/usr/bin:/bin\\0SSH_ASKPASS\\0'\n")
        for program in (ssh, kovan):
            program.chmod(0o755)
        env = {"SSH_ASKPASS": "/work/ask", "KEPT": "yes", "PATH": "/usr/bin:/bin"}
        mm.kovans_ssh(kovan)(["ssh", "-T"], env=env)
        self.assertEqual(log.read_text(), "[] [yes]\n")

    def test_a_kovan_that_names_no_ssh_is_refused(self):
        m = mm.Machine(name="east", ssh="east", program=self.exe("/opt/lab/bin/kovan"), input=True)
        for words, said in (("echo 'kovan: unknown command; see kovan --help' >&2; exit 1", "too old"),
                            ("exit 0", "too old"), ("printf 'ssh\\0/usr/bin\\0'", "too old"),
                            ("echo 'kovan: KOVAN runs no ssh from there' >&2; exit 1", "runs no ssh from there")):
            kovan = write(self.root / "kovan", f"#!/bin/sh\n{words}\n")
            kovan.chmod(0o755)
            with self.subTest(words=words), self.assertRaises(LinkError) as caught:
                mm.machine_argv(m, kovan, "")
            self.assertIn(said, str(caught.exception))

    def test_a_machine_is_checked_before_it_becomes_a_command(self):
        for fields in ({"name": "a b"}, {"name": "a", "server": "-x"}, {"name": "a", "colony": "theirs"},
                       {"name": "a", "ssh": "-oProxyCommand=x"}, {"name": "a", "ssh": ()},
                       {"name": "a", "ssh": ("h", 3)},
                       {"name": "a", "program": "/opt/bin/kovan"},
                       {"name": "a", "ssh": "h", "program": "/opt/bin/sh"},
                       {"name": "a", "ssh": "h", "program": "/opt/../bin/kovan"},
                       {"name": "a", "ssh": "h", "program": "/opt/a;b/kovan"},
                       {"name": "a", "ssh": "h", "socket": "/tmp/s"}, {"name": "a", "server": "x", "socket": "/tmp/s"},
                       {"name": "a", "socket": "s"}, {"name": "a", "socket": "/tmp/a;b"}):
            with self.subTest(fields=fields):
                with self.assertRaises(LinkError):
                    mm.check_entry(mm.Machine(**fields))
                with self.assertRaises(LinkError):
                    mm.machine_argv(mm.Machine(**fields), "/k", "/c", probe=False)

    @unittest.skipUnless(KOVAN, NEEDS_KOVAN)
    def test_dry_run_lists_one_window_per_machine_without_network(self):
        cfg = write(self.root / "m.toml", f'[[machine]]\nname = "local"\ninput = true\nsocket = "{self.root}/s"\n'
                                          '[[machine]]\nname = "lab"\nserver = "lab"\n'
                                          '[[machine]]\nname = "far"\ninput = true\nssh = "far.invalid"\n'
                                          'program = "/opt/far/bin/kovan"\n')
        kovan, core = str(KOVAN), str(checked_core(KOVAN))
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


class Routes(unittest.TestCase):
    """docs/machines.md "Prefer Ethernet, then Wi-Fi, then Tailscale" (PARITY row 194), with KOVAN's own vectors from
    src/mux/machines.rs (ssh_routes_* tests), so the front end moves to the next alias exactly when KOVAN does."""

    def setUp(self):
        self.root = private_dir("kr-")

    def load(self, text):
        return mm.load(write(self.root / "machines.toml", text), KOVAN)

    @unittest.skipUnless(KOVAN, NEEDS_KOVAN)
    def test_prefer_ethernet_then_wi_fi_then_tailscal_l150(self):
        for value in ['"wired"', '["wired", "wifi", "tail"]']:
            (m,) = self.load(f'[[machine]]\nname = "desk"\nssh = {value}\n')
            self.assertEqual(m.ssh, tuple(value.strip("[]").replace('"', "").replace(" ", "").split(",")))
        for value in ['""', "[]", '["a", ""]', '["a", "a"]']:
            with self.assertRaisesRegex(LinkError, "SSH route"):
                self.load(f'[[machine]]\nname = "desk"\nssh = {value}\n')
        with self.assertRaises(LinkError):
            self.load('[[machine]]\nname = "one"\nssh = ["wired", "wifi"]\n[[machine]]\nname = "two"\nssh = "wifi"\n')
        with self.assertRaises(LinkError):
            self.load('[[machine]]\nname = "desk"\nssh = ["wired", 3]\n')

    def test_the_dial_classifier_matches_kovan(self):
        banner = "Connection timed out during banner exchange"
        end = "Connection to UNKNOWN port 65535 timed out"
        jump = "Authenticated to jump ([127.0.0.1]:22) using publickey."
        for text in [banner, f"{banner}\n{end}\n", f"{jump}\r\n{banner}\r\n{end}\r\n", f"{jump}\n{banner}",
                     f"{banner}\nConnection to example port 22 timed out"]:
            self.assertEqual(mm.connection_failure(text.encode()), "connection timed out", repr(text))
        for text in [end, "Connection closed by example", f"{jump}\nAuthenticated to target\n{banner}\n{end}",
                     f"{banner}\nAuthenticated to target", f"{banner}\n{end}\nextra", f"{banner}\n\n",
                     f"{banner}\nConnection to example port invalid timed out",
                     f"{banner}\nConnection to example port  timed out", f"{banner}\nConnection to  port 22 timed out"]:
            self.assertIsNone(mm.connection_failure(text.encode()), repr(text))
        jump_r = jump + "\r\n"
        failure = "channel 0: open failed: connect failed: Connection refused\r\nstdio forwarding failed\r\n"
        closed = ("kex_exchange_identification: Connection closed by remote host\r\n"
                  "Connection closed by UNKNOWN port 65535\r\n")
        for text in [failure, jump_r + failure, jump_r + failure + closed,
                     "channel 0: open failed: administratively prohibited: open failed\nstdio forwarding failed"]:
            self.assertEqual(mm.connection_failure(text.encode()), "jump forwarding failed", repr(text))
        for text in [f"{jump_r}Authenticated to target\n{failure}", f"{jump_r}target: Permission denied (publickey).\n{failure}",
                     f"{jump_r}{failure}remote program exited", f"{jump_r}stdio forwarding failed",
                     "channel 0: open failed: connect failed: Connection refused"]:
            self.assertIsNone(mm.connection_failure(text.encode()), repr(text))
        self.assertEqual(mm.connection_failure(b"ssh: connect to host example port 22: Connection refused\r\n"),
                         "connection refused")
        for text in ["", "Permission denied", "Connection reset by peer",
                     "Authenticated to example\nssh: connect to host example port 22: Connection refused",
                     "ssh: connect to host example port 22: unexpected error"]:
            self.assertIsNone(mm.connection_failure(text.encode()), repr(text))

    def run_routes(self, refuse):
        """The first alias meets the real ssh client (an .invalid name never resolves: a real dial error); a later alias
        runs its payload locally, as ssh would on that host; `refuse` aliases answer like an authentication refusal."""
        calls = []

        def run(argv, **kwargs):
            host = argv[argv.index("--") + 1]
            calls.append((host, argv[argv.index("-o", argv.index("BatchMode=yes")) + 1]))
            if host.endswith(".invalid"):
                return subprocess.run(argv, **kwargs)
            if host in refuse:
                return subprocess.CompletedProcess(argv, 255, b"", b"Permission denied (publickey).\r\n")
            return local_probe(argv, **kwargs)
        return run, calls

    def test_a_dial_error_moves_on_and_the_chosen_route_carries_the_window(self):
        m = mm.Machine(name="Mac", ssh=("mac-wired.invalid", "mac-wifi"), program="/opt/kovan/bin/kovan")
        run, calls = self.run_routes(refuse=())
        self.assertEqual(mm.choose_route(m, run), "mac-wifi")
        self.assertEqual(calls, [("mac-wired.invalid", "ConnectTimeout=2"), ("mac-wifi", "ConnectTimeout=4")])
        argv = mm.machine_argv(m, "kovan", "/core", run=run)
        self.assertEqual(argv[argv.index("--") + 1], "mac-wifi")
        self.assertEqual(argv[argv.index("--") + 2:], mm.monitor_argv(m.program, m.target()))

    def test_an_authentication_refusal_stops_without_trying_the_next_route(self):
        m = mm.Machine(name="Mac", ssh=("mac-wired", "mac-wifi"), program="/opt/kovan/bin/kovan")
        run, calls = self.run_routes(refuse=("mac-wired",))
        with self.assertRaisesRegex(LinkError, "no SSH route answered") as caught:
            mm.choose_route(m, run)
        self.assertEqual([c[0] for c in calls], ["mac-wired"])
        self.assertNotIn("publickey", str(caught.exception), "raw SSH diagnostics never leave")

    def test_an_exit_255_with_output_is_not_a_dial_error(self):
        """KOVAN's exchange: only exit 255 with EMPTY stdout may count as a dial failure (output means the far side ran)."""
        m = mm.Machine(name="Mac", ssh=("mac-wired", "mac-wifi"), program="/opt/kovan/bin/kovan")
        calls = []

        def run(argv, **kwargs):
            calls.append(argv[argv.index("--") + 1])
            return subprocess.CompletedProcess(argv, 255, b"partial reply",
                                               b"ssh: connect to host mac-wired port 22: Connection refused\n")
        with self.assertRaisesRegex(LinkError, "no SSH route answered"):
            mm.choose_route(m, run)
        self.assertEqual(calls, ["mac-wired"])

    def test_a_stderr_over_4096_bytes_is_never_classified(self):
        refused = b"ssh: connect to host example port 22: Connection refused"
        self.assertEqual(mm.connection_failure(refused), "connection refused")
        self.assertIsNone(mm.connection_failure(refused + b" " * (4097 - len(refused))))
        self.assertEqual(mm.connection_failure(refused + b" " * (4096 - len(refused))), "connection refused")

    def test_a_single_alias_is_used_as_given_with_no_probe(self):
        m = mm.Machine(name="Mac", ssh="mac-ts", program="/opt/kovan/bin/kovan")
        self.assertEqual(mm.choose_route(m, lambda *a, **k: self.fail("probed")), "mac-ts")


class Colony(unittest.TestCase):
    """docs/machines.md "Navigate across machines" (PARITY row 190): the ownership label is display only."""

    @unittest.skipUnless(KOVAN, NEEDS_KOVAN)
    def test_navigate_across_machines_l50(self):
        root = private_dir("kc-")
        machines = mm.load(write(root / "machines.toml", f"""
[[machine]]
name = "laptop"
colony = "ours"
ssh = "team-laptop"
program = "/opt/kovan/bin/kovan"

[[machine]]
name = "partner"
colony = "outside"
ssh = "partner-box"
program = "/opt/kovan/bin/kovan"

[[machine]]
name = "local"
socket = "{root}/local.sock"
"""), KOVAN)
        self.assertEqual([mm.window_title(m) for m in machines],
                         ["KOVAN laptop (our colonies)", "KOVAN partner (outside)", "KOVAN local"])
        unlabelled = [mm.machine_argv(mm.Machine(**{**m.__dict__, "colony": None}), "kovan", "/core", probe=False)
                      for m in machines[:2]]
        self.assertEqual([mm.machine_argv(m, "kovan", "/core", probe=False) for m in machines[:2]], unlabelled,
                         "a label never changes the window command")
        with self.assertRaises(LinkError):
            mm.load(write(root / "bad.toml", '[[machine]]\nname = "x"\ncolony = "theirs"\n'), KOVAN)


class Parse(unittest.TestCase):
    """KOVAN's machine JSON read by the front end (docs/json-api.md "Machines"; PARITY rows 175-178)."""

    def test_parse_pin_l149(self):
        pin = mm.parse_pin("14586.1797741937.0.0.3.14588")
        self.assertEqual((pin.server, pin.started, pin.session, pin.window, pin.pane, pin.pid),
                         (14586, 1797741937, 0, 0, 3, 14588))
        self.assertEqual(mm.parse_pin(pin.__dict__), pin)
        self.assertEqual(pin.encode(), "14586.1797741937.0.0.3.14588")
        for bad in ("014586.1797741937.0.0.3.14588", "+14586.1797741937.0.0.3.14588", "1.2.3.4.5", "1.2.3.4.5.6.7",
                    "0.1797741937.0.0.3.1", "1.0.0.0.3.1", "1.2.3.4.5.-6", "1.2.3.4.5.6 ", "4294967296.2.3.4.5.6",
                    "1.2.3.4.5.١"):
            with self.subTest(pin=bad), self.assertRaises(LinkError):
                mm.parse_pin(bad)
        good = {"server": 1, "started": 2, "session": 3, "window": 4, "pane": 5, "pid": 6}
        for bad in ({**good, "extra": 1}, {k: v for k, v in good.items() if k != "pid"}, {**good, "pane": True},
                    {**good, "pane": "5"}, {**good, "server": 0}, {**good, "window": -1}, [1, 2, 3, 4, 5, 6]):
            with self.subTest(pin=bad), self.assertRaises(LinkError):
                mm.parse_pin(bad)

    ROW = {"active": True, "available": True, "name": "zsh %0", "session": "studio", "state": "shell", "task": "",
           "pin": {"pane": 0, "pid": 14588, "server": 14586, "session": 0, "started": 1797741937, "window": 0},
           "target": "east/14586.1797741937.0.0.0.14588", "viewport": [80, 25]}

    def inventory(self, **change):
        status = {"machine": "east", "online": True, "panes": [self.ROW], "route": None, **change}
        return json.dumps({"complete": status["online"], "machines": [status], "version": 1})

    def test_parse_machines_file_json_l160(self):
        inv = mm.parse_inventory(self.inventory())
        (st,) = inv.machines
        self.assertEqual((inv.complete, st.machine, st.online, st.route), (True, "east", True, None))
        self.assertEqual(st.panes[0].target, f"east/{st.panes[0].pin.encode()}")
        offline = json.dumps({"complete": False, "version": 1, "machines": [
            {"machine": "east", "online": False, "panes": [], "route": None, "error": "connection refused"}]})
        self.assertFalse(mm.parse_inventory(offline).complete)
        bad_rows = [{**self.ROW, "target": "west/14586.1797741937.0.0.0.14588"}, {**self.ROW, "state": "busy"},
                    {**self.ROW, "available": 1}, {**self.ROW, "viewport": [80]}, {**self.ROW, "pin": "1.2.3"},
                    {k: v for k, v in self.ROW.items() if k != "task"}]
        for row in bad_rows:
            with self.subTest(row=row), self.assertRaises(LinkError):
                mm.parse_inventory(self.inventory(panes=[row]))
        for text in (self.inventory(online=False), self.inventory(panes=[self.ROW, self.ROW]),
                     self.inventory(route="bad host"), self.inventory().replace('"version": 1', '"version": 2'),
                     self.inventory().replace('"complete": true', '"complete": false'), "[]", "not json",
                     self.inventory().replace('"version": 1', '"version": true'),
                     self.inventory().replace('"version": 1', '"version": "1"')):
            with self.subTest(text=text[:60]), self.assertRaises(LinkError):
                mm.parse_inventory(text)
        with self.assertRaises(LinkError):
            mm.parse_inventory(self.inventory(), [mm.Machine(name="west", socket="/s")])

    REMOTE = {"name": "Mac", "colony": "ours", "ssh": ["wired", "wifi"], "program": "/opt/lab/bin/kovan",
              "server": "kovan", "input": True, "operator": False}
    HERE = {"name": "here", "socket": "/tmp/s", "input": False, "operator": False}

    def config(self, *entries, **change):
        return json.dumps({"version": 1, "machines": list(entries), **change})

    def test_parse_machines_file_config_json_l306(self):
        mac, here = mm.parse_config(self.config(self.REMOTE, self.HERE))
        self.assertEqual((mac.ssh, mac.program, mac.server, mac.socket, mac.input, mac.operator, mac.colony),
                         (("wired", "wifi"), "/opt/lab/bin/kovan", "kovan", None, True, False, "ours"))
        self.assertEqual((here.ssh, here.program, here.server, here.socket, here.input, here.colony),
                         (None, None, None, "/tmp/s", False, None))
        (bare,) = mm.parse_config(self.config({**self.REMOTE, "program": "kovan"}))
        self.assertIsNone(bare.program, "the default program is not a path whose core can be found")
        self.assertEqual(mm.parse_config(self.config({**self.HERE, "later": 1})), [here], "a new field changes nothing")

        def without(entry, key):
            return {k: v for k, v in entry.items() if k != key}

        for entry in (without(self.HERE, "name"), without(self.HERE, "input"), without(self.HERE, "operator"),
                      without(self.HERE, "socket"), {**self.HERE, "server": "kovan"}, {**self.HERE, "input": 1},
                      {**self.HERE, "operator": "no"}, {**self.HERE, "socket": 3}, {**self.HERE, "colony": None},
                      {**self.HERE, "program": "kovan"}, without(self.REMOTE, "program"), without(self.REMOTE, "ssh"),
                      {**self.REMOTE, "ssh": "wired"}, {**self.REMOTE, "ssh": []}, {**self.REMOTE, "ssh": ["-oX=y"]},
                      {**self.REMOTE, "program": "/bin/sh"}, {**self.REMOTE, "colony": "theirs"}, "here"):
            with self.subTest(entry=entry), self.assertRaises(LinkError):
                mm.parse_config(self.config(self.HERE, entry))
        for text in (self.config(), self.config(self.HERE, version=2), self.config(self.HERE, version=True),
                     self.config(self.HERE, version="1"), self.config(machines={}), "[]", "", "not json", b"\xff"):
            with self.subTest(text=text), self.assertRaises(LinkError):
                mm.parse_config(text)

    def test_parse_transfer_l181(self):
        text = '{"request":"review-01","id":"h1797741948133000001","to":"14667.1797741937.0.0.0.14675","state":"pending"}'
        receipt = mm.parse_receipt(text, "review-01")
        self.assertEqual((receipt.id, receipt.to.pane, receipt.state), ("h1797741948133000001", 0, "pending"))
        with self.assertRaisesRegex(LinkError, "another request"):
            mm.parse_receipt(text, "review-02")
        for bad in (text.replace('"pending"', '""'), text[:-1] + ',"x":1}', text.replace("14667.", "014667."),
                    '{"request":"r","id":"h","to":"1.2.3.4.5.6"}', "refused conflict", ""):
            with self.subTest(text=bad), self.assertRaises(LinkError):
                mm.parse_receipt(bad)

    def test_parse_roster_json_l198(self):
        plain = ('[{"codename":"reviewer","role":"worker","terminal_backend":"tmux","agent_ready":true,"alive":true},'
                 '{"codename":"builder","role":"captain","terminal_backend":"tmux","agent_ready":false,"alive":true}]')
        self.assertEqual([s.line() for s in mm.parse_roster(plain)],
                         ["reviewer · worker · tmux · ready", "builder · captain · tmux · present"])
        local = ('[{"agent_ready":false,"alive":false,"codename":"helper","registered":true,"role":"worker",'
                 '"terminal_backend":"tmux"},{"agent_ready":false,"alive":false,"codename":"t3x","pane_present":true,'
                 '"registered":false,"role":"local-only","session":"studio","terminal_backend":"tmux"}]')
        self.assertEqual([s.line() for s in mm.parse_roster(local)],
                         ["helper · worker · tmux · offline", "t3x · local only · unregistered"])
        for bad in (plain.replace("true,", '"yes",', 1), plain.replace('"role":"worker",', ""),
                    local.replace('"alive":false,"codename":"t3x"', '"alive":true,"codename":"t3x"'),
                    local.replace('"local-only"', '"worker"'), plain.replace('"alive":true}', '"alive":true,"pin":1}', 1),
                    "{}", "[1]"):
            with self.subTest(text=bad[:70]), self.assertRaises(LinkError):
                mm.parse_roster(bad)
        self.assertFalse(any(hasattr(s, attr) for s in mm.parse_roster(plain) for attr in ("pin", "socket", "target")),
                         "a roster row is never a target")


@unittest.skipUnless(KOVAN, NEEDS_KOVAN)
class Live(unittest.TestCase):
    """The machines family against the installed KOVAN on two private servers (no stand-ins): every result is compared
    with the same call made to kovan directly. Two local servers exercise KOVAN's routing, not a real network."""

    def setUp(self):
        from kovan_iterm2 import core_link as cl
        self.dir = private_dir("kml-")
        self.core = str(cl.checked_core(KOVAN))
        (self.dir / "bin").mkdir()
        self.env = {"PATH": f"{self.dir / 'bin'}:{KOVAN.parent}:/usr/bin:/bin", "HOME": str(self.dir),
                    "TMUX_TMPDIR": str(self.dir), "XDG_STATE_HOME": str(self.dir / "state"),
                    "TERM": "xterm-256color", "LANG": "C.UTF-8"}
        self.a, self.b = str(self.dir / "a"), str(self.dir / "b")
        for sock in (self.a, self.b):
            self.addCleanup(subprocess.run, [self.core, "-S", sock, "kill-server"], env=self.env, capture_output=True)
            self.assertEqual(self.kovan("-S", sock, "start", "--detach", "studio").returncode, 0)
        self.file = write(self.dir / "m.toml", f'[[machine]]\nname = "east"\nsocket = "{self.a}"\n\n'
                                                f'[[machine]]\nname = "west"\nsocket = "{self.b}"\n')

    def kovan(self, *args):
        return subprocess.run([str(KOVAN), *args], env=self.env, capture_output=True, text=True, timeout=60,
                              stdin=subprocess.DEVNULL)

    def cli(self, *args):
        return subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", *args], cwd=HERE, env=self.env,
                              capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)

    def test_verb_machines_l407(self):
        out = self.cli("machines", str(self.file), "--json")
        self.assertEqual(out.returncode, 0, out.stderr)
        inv = mm.parse_inventory(out.stdout, mm.load(self.file, KOVAN))
        self.assertEqual([st.machine for st in inv.machines], ["east", "west"])
        self.assertTrue(all(st.online and st.panes for st in inv.machines))
        text = self.cli("machines", str(self.file), "--list")
        self.assertEqual(text.stdout.rstrip("\n"), self.kovan("machines", str(self.file)).stdout.rstrip("\n"))
        subprocess.run([self.core, "-S", self.b, "kill-server"], env=self.env, capture_output=True)
        down = self.cli("machines", str(self.file), "--list")
        self.assertEqual(down.returncode, 1, "a partial inventory exits 1, as kovan does")
        self.assertIn("west · unavailable", down.stdout)
        self.assertNotIn("KOVAN", down.stdout + down.stderr, "the inventory never opens a window")

    def targets(self):
        inv = mm.parse_inventory(self.kovan("machines", str(self.file), "--json").stdout)
        return inv.machines[0].panes[0], inv.machines[1].panes[0]

    def test_verb_transfer_l443(self):
        self.assertEqual(self.kovan("-S", self.a, "-t", "studio", "task", "%0", "Check checkout rounding").returncode, 0)
        source, dest = self.targets()
        out = self.cli("transfer", str(self.file), source.target, dest.target, "--id", "review-01", "--note",
                       "Compare cart and receipt", "--stage", "verify")
        self.assertEqual(out.returncode, 0, out.stderr)
        receipt = mm.parse_receipt(out.stdout, "review-01")
        self.assertEqual((receipt.to, receipt.state), (dest.pin, "pending"))
        again = self.cli("transfer", str(self.file), source.target, dest.target, "--id", "review-01", "--note",
                         "Compare cart and receipt", "--stage", "verify")
        self.assertEqual(mm.parse_receipt(again.stdout, "review-01"), receipt, "the same request returns the same receipt")
        conflict = self.cli("transfer", str(self.file), source.target, dest.target, "--id", "review-01", "--note",
                            "Different", "--stage", "verify")
        self.assertEqual((conflict.returncode, conflict.stdout), (1, ""))
        self.assertIn("conflict", conflict.stderr)
        inbox = json.loads(self.kovan("-S", self.b, "-t", "studio", "inbox", "--json").stdout)
        self.assertIn(receipt.id, json.dumps(inbox), "the destination holds the pending handoff to accept")

    def test_propose_a_task_across_endpoints_l112(self):
        source, dest = self.targets()
        out = self.cli("transfer", str(self.file), source.target, dest.target, "--id", "empty-01", "--note", "n")
        self.assertNotEqual(out.returncode, 0, "a source without a task proposes nothing")
        self.assertEqual(out.stdout, "")

    def mesh_list(self, *rows):
        script = self.dir / "bin" / "mesh-list"
        script.write_text("#!/bin/sh\ncat <<'EOF'\n" + "\n".join(rows) + "\nEOF\n")
        script.chmod(0o755)

    def test_verb_roster_l431(self):
        self.mesh_list('{"codename":"reviewer","role":"worker","terminal_backend":"tmux","agent_ready":true,"alive":true}',
                       '{"codename":"builder","role":"captain","terminal_backend":"tmux","agent_ready":false,"alive":false}')
        for extra in ((), ("--local",)):
            out = self.cli("-S", self.a, "roster", *extra)
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertEqual(out.stdout, self.kovan("-S", self.a, "roster", *extra).stdout)
            js = self.cli("-S", self.a, "roster", *extra, "--json")
            self.assertEqual(mm.parse_roster(js.stdout), mm.parse_roster(self.kovan("-S", self.a, "roster", *extra,
                                                                                    "--json").stdout))

    def test_optional_roster_l134(self):
        out, own = self.cli("roster"), self.kovan("roster")
        self.assertNotEqual(out.returncode, 0, "without mesh-list there is no roster")
        self.assertEqual((out.returncode, out.stderr), (own.returncode, own.stderr), "KOVAN's own refusal, unchanged")
        self.mesh_list('{"codename":"reviewer","role":"worker","terminal_backend":"tmux","agent_ready":true}')
        self.assertNotEqual(self.cli("roster", "--json").returncode, 0, "a row without all five fields is refused")
        self.assertEqual(self.cli("roster", "--pin").returncode, 2)

    def test_verb_remote_l541(self):
        out = self.cli("remote", "--print", "build-box", "studio")
        self.assertEqual(out.stdout, self.kovan("remote", "--print", "build-box", "studio").stdout)
        self.assertEqual(self.cli("remote", "--print", "build-box").stdout,
                         self.kovan("remote", "--print", "build-box").stdout)
        for bad in (("bad host",), ("-oProxyCommand=x",), ("build-box", "-x"), ("a@b@c",)):
            self.assertEqual(self.cli("remote", "--print", *bad).returncode, 2, bad)
            self.assertNotEqual(self.kovan("remote", "--print", *bad).returncode, 0, bad)

    def test_flow_via_l501(self):
        local = self.cli("-S", self.b, "flow", "studio", "status")
        self.assertEqual((local.returncode, local.stdout), (0, self.kovan("-S", self.b, "flow", "studio", "status").stdout))
        via = self.cli("flow", "--via", str(self.file), "west", "studio", "status")
        self.assertEqual(via.returncode, 0, via.stderr)
        self.assertEqual(json.loads(via.stdout), json.loads(local.stdout))
        refused = self.cli("flow", "--via", str(self.file), "west", "studio", "jump", "x")
        self.assertNotEqual(refused.returncode, 0, "jump is refused remotely, as in kovan")
