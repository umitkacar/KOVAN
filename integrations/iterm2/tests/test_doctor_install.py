"""doctor's check list and install.sh, in a private HOME (install runs for real, offline: --no-deps)."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))

from kovan_iterm2 import doctor  # noqa: E402
from tests.test_core_link import installed_kovan  # noqa: E402

KOVAN = installed_kovan()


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


def fake_install(root):
    """A kovan with a working core in the bin layout: the core is a script that answers -V."""
    kovan = root / "inst/bin/kovan"
    core = root / "inst/lib/kovan/tmux"
    for path, body in ((kovan, "#!/bin/sh\nexit 0\n"), (core, "#!/bin/sh\necho 'tmux 3.6-kovan'\n")):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body)
        path.chmod(0o755)
    return kovan


class Doctor(unittest.TestCase):
    def setUp(self):
        self.home = private_dir("kd-home-")

    def by_name(self, results):
        return {name: ok for ok, name, _ in results}

    def test_every_check_reports_and_fails_until_fixed(self):
        kovan = fake_install(self.home)
        results = self.by_name(doctor.checks(self.home, str(kovan), read_pref=lambda key: "0"))
        self.assertTrue(results["kovan"])
        self.assertTrue(results["kovan core"])
        self.assertFalse(results["iTerm2 Python API"])
        self.assertFalse(results["AutoLaunch entry"])
        launcher = self.home / doctor.AUTOLAUNCH
        launcher.parent.mkdir(parents=True)
        launcher.write_text("print('someone else')\n")
        results = self.by_name(doctor.checks(self.home, str(kovan), read_pref=lambda key: "1"))
        self.assertTrue(results["iTerm2 Python API"])
        self.assertFalse(results["AutoLaunch entry"], "a foreign launcher is not KOVAN's")
        launcher.write_text(doctor.MARK + "\n")
        self.assertTrue(self.by_name(doctor.checks(self.home, str(kovan), read_pref=lambda key: "1"))["AutoLaunch entry"])

    def test_a_missing_core_fails(self):
        kovan = fake_install(self.home)
        (self.home / "inst/lib/kovan/tmux").unlink()
        results = self.by_name(doctor.checks(self.home, str(kovan), read_pref=lambda key: "1"))
        self.assertFalse(results["kovan core"])

    @unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
    def test_the_machines_file_is_judged_by_kovan(self):
        file = self.home / "m.toml"

        def judged(text, kovan=str(KOVAN)):
            file.write_text(text)
            results = doctor.checks(self.home, kovan, str(file), read_pref=lambda key: "1")
            (found,) = [(ok, said) for ok, name, said in results if name == "machines file"]
            return found

        good = '[[machine]]\nname = "a"\n\n[[machine]]\nname = "b"\nssh = "lab"\n'
        self.assertEqual(judged(good), (True, f"{file}: 2 machine(s)"))
        self.assertEqual(judged('[[machine]]\nname = "a"\ncolor = "red"\n'), (False, f"{file}: invalid machines TOML"))
        self.assertFalse(judged(good, str(self.home / "none"))[0], "without a kovan nothing can read the file")

    def test_versions_compare_numerically(self):
        self.assertGreaterEqual(doctor._version_tuple("2.13"), doctor.MIN_ITERM2_PACKAGE)
        self.assertGreaterEqual(doctor._version_tuple("2.20.1"), doctor.MIN_ITERM2_PACKAGE)
        self.assertLess(doctor._version_tuple("2.9"), doctor.MIN_ITERM2_PACKAGE)
        self.assertLess(doctor._version_tuple("2.9b3"), doctor.MIN_ITERM2_PACKAGE)


class Install(unittest.TestCase):
    def setUp(self):
        self.home = private_dir("ki-home-")
        self.env = {"PATH": "/opt/homebrew/bin:/usr/bin:/bin", "HOME": str(self.home), "TMPDIR": str(self.home)}

    def install(self, *args):
        return subprocess.run(["/bin/sh", str(HERE / "install.sh"), *args], capture_output=True, text=True,
                              env=self.env, timeout=300)

    def test_dry_run_changes_nothing(self):
        run = self.install("--dry-run")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("would write:", run.stdout)
        self.assertEqual(sorted(p.name for p in self.home.iterdir()), [])

    def test_offline_install_writes_only_its_prefix_and_the_launcher(self):
        prefix = self.home / "prefix"
        run = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(run.returncode, 0, run.stderr)
        launcher = self.home / doctor.AUTOLAUNCH
        self.assertTrue(launcher.is_file())
        self.assertEqual(launcher.read_text().splitlines()[0], doctor.MARK)
        self.assertIn('"-P", "-m", "kovan_iterm2.autolaunch"', launcher.read_text())
        self.assertIn("-P -m kovan_iterm2.cli", (prefix / "bin/kovan-iterm2").read_text())
        self.assertEqual(oct(launcher.stat().st_mode & 0o777), "0o600")
        self.assertEqual(oct(prefix.stat().st_mode & 0o777), "0o700")
        check = subprocess.run([str(prefix / "venv/bin/python"), "-c", "import kovan_iterm2.core_link as c; print(c.VARIABLE)"],
                               capture_output=True, text=True, env=self.env, timeout=30, cwd="/")
        self.assertEqual(check.stdout.strip(), "user.kovan_core", check.stderr)
        self.assertTrue(os.access(prefix / "bin/kovan-iterm2", os.X_OK))
        links = [str(p) for p in self.home.rglob("*") if p.is_symlink()]
        self.assertEqual(links, [], "the install makes no symbolic link (venv --copies)")
        top = sorted(p.name for p in self.home.iterdir())
        self.assertEqual(top, ["Library", "prefix"], "nothing else in HOME")
        again = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(sorted(p.name for p in self.home.iterdir()), ["Library", "prefix"])
        self.assertEqual(oct(prefix.stat().st_mode & 0o777), "0o700")

    def test_a_foreign_launcher_is_left_alone(self):
        launcher = self.home / doctor.AUTOLAUNCH
        launcher.parent.mkdir(parents=True)
        launcher.write_text("print('mine')\n")
        run = self.install("--prefix", str(self.home / "prefix"), "--no-deps")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(launcher.read_text(), "print('mine')\n")
        self.assertIn("left unchanged", run.stderr)

    def fake_kovan(self, name="kovan"):
        exe = self.home / "kovan-prefix" / "bin" / name
        exe.parent.mkdir(parents=True, exist_ok=True)
        exe.write_text("#!/bin/sh\nexit 0\n")
        exe.chmod(0o755)
        return exe

    def test_kovan_given_is_recorded_for_autolaunch(self):
        prefix, exe = self.home / "prefix", self.fake_kovan()
        run = self.install("--prefix", str(prefix), "--no-deps", "--kovan", str(exe))
        self.assertEqual(run.returncode, 0, run.stderr)
        pin = prefix / "kovan.path"
        self.assertEqual(pin.read_text(), f"{exe}\n")
        self.assertEqual(oct(pin.stat().st_mode & 0o777), "0o600")
        # The installed package finds that kovan with an empty PATH, as iTerm2 started from the Dock runs it.
        found = subprocess.run([str(prefix / "venv/bin/python"), "-P", "-c",
                                "import kovan_iterm2.core_link as c; print(c.kovan_executable())"],
                               capture_output=True, text=True, env={"PATH": "", "HOME": str(self.home)},
                               timeout=30, cwd="/")
        self.assertEqual(found.stdout.strip(), str(exe), found.stderr)

    def test_kovan_on_path_is_recorded_and_a_pinless_reinstall_drops_the_record(self):
        prefix, exe = self.home / "prefix", self.fake_kovan()
        self.env["PATH"] = f"{exe.parent}:{self.env['PATH']}"
        run = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual((prefix / "kovan.path").read_text(), f"{exe}\n")
        exe.rename(exe.with_name("gone"))
        again = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertFalse((prefix / "kovan.path").exists(), "no kovan now: the old record is moved aside")

    def test_bad_kovan_is_refused_and_writes_nothing(self):
        exe = self.fake_kovan()
        plain = self.fake_kovan("plain")
        plain.chmod(0o644)
        for bad, code in (("relative/kovan", 64), (str(exe) + "$x", 64), (str(self.home / "absent"), 66),
                          (str(plain), 66)):
            with self.subTest(bad=bad):
                self.assertEqual(self.install("--prefix", str(self.home / "prefix"), "--kovan", bad).returncode, code)
        self.assertEqual(self.install("--kovan").returncode, 64)
        self.assertFalse((self.home / "prefix").exists())

    def trash(self):
        import platform
        return self.home / ".Trash" if platform.system() == "Darwin" else self.home / ".local/share/Trash/files"

    def test_uninstall_moves_launcher_and_prefix_to_the_trash(self):
        prefix = self.home / "prefix"
        self.assertEqual(self.install("--prefix", str(prefix), "--no-deps").returncode, 0)
        launcher = self.home / doctor.AUTOLAUNCH
        dry = self.install("--uninstall", "--prefix", str(prefix), "--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertTrue(launcher.is_file() and prefix.is_dir(), "a dry run moves nothing")
        run = self.install("--uninstall", "--prefix", str(prefix))
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertFalse(launcher.exists())
        self.assertFalse(prefix.exists())
        moved = sorted(p.name.split(".")[0] for p in self.trash().iterdir())
        self.assertEqual(moved, ["kovan-iterm2", "kovan_iterm2"], "both kept in the Trash, nothing deleted")
        again = self.install("--uninstall", "--prefix", str(prefix))
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertIn("nothing to uninstall", again.stdout)

    def test_uninstall_in_a_shared_prefix_moves_only_what_install_wrote(self):
        shared = self.home / ".local"
        (shared / "bin").mkdir(parents=True)
        (shared / "share/other-app").mkdir(parents=True)
        (shared / "bin/other-tool").write_text("x")
        for d in (shared, shared / "bin", shared / "share", shared / "share/other-app"):
            d.chmod(0o700)
        self.assertEqual(self.install("--prefix", str(shared), "--no-deps").returncode, 0)
        self.assertFalse((shared / ".kovan-iterm2-prefix").exists(), "install did not create this prefix")
        run = self.install("--uninstall", "--prefix", str(shared))
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue((shared / "bin/other-tool").is_file(), "a foreign file stays in place")
        self.assertTrue((shared / "share/other-app").is_dir())
        for part in ("venv", "bin/kovan-iterm2", "kovan.path"):
            self.assertFalse((shared / part).exists(), part)
        moved = [p for p in self.trash().iterdir() if p.name.startswith("kovan-iterm2.")]
        self.assertEqual(len(moved), 1)
        self.assertTrue((moved[0] / "venv").is_dir() and (moved[0] / "bin/kovan-iterm2").is_file())

    def test_a_prefix_install_created_but_others_wrote_into_keeps_their_files(self):
        shared = self.home / ".local"                  # absent: install creates it and writes the marker
        self.assertEqual(self.install("--prefix", str(shared), "--no-deps").returncode, 0)
        self.assertTrue((shared / ".kovan-iterm2-prefix").is_file())
        (shared / "bin/other-tool").write_text("x")    # another program installs here later
        (shared / "share").mkdir()
        run = self.install("--uninstall", "--prefix", str(shared))
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue((shared / "bin/other-tool").is_file(), "the other program's file stays")
        self.assertTrue((shared / "share").is_dir())
        for part in ("venv", "bin/kovan-iterm2", "kovan.path", ".kovan-iterm2-prefix"):
            self.assertFalse((shared / part).exists(), part)

    def test_a_prefix_install_created_carries_the_marker(self):
        prefix = self.home / "prefix"
        self.assertEqual(self.install("--prefix", str(prefix), "--no-deps").returncode, 0)
        self.assertTrue((prefix / ".kovan-iterm2-prefix").is_file())

    def test_uninstall_leaves_foreign_files_and_refuses_a_foreign_prefix(self):
        launcher = self.home / doctor.AUTOLAUNCH
        launcher.parent.mkdir(parents=True)
        launcher.write_text("print('mine')\n")
        other = self.home / "notours"
        other.mkdir()
        (other / "keep.txt").write_text("x")
        run = self.install("--uninstall", "--prefix", str(other))
        self.assertEqual(run.returncode, 73, run.stderr)
        self.assertTrue((other / "keep.txt").is_file())
        self.assertEqual(launcher.read_text(), "print('mine')\n")
        run = self.install("--uninstall", "--prefix", str(self.home / "absent"))
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(launcher.read_text(), "print('mine')\n", "a foreign AutoLaunch file is never moved")
        self.assertIn("left unchanged", run.stderr)
        self.assertEqual(self.install("--uninstall", "--kovan", "/bin/sh").returncode, 64)

    def test_a_prefix_under_a_linked_parent_installs(self):
        # macOS ships /tmp as a link to /private/tmp; the test makes no link of its own.
        if not os.path.islink("/tmp"):
            self.skipTest("/tmp is not a link on this system")
        holder = tempfile.TemporaryDirectory(dir="/tmp", prefix="ki-linked-")
        self.addCleanup(holder.cleanup)
        prefix = Path(holder.name) / "prefix"
        run = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue((prefix / "bin/kovan-iterm2").is_file())

    def test_bad_options_are_refused(self):
        self.assertEqual(self.install("--prefix").returncode, 64)
        self.assertEqual(self.install("--prefix", "relative").returncode, 64)
        self.assertEqual(self.install("--bogus").returncode, 64)
        for unsafe in ('quote"d', "dollar$x", "back\\slash", "tick`x"):
            with self.subTest(unsafe=unsafe):
                self.assertEqual(self.install("--prefix", str(self.home / unsafe)).returncode, 64)
        self.assertEqual(sorted(p.name for p in self.home.iterdir()), [], "a refused prefix writes nothing")

    def test_a_prefix_others_can_write_is_refused(self):
        for mode in (0o777, 0o775, 0o757):
            prefix = self.home / f"shared-{mode:o}"
            prefix.mkdir()
            prefix.chmod(mode)
            with self.subTest(mode=oct(mode)):
                run = self.install("--prefix", str(prefix), "--no-deps")
                self.assertEqual(run.returncode, 73, run.stderr)
                self.assertEqual(sorted(p.name for p in prefix.iterdir()), [], "nothing written into it")

    def test_an_open_folder_inside_a_private_prefix_is_refused(self):
        # A 0755 prefix may still hold a hand-made 0777 bin/ or venv/ (second read of r3, pass two): the launcher runs code
        # from there, so each is checked like the prefix.
        for inner in ("bin", "venv", "venv/bin"):
            prefix = self.home / f"prefix-{inner.replace('/', '-')}"
            (prefix / inner).mkdir(parents=True)
            prefix.chmod(0o755)
            (prefix / inner).chmod(0o777)
            with self.subTest(folder=inner):
                before = sorted(str(p.relative_to(prefix)) for p in prefix.rglob("*"))
                run = self.install("--prefix", str(prefix), "--no-deps")
                self.assertEqual(run.returncode, 73, run.stderr)
                self.assertIn("written by group or others", run.stderr)
                self.assertEqual(sorted(str(p.relative_to(prefix)) for p in prefix.rglob("*")), before)

    def test_a_group_writable_umask_does_not_lock_out_the_next_run(self):
        prefix = self.home / "prefix-umask"
        old = os.umask(0o002)
        try:
            first = self.install("--prefix", str(prefix), "--no-deps")
        finally:
            os.umask(old)
        self.assertEqual(first.returncode, 0, first.stderr)
        again = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(again.returncode, 0, again.stderr)

    def test_an_open_entry_deep_in_the_environment_is_refused(self):
        # The launcher imports from venv/lib/.../site-packages: a writable folder or file anywhere in the environment
        # is refused, not only bin/ and venv/ themselves (second read of pass two).
        for name, mode in (("lib/python3.12/site-packages", 0o777), ("lib/python3.12/site-packages/mod.py", 0o666)):
            prefix = self.home / f"prefix-deep-{oct(mode)}"
            target = prefix / "venv" / name
            if name.endswith(".py"):
                target.parent.mkdir(parents=True)
                target.write_text("x = 1\n")
            else:
                target.mkdir(parents=True)
            for folder in [prefix, *[p for p in target.parents if prefix in p.parents]]:
                if folder.is_dir():
                    folder.chmod(0o755)
            target.chmod(mode)
            with self.subTest(entry=name):
                before = sorted(str(p.relative_to(prefix)) for p in prefix.rglob("*"))
                run = self.install("--prefix", str(prefix), "--no-deps")
                self.assertEqual(run.returncode, 73, run.stderr)
                self.assertIn("can be written by group or others", run.stderr)
                self.assertEqual(sorted(str(p.relative_to(prefix)) for p in prefix.rglob("*")), before)

    def test_the_lock_pins_every_package_with_hashes(self):
        lock = (HERE / "requirements.lock").read_text()
        for package in ("iterm2==2.13", "protobuf==", "websockets=="):
            self.assertIn(package, lock)
        self.assertGreater(lock.count("--hash=sha256:"), 3)
        self.assertIn("--require-hashes -r", (HERE / "install.sh").read_text())

    def test_an_existing_prefix_keeps_its_mode(self):
        prefix = self.home / "mine"
        prefix.mkdir(mode=0o755)
        prefix.chmod(0o755)
        run = self.install("--prefix", str(prefix), "--no-deps")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(oct(prefix.stat().st_mode & 0o777), "0o755", "only a directory the script created is chmod-ed")


class GlobalOptions(unittest.TestCase):
    """`kovan-iterm2 --kovan PATH doctor` looked at the recorded kovan and said OK about another one."""

    def run_cli(self, *argv):
        import contextlib
        import io
        from kovan_iterm2 import cli
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cli.main(list(argv))
        return code, out.getvalue() + err.getvalue()

    def test_doctor_and_machines_look_at_the_kovan_that_is_named(self):
        for verb in (["doctor"], ["machines", "/no/such/machines.toml"]):
            with self.subTest(verb=verb[0]):
                code, said = self.run_cli("--kovan", "/no/such/kovan", *verb)
                self.assertNotEqual(code, 0)
                self.assertIn("/no/such/kovan does not exist", said)

    def test_an_option_without_a_meaning_is_refused(self):
        from kovan_iterm2 import doctor, machines, zoom

        def never(argv=None):       # zoom changes a font in the iTerm2 of whoever runs the tests: it must not be reached
            raise AssertionError("the verb ran although its option was not used")
        for module, name in ((doctor, "main"), (doctor, "check_up_main"), (machines, "main"), (zoom, "main")):
            self.addCleanup(setattr, module, name, getattr(module, name))
            setattr(module, name, never)
        for argv in (["-L", "work", "doctor"], ["-t", "main", "doctor"], ["-L", "work", "check-up"],
                     ["-L", "work", "machines", "/x"], ["-L", "work", "zoom", "larger"], ["--kovan", "/x", "zoom", "larger"]):
            with self.subTest(argv=argv):
                code, said = self.run_cli(*argv)
                self.assertEqual(code, 2)
                self.assertRegex(said, "takes no (server or session option|--kovan)")


if __name__ == "__main__":
    unittest.main()


from tests.test_core_link import installed_kovan  # noqa: E402

KOVAN = installed_kovan()


@unittest.skipUnless(KOVAN, "NOT RUN: no installed kovan with its core on PATH")
class CheckUp(unittest.TestCase):
    """`kovan-iterm2 check-up` = KOVAN's own check-up (unchanged, real binary) plus the iTerm2 checks (PARITY row 51)."""

    def run_check_up(self, home, *args):
        env = {"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(home), "TMUX_TMPDIR": str(home), "LANG": "C.UTF-8"}
        return subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", "--kovan", str(KOVAN), "check-up", *args],
                              cwd=HERE, env=env, capture_output=True, text=True, timeout=180, stdin=subprocess.DEVNULL)

    def test_check_up_with_iterm2_checks_l555(self):
        import json
        home = private_dir("kcu-")
        out = self.run_check_up(home, "--json")
        report = json.loads(out.stdout)
        own = json.loads(subprocess.run([str(KOVAN), "check-up", "--json"], capture_output=True, text=True,
                                        env={"PATH": f"{KOVAN.parent}:/usr/bin:/bin", "HOME": str(home)},
                                        stdin=subprocess.DEVNULL, timeout=120).stdout)
        self.assertEqual([c["id"] for c in report["kovan"]["checks"]], [c["id"] for c in own["checks"]])
        names = {c["id"]: c["status"] for c in report["iterm2"]}
        self.assertEqual(names["AutoLaunch entry"], "fail", "a fresh HOME has no launcher")
        self.assertFalse(report["ready"])
        self.assertEqual(out.returncode, 1)
        launcher = home / doctor.AUTOLAUNCH
        launcher.parent.mkdir(parents=True)
        launcher.write_text(doctor.MARK + "\n")
        report = json.loads(self.run_check_up(home, "--json").stdout)
        self.assertEqual({c["id"]: c["status"] for c in report["iterm2"]}["AutoLaunch entry"], "ok")
        self.assertEqual(report["ready"], report["kovan"]["ready"] and all(c["status"] == "ok" for c in report["iterm2"]))
        text = self.run_check_up(home)
        self.assertIn("kovan core:", text.stdout)
        self.assertIn("AutoLaunch entry:", text.stdout)
        smoke = self.run_check_up(home, "--json", "--smoke")
        self.assertIn("smoke", json.dumps(json.loads(smoke.stdout)["kovan"]), "--smoke reaches KOVAN's own check")
