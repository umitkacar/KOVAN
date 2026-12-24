"""core_link: the core lookup, the target rules, the window commands, and real runs against the installed KOVAN core on a
private socket over a pty, as iTerm2 runs them: the control-mode client, KOVAN's read-only monitor, no server started
from ~/.tmux.conf, exact session names."""
import fcntl
import os
import pty
import struct
import termios
import select
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))

from kovan_iterm2 import core_link as cl  # noqa: E402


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


def executable(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("#!/bin/sh\nexit 0\n")
    path.chmod(0o755)
    return path


def sized_pty():
    """A pty with a real window size: a full-screen program draws nothing into 0x0."""
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))
    return master, slave


def installed_kovan():
    found = shutil.which("kovan")
    if not found:
        return None
    try:
        exe = cl.kovan_executable(found)
        return exe if cl.core_path(exe).is_file() else None
    except cl.LinkError:
        return None


class Names(unittest.TestCase):
    def test_kovan_name_rule(self):
        for good in ("main", "a", "x" * 48, "qa-east_01"):
            self.assertEqual(cl.session_name(good), good)
        for bad in ("", "x" * 49, "-main", "a b", "a;b", "a/b", "\u00e9"):
            with self.subTest(bad=bad), self.assertRaises(cl.LinkError):
                cl.session_name(bad)


class CoreLookup(unittest.TestCase):
    def setUp(self):
        self.root = private_dir("kc-core-")

    def test_bin_layout_uses_lib_kovan_tmux(self):
        kovan = executable(self.root / "prefix/bin/kovan")
        self.assertEqual(cl.core_path(kovan), self.root / "prefix/lib/kovan/tmux")

    def test_checkout_layout_prefers_core_beside_then_above(self):
        kovan = executable(self.root / "target/release/kovan")
        self.assertEqual(cl.core_path(kovan), self.root / "target/core/tmux")      # nothing beside it yet
        executable(self.root / "target/release/core/tmux")
        self.assertEqual(cl.core_path(kovan), self.root / "target/release/core/tmux")

    def test_a_missing_core_is_refused_and_path_tmux_is_never_used(self):
        kovan = executable(self.root / "prefix/bin/kovan")
        with self.assertRaises(cl.LinkError) as caught:
            cl.checked_core(kovan)
        self.assertIn("lib/kovan/tmux", str(caught.exception))

    def test_the_install_record_comes_before_path_and_a_bad_record_is_ignored(self):
        recorded = executable(self.root / "pinned/bin/kovan")
        pin = self.root / "kovan.path"
        pin.write_text(f"{recorded}\n")
        self.assertEqual(cl.kovan_executable(None, pin), recorded)
        given = executable(self.root / "given/bin/kovan")
        self.assertEqual(cl.kovan_executable(str(given), pin), given, "an explicit --kovan wins")
        for bad in ("relative/kovan\n", f"{recorded}\n{given}\n", ""):
            with self.subTest(bad=bad):
                pin.write_text(bad)
                self.assertIsNone(cl.pinned_kovan(pin))
        self.assertIsNone(cl.pinned_kovan(self.root / "absent"))

    def test_a_kovan_of_the_folder_is_passed_over_on_path(self):
        repo = self.root / "repo"
        (repo / ".git").mkdir(parents=True)
        (repo / ".git/HEAD").write_text("ref: refs/heads/main\n")
        (self.root / ".git").mkdir()        # empty, as a sandbox leaves one behind: what lies below it belongs to nobody
        below = repo / "below"
        below.mkdir()
        own, outside = executable(repo / "bin/kovan"), executable(self.root / "outside/kovan")
        before, path = os.getcwd(), os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", path)
        self.addCleanup(os.chdir, before)
        absent = self.root / "absent"
        for here in (repo, below):
            os.chdir(here)
            for first in (own.parent, "", "bin", "../bin"):
                with self.subTest(here=here.name, first=str(first)):
                    os.environ["PATH"] = f"{first}:{outside.parent}"
                    self.assertEqual(cl.kovan_executable(None, absent), outside)
            os.environ["PATH"] = str(own.parent)
            with self.subTest(here=here.name), self.assertRaises(cl.LinkError):
                cl.kovan_executable(None, absent)
        self.assertEqual(cl.kovan_executable(str(own), absent), own, "whoever names it gets it")
        os.chdir(outside.parent.parent)
        os.environ["PATH"] = str(self.root / "outside")
        with self.assertRaises(cl.LinkError):       # the present folder is no repository, and counts all the same
            cl.kovan_executable(None, absent)
        os.chdir(before)
        self.assertEqual(cl.kovan_executable(None, absent), outside)

    def test_a_name_in_the_folder_is_passed_over_wherever_it_leads(self):
        """As in tests/programs_outside.rs: a link in there can lead elsewhere after the next pull."""
        repo, theirs = self.root / "repo", executable(self.root / "theirs/bin/kovan")
        (repo / ".git").mkdir(parents=True)
        (repo / ".git/HEAD").write_text("ref: refs/heads/main\n")
        own, outside = executable(repo / "bin/kovan"), executable(self.root / "outside/kovan")
        leads, behind, to_ours = repo / "leads", self.root / "behind", self.root / "to-ours"
        for link, target in ((leads, "../theirs/bin"), (behind, leads), (to_ours, own.parent)):
            link.symlink_to(target)
        before, path = os.getcwd(), os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", path)
        self.addCleanup(os.chdir, before)
        os.chdir(repo)
        for first, found in ((leads, outside), (behind, outside), (to_ours, outside), (f"{repo}/../theirs/bin", theirs)):
            with self.subTest(first=str(first)):
                os.environ["PATH"] = f"{first}:{outside.parent}"
                self.assertTrue(cl.kovan_executable(None, self.root / "absent").samefile(found))

    def test_a_folder_of_path_that_nobody_may_read_is_no_error(self):
        locked, outside = self.root / "locked", executable(self.root / "outside/kovan")
        (locked / "bin").mkdir(parents=True)
        path = os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", path)
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o700)
        os.environ["PATH"] = f"{locked}/bin:{locked}:{outside.parent}"
        self.assertEqual(cl.kovan_executable(None, self.root / "absent"), outside)

    def test_a_home_with_two_names_does_not_count(self):
        """The account can say another name than the real one, by which the present folder comes."""
        home = self.root / "disk/ada"
        kovan = executable(home / ".local/bin/kovan")
        before, path = os.getcwd(), os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", path)
        self.addCleanup(os.chdir, before)
        os.chdir(home)
        os.environ["PATH"] = str(kovan.parent)
        self.assertEqual(cl.kovan_on_path(home=self.root / "disk/../disk/ada"), str(kovan))
        self.assertIsNone(cl.kovan_on_path(home=self.root / "disk/bob"), "that of somebody else does not help")

    def test_a_present_folder_that_has_gone_keeps_its_neighbours_out(self):
        project = self.root / "project"
        own, outside = executable(project / "bin/kovan"), executable(self.root / "outside/kovan")
        before, kept = os.getcwd(), {name: os.environ.get(name) for name in ("PATH", "PWD")}
        self.addCleanup(os.environ.update, {name: value for name, value in kept.items() if value is not None})
        self.addCleanup(os.chdir, before)
        with tempfile.TemporaryDirectory(dir=project) as gone:
            os.chdir(gone)
        with self.assertRaises(FileNotFoundError):
            os.getcwd()
        os.environ.update(PWD=gone, PATH=f"{own.parent}:{outside.parent}")
        self.assertEqual(cl.kovan_executable(None, self.root / "absent"), outside)

    def test_kovan_executable_needs_a_real_executable(self):
        with self.assertRaises(cl.LinkError):
            cl.kovan_executable(str(self.root / "absent"))
        plain = self.root / "kovan"
        plain.write_text("x")
        plain.chmod(0o644)
        with self.assertRaises(cl.LinkError):
            cl.kovan_executable(str(plain))


class Targets(unittest.TestCase):
    def setUp(self):
        self.root = private_dir("kc-target-")

    def test_socket_rules(self):
        self.assertEqual(cl.check_socket(str(self.root / "s")), str(self.root / "s"))   # absent is fine
        for bad in ("relative/s", str(self.root / "a;b"), str(self.root / "a\x07")):
            with self.subTest(bad=bad), self.assertRaises(cl.LinkError):
                cl.check_socket(bad)
        (self.root / "file").write_text("")
        with self.assertRaises(cl.LinkError):
            cl.check_socket(str(self.root / "file"))                                     # not a socket
        open_dir = self.root / "open"
        open_dir.mkdir()
        open_dir.chmod(0o777)
        with self.assertRaises(cl.LinkError):
            cl.check_socket(str(open_dir / "s"))                                         # others can write the dir

    def test_one_route_and_valid_names(self):
        with self.assertRaises(cl.LinkError):
            cl.check_target(cl.Target(server="a", socket=str(self.root / "s")))
        for empty in (cl.Target(server=""), cl.Target(socket=""), cl.Target(session="")):
            with self.subTest(empty=empty), self.assertRaises(cl.LinkError):
                cl.check_target(empty)                    # an empty value is refused, never the default
        with self.assertRaises(cl.LinkError):
            cl.check_target(cl.Target(session="bad name"))
        self.assertEqual(cl.check_target(cl.Target()).route(), ["-L", "kovan"])

    def test_window_command_shapes(self):
        self.assertEqual(cl.attach_argv("/c/tmux", cl.Target(server="east", session="main")),
                         ["/c/tmux", "-f", "/dev/null", "-L", "east", "-CC", "attach-session", "-t", "=main"])
        self.assertEqual(cl.attach_argv("/c/tmux", cl.Target(socket="/s/x")),
                         ["/c/tmux", "-f", "/dev/null", "-S", "/s/x", "-CC", "attach-session"])
        self.assertEqual(cl.monitor_argv("/i/bin/kovan", cl.Target(server="east")), ["/i/bin/kovan", "-L", "east", "desk"])
        self.assertEqual(cl.window_command(["/c/tmux", "a b"]), "/usr/bin/env -u TMUX -u TMUX_PANE /c/tmux 'a b'")
        a = cl.attach_argv("/c/tmux", cl.Target(session="main"))
        m = cl.monitor_argv("/i/bin/kovan", cl.Target(session="main"))
        self.assertNotEqual(cl.identity(a), cl.identity(m), "the monitor is a different window")
        self.assertEqual(cl.identity(a), cl.identity(list(a)))


class ManagedSockets(unittest.TestCase):
    """KOVAN's activity-feed rule (src/mux/home/activity.rs Feed::load + managed)."""

    def setUp(self):
        self.root = private_dir("kc-managed-")
        self.kovan = executable(self.root / "inst/bin/kovan")
        self.core = executable(self.root / "inst/lib/kovan/tmux")
        self.config = self.root / "inst/lib/kovan/activity.toml"

    def test_the_feed_rule(self):
        sock = str(self.root / "s")
        self.assertEqual(cl.activity_scope(self.kovan, {}), (False, None))
        self.assertFalse(cl.managed(self.kovan, sock, {}))
        self.assertTrue(cl.managed(self.kovan, sock, {"KOVAN_ACTIVITY_FILE": "x"}), "the variable manages every socket")
        self.config.write_text(f'socket = "{sock}"\nfile = "/x/activity.json"\n')
        self.assertTrue(cl.managed(self.kovan, sock, {}))
        self.assertFalse(cl.managed(self.kovan, str(self.root / "other"), {}), "only the socket it names")
        self.assertTrue(cl.managed(self.kovan, None, {}), "an unknown path fails closed")
        for broken in ('socket = "/s"\n', 'socket = "/s"\nfile = "/f"\nextra = 1\n', "not toml [", "x" * 8193):
            with self.subTest(broken=broken[:20]):
                self.config.write_text(broken)
                self.assertEqual(cl.activity_scope(self.kovan, {}), (True, None), "anything else manages every socket")
        self.config.unlink()
        self.config.mkdir()
        self.assertEqual(cl.activity_scope(self.kovan, {}), (True, None))

    def test_open_gives_the_monitor_on_a_managed_socket(self):
        sock = str(self.root / "s")
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.root), "PYTHONPATH": str(HERE)}
        base = [sys.executable, "-B", "-m", "kovan_iterm2.core_link", "--kovan", str(self.kovan), "-S", sock,
                "--dry-run"]
        plain = subprocess.run(base, capture_output=True, text=True, cwd=HERE, timeout=20, env=env)
        self.assertIn("-CC attach-session", plain.stdout, plain.stderr)
        fed = subprocess.run(base, capture_output=True, text=True, cwd=HERE, timeout=20,
                             env={**env, "KOVAN_ACTIVITY_FILE": "/x"})
        self.assertEqual(fed.returncode, 0, fed.stderr)
        self.assertTrue(fed.stdout.strip().endswith(f"{self.kovan} -S {sock} desk"), fed.stdout)
        self.assertNotIn("-CC", fed.stdout)
        self.assertIn("managed", fed.stderr)


@unittest.skipUnless(installed_kovan(), "NOT RUN: no installed kovan with its core on PATH")
class RealControlMode(unittest.TestCase):
    """The command attach_argv builds, run as iTerm2 runs it (on a pty), against the installed core."""

    def setUp(self):
        self.core = cl.checked_core(installed_kovan())
        self.dir = private_dir("kc-cc-")
        self.socket = str(self.dir / "s")
        self.env = {"PATH": "/usr/bin:/bin", "HOME": str(self.dir), "TERM": "xterm-256color"}
        subprocess.run([str(self.core), "-f", "/dev/null", "-S", self.socket, "new-session", "-d", "-s", "t1",
                        "/bin/sh"], check=True, env=self.env, timeout=10)
        self.addCleanup(subprocess.run, [str(self.core), "-S", self.socket, "kill-server"], env=self.env,
                        capture_output=True, timeout=10)

    def converse(self, argv, commands):
        master, slave = sized_pty()
        proc = subprocess.Popen(argv, stdin=slave, stdout=slave, stderr=slave, env=self.env, close_fds=True)
        os.close(slave)
        out = self.drain(master, 1.0)
        for command in commands + ["detach-client"]:
            try:
                os.write(master, (command + "\n").encode())
            except OSError:
                break                      # the client has already gone (for example, attach refused)
            out += self.drain(master, 0.6)
        try:
            proc.wait(timeout=5)
        finally:
            if proc.poll() is None:
                proc.kill()
            os.close(master)
        return proc.returncode, out

    @staticmethod
    def drain(fd, seconds):
        out, end = b"", time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([fd], [], [], 0.1)
            if not ready:
                continue
            try:
                chunk = os.read(fd, 65536)
            except OSError:
                break
            if not chunk:
                break
            out += chunk
        return out.decode(errors="replace")

    def pane_text(self):
        time.sleep(0.4)
        return subprocess.run([str(self.core), "-S", self.socket, "capture-pane", "-p", "-t", "t1"],
                              capture_output=True, text=True, env=self.env, timeout=10).stdout

    def tmux(self, *args):
        return subprocess.run([str(self.core), "-S", self.socket, *args], capture_output=True, text=True,
                              env=self.env, timeout=10).stdout

    def test_detach_reattach(self):
        """PARITY 212: detaching the -CC client (iTerm2 Detach = detach-client) leaves the session, its windows (the
        native tabs) and its panes running; attaching again shows the same windows and panes, with the same pids."""
        subprocess.run([str(self.core), "-S", self.socket, "new-window", "-d", "-t", "t1", "/bin/sh"], check=True,
                       env=self.env, timeout=10)
        layout = "#{session_id} #{window_id} #{pane_id} #{pane_pid}"
        before = self.tmux("list-panes", "-s", "-t", "t1", "-F", layout)
        self.assertEqual(len(before.splitlines()), 2, before)
        argv = cl.attach_argv(self.core, cl.check_target(cl.Target(socket=self.socket, session="t1")))
        for attach in ("first", "again"):
            rc, out = self.converse(argv, ["list-clients -F 'CLIENT_#{client_control_mode}_#{session_name}'",
                                           "list-windows -F 'WINDOW_#{window_id}'"])
            self.assertEqual(rc, 0, out)
            self.assertIn("%session-changed $0 t1", out, attach)
            self.assertIn("CLIENT_1_t1", out, f"{attach}: one control-mode client on t1 while attached")
            for window in sorted({line.split()[1] for line in before.splitlines()}):
                self.assertIn(f"WINDOW_{window}", out, f"{attach}: the same window, so the same native tab")
            self.assertIn("%exit", out, f"{attach}: detach-client ends the control-mode client")
            self.assertEqual(self.tmux("list-clients"), "", f"{attach}: no client after the detach")
            self.assertEqual(self.tmux("list-sessions", "-F", "#{session_name}"), "t1\n",
                             f"{attach}: the session survives the detach and no session is added")
            self.assertEqual(self.tmux("list-panes", "-s", "-t", "t1", "-F", layout), before,
                             f"{attach}: same windows, panes and pids after the detach")

    def test_the_client_speaks_control_mode_to_the_core(self):
        argv = cl.attach_argv(self.core, cl.check_target(cl.Target(socket=self.socket, session="t1")))
        rc, out = self.converse(argv, ["list-sessions", 'send-keys -t t1 "echo LINK_TYPED" Enter'])
        self.assertEqual(rc, 0, out)
        self.assertIn("\x1bP1000p", out, "the DCS that starts iTerm2's tmux integration")
        self.assertIn("%session-changed $0 t1", out)
        self.assertIn("LINK_TYPED", self.pane_text(), "a read-write client reaches the pane")

    def test_why_read_only_is_not_attach_r(self):
        """The measured reason for using KOVAN's monitor: a read-only tmux client lifts its own flag."""
        argv = cl.attach_argv(self.core, cl.Target(socket=self.socket, session="t1")) + ["-r"]
        rc, out = self.converse(argv, ["switch-client -r", 'send-keys -t t1 "echo RO_ESCAPED" Enter'])
        self.assertIn("RO_ESCAPED", self.pane_text(), "if this ever fails, tmux closed the escape; -r is still not used")

    def test_the_read_only_monitor_never_reaches_a_pane(self):
        argv = cl.monitor_argv(installed_kovan(), cl.Target(socket=self.socket))
        master, slave = sized_pty()
        proc = subprocess.Popen(argv, stdin=slave, stdout=slave, stderr=slave, env={**self.env, "LANG": "en_US.UTF-8"},
                                start_new_session=True)
        os.close(slave)
        try:
            screen = self.drain(master, 3.0)
            self.assertIsNone(proc.poll(), screen)
            self.assertIn("Read only", screen)
            for keys in (b"echo MON_TYPED\r", b"iecho MON_I\r"):
                os.write(master, keys)
                time.sleep(0.6)
            pane = self.pane_text()
            self.assertNotIn("MON_TYPED", pane)
            self.assertNotIn("MON_I", pane)
            clients = subprocess.run([str(self.core), "-S", self.socket, "list-clients"], capture_output=True,
                                     text=True, env=self.env, timeout=10).stdout
            self.assertEqual(clients.strip(), "", "the monitor attaches no tmux client")
        finally:
            os.killpg(proc.pid, 15)
            proc.wait(timeout=5)
            os.close(master)

    def test_no_server_is_started_from_a_tmux_conf(self):
        other = str(self.dir / "absent")
        (self.dir / ".tmux.conf").write_text("new-session -d -s rogue\n")
        argv = cl.attach_argv(self.core, cl.Target(socket=other))
        run = subprocess.run(argv[:argv.index("-CC")] + ["-C", "attach-session"], stdin=subprocess.DEVNULL,
                             capture_output=True, text=True, env=self.env, timeout=10)
        self.assertNotEqual(run.returncode, 0)
        ls = subprocess.run([str(self.core), "-S", other, "ls"], capture_output=True, text=True, env=self.env,
                            timeout=10)
        self.assertNotIn("rogue", ls.stdout)
        self.assertNotEqual(ls.returncode, 0, "no server is left running")

    def test_a_session_name_is_exact_not_a_prefix(self):
        subprocess.run([str(self.core), "-f", "/dev/null", "-S", self.socket, "new-session", "-d", "-s", "t1e2e",
                        "/bin/sh"], check=True, env=self.env, timeout=10)
        argv = cl.attach_argv(self.core, cl.Target(socket=self.socket, session="t1e"))
        rc, out = self.converse(argv, [])
        self.assertNotIn("%session-changed", out, "t1e must not attach t1e2e")
        self.assertNotEqual(rc, 0)

    def test_dry_run_prints_the_core_command(self):
        run = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.core_link", "--kovan", str(installed_kovan()),
                              "-S", self.socket, "-t", "t1", "--dry-run"], capture_output=True, text=True,
                             cwd=HERE, timeout=20, env={**self.env, "PYTHONPATH": str(HERE)})
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.split()[:7], ["/usr/bin/env", "-u", "TMUX", "-u", "TMUX_PANE", str(self.core), "-f"])
        self.assertIn("-CC attach-session -t =t1", run.stdout)


class Reuse(unittest.TestCase):
    """A window is reused only when its process is the client itself: the session marker alone can be set by any
    program's output (OSC 1337 SetUserVar), so it never decides on its own."""

    def test_only_the_exact_client_process_counts(self):
        child = subprocess.Popen(["/bin/sleep", "30"])
        self.addCleanup(child.wait)
        self.addCleanup(child.kill)
        args = cl.process_args(child.pid)
        self.assertTrue(cl.runs_client(args, ["/bin/sleep", "30"]))
        self.assertFalse(cl.runs_client(args, ["/bin/sleep", "3"]))
        self.assertFalse(cl.runs_client(args, ["/bin/sleep"]))

    def test_a_marker_on_a_foreign_process_is_not_the_client(self):
        # What a forged window shows: the right marker, but a shell or any other program behind it.
        shell = subprocess.Popen(["/bin/sh", "-c", "sleep 30"])
        self.addCleanup(shell.wait)
        self.addCleanup(shell.kill)
        argv = cl.attach_argv("/opt/k/lib/kovan/tmux", cl.Target(server="kovan"))
        self.assertFalse(cl.runs_client(cl.process_args(shell.pid), argv))

    def test_no_pid_or_a_gone_process_is_not_the_client(self):
        argv = ["/bin/sleep", "30"]
        for pid in (None, 0, -1, "42", 2 ** 31 - 2):
            self.assertIsNone(cl.process_args(pid), pid)
            self.assertFalse(cl.runs_client(cl.process_args(pid), argv), pid)


class WhatOpensAgain(unittest.TestCase):
    """The choice alone; the shapes are those of the iterm2 package. The real window: tests/e2e_iterm2.py."""

    def test_the_workspace_comes_to_the_front_and_not_the_gateway(self):
        from types import SimpleNamespace as N
        gateway, other = N(session_id="gate"), N(session_id="other-gate")
        connections = [N(connection_id="c0", owning_session=None), N(connection_id="c1", owning_session=other),
                       N(connection_id="c2", owning_session=gateway)]

        def tab(name, connection):
            return N(current_session=name, tmux_connection_id=connection)
        first, second = tab("first", "c2"), tab("second", "c2")
        plain = N(tabs=[tab(gateway, None)], current_tab=None)
        foreign = N(tabs=[tab("not ours", "c1")], current_tab=None)
        ours = N(tabs=[first, second], current_tab=second)
        self.assertEqual(cl.workspace_session([plain, foreign, ours], connections, gateway), "second")
        ours.current_tab = None
        self.assertEqual(cl.workspace_session([plain, foreign, ours], connections, gateway), "first")
        self.assertIs(cl.workspace_session([plain, foreign], connections, gateway), gateway, "nothing is shown yet")


if __name__ == "__main__":
    unittest.main()
