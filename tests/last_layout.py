#!/usr/bin/env python3
"""`kovan start` after a server was killed: the kept layout is offered at a real terminal, Enter brings it back under its own
name, and nothing else does. Real servers, real kills; nobody's session is touched."""
import json
import os
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
from fcntl import ioctl
from pathlib import Path

KOVAN = os.path.realpath(os.environ.get("KOVAN_BIN", "target/debug/kovan"))
CORE = shutil.which("tmux")
base = os.path.realpath(os.environ.get("TMPDIR") or "/tmp")
ROOT = Path(tempfile.mkdtemp(prefix="kv-last.", dir=base if len(base) <= 64 else os.path.realpath("/tmp")))
ENV = {"PATH": os.environ["PATH"], "HOME": str(ROOT), "XDG_STATE_HOME": str(ROOT / "state"), "XDG_RUNTIME_DIR": str(ROOT / "run"),
       "SHELL": "/bin/sh", "TERM": "xterm-256color", "LANG": "en_US.UTF-8"}
QUESTION = "Its layout was kept"
views, servers = [], []


def fail(why):
    print(f"FAIL last_layout.py: {why}", file=sys.stderr)
    sys.exit(1)


def core(sock, *args, check=False):
    done = subprocess.run([CORE, "-S", str(sock), *args], env=ENV, capture_output=True, text=True, timeout=20)
    if check and done.returncode:
        fail(f"tmux {args}: {done.stderr}")
    return done.stdout.strip()


def until(what, look, limit=20):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        found = look()
        if found:
            return found
        time.sleep(0.05)
    fail(f"not in {limit} s: {what}")


class Terminal:
    """A person's terminal with one command in it."""

    def __init__(self, *args, early=b"", **more):
        self.pid, self.fd = pty.fork()
        if not self.pid:
            os.chdir(ROOT)
            os.execve(KOVAN, [KOVAN, *map(str, args)], {**ENV, **more})
        os.set_inheritable(self.fd, False)   # else a later terminal holds this one open, and its program cannot end
        ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
        self.seen, self.code = "", None
        views.append(self)
        if early:
            os.write(self.fd, early)

    def read(self):
        while select.select([self.fd], [], [], 0.02)[0]:
            try:
                got = os.read(self.fd, 65536)
            except OSError:
                got = b""
            if not got:
                break
            self.seen += got.decode(errors="replace")
        if self.code is None:
            done, status = os.waitpid(self.pid, os.WNOHANG)
            if done:
                self.code = os.waitstatus_to_exitcode(status)
        return self.seen

    def sees(self, text, limit=20):
        until(f"{text!r} on the screen, which has {self.seen[-600:]!r}", lambda: text in self.read(), limit)

    def key(self, keys):
        os.write(self.fd, keys)

    def answer(self, keys):
        """As a person does who has read the question."""
        time.sleep(0.5)
        self.key(keys)

    def ends(self, limit=20):
        until("the end of the command", lambda: (self.read(), self.code is not None)[1], limit)
        return self.code


def layout(sock, session):
    """Window, name, folder and task of each pane. A sidebar stands where KOVAN was started, so its folder says nothing."""
    rows = core(sock, "list-panes", "-s", "-t", f"={session}", "-F",
                "#{window_index}|#{window_name}|#{?@kovan-sidebar,sidebar,#{pane_current_path}}|#{@kovan-task}")
    return sorted(rows.splitlines())


def ours():
    """Every process whose folder is below ours. A list of the panes would miss those that a step has closed itself, and the
    children: on macOS a shell that loses its line while it forks can turn for ever, and it is the child that turns."""
    if sys.platform == "linux":
        rows = []
        for entry in Path("/proc").glob("[0-9]*"):
            try:
                rows.append((int(entry.name), os.readlink(entry / "cwd")))
            except OSError:
                pass   # gone, or somebody else's
    else:
        found = subprocess.run(["/usr/sbin/lsof", "-a", "-u", str(os.getuid()), "-d", "cwd", "-Fpn"], capture_output=True, text=True)
        rows, pid = [], 0
        for line in found.stdout.splitlines():
            if line.startswith("p"):
                pid = int(line[1:])
            elif line.startswith("n"):
                rows.append((pid, line[1:]))
    return [pid for pid, where in rows if where == str(ROOT) or where.startswith(f"{ROOT}/")]


def sessions(sock):
    return sorted(core(sock, "list-sessions", "-F", "#{session_name}").splitlines())


def kept():
    return {p.name: p.read_bytes() for p in (Path(ENV["XDG_STATE_HOME"]) / "kovan").glob("workspace-v1-auto-*.json")}


def crashed(name, session="main", stop=False):
    """A server with three windows and a sidebar, saved by itself, then killed. Gives its socket, its number and what stood in it."""
    sock = ROOT / name
    servers.append(sock)
    for folder in ("api", "docs"):
        (ROOT / "work" / folder).mkdir(parents=True, exist_ok=True)
    core(sock, "-f", "/dev/null", "new-session", "-d", "-s", session, "-n", "api", "-x", "140", "-y", "40", "-c", ROOT / "work/api", check=True)
    core(sock, "split-window", "-h", "-t", f"={session}:", "-c", ROOT / "work/docs", check=True)
    core(sock, "new-window", "-d", "-t", f"={session}:", "-n", "docs", "-c", ROOT / "work/docs", check=True)
    core(sock, "set-option", "-pt", f"={session}:docs", "@kovan-task", "Read the page", check=True)
    pid = int(core(sock, "display-message", "-p", "#{pid}"))
    before = kept()
    subprocess.run([KOVAN, "-S", sock, "-t", session, "open"], env=ENV, check=True, capture_output=True, timeout=30)

    # The name holds the number of the server. A server of the step before can keep its own layout in this very moment.
    def own():
        return [name for name in kept() if name not in before and f"-{pid}-" in name]
    until("a kept layout", own)
    file = Path(ENV["XDG_STATE_HOME"]) / "kovan" / own()[0]
    until("where it was made", lambda: file.with_suffix(".agents").exists())
    stood = layout(sock, session)
    if not stop:
        os.kill(pid, signal.SIGKILL)
        until("the end of the server", lambda: not alive(pid))
    return sock, pid, stood


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def attached(sock, session="main"):
    until(f"somebody in {session}", lambda: core(sock, "list-clients", "-t", f"={session}", "-F", "x"))


def leave(sock, view, session="main"):
    core(sock, "detach-client", "-s", f"={session}")
    if view.ends():
        fail(f"rc {view.code}: {view.seen[-600:]}")


def enter_brings_it_back():
    sock, _, stood = crashed("enter")
    file, = kept()
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    if sessions(sock):
        fail(f"something stands before the answer: {sessions(sock)}")
    if "2 windows, 3 panes, saved just now" not in view.seen:
        fail(f"the words: {view.seen}")
    view.answer(b"\r")
    attached(sock)
    if layout(sock, "main") != stood or sessions(sock) != ["main"]:
        fail(f"{sessions(sock)}: {layout(sock, 'main')}, before {stood}")
    until("the kept file retired", lambda: file not in kept())
    leave(sock, view)
    name = file.removeprefix("workspace-v1-").removesuffix(".json")
    if f"recover-workspace {name}" in view.seen:
        fail("a layout that was brought back is offered once more")
    print("PASS  Enter brings the layout back under its own name, and opens it")


def n_begins_empty():
    sock, _, _ = crashed("no")
    was = kept()
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    view.answer(b"n")
    attached(sock)
    if [row.split("|")[1] for row in layout(sock, "main") if "|sidebar|" not in row] != ["work"]:
        fail(f"not empty: {layout(sock, 'main')}")
    leave(sock, view)
    if any(kept().get(name) != data for name, data in was.items()):
        fail("a no has touched the kept layout")
    if "recover-workspace" not in view.seen:
        fail("after a no the way by hand is not named")
    print("PASS  n begins empty, and the kept layout stays")


def a_key_from_before_the_question_is_no_answer():
    # One letter without an Enter: it lies in the terminal, and is there the moment the program reads single keys.
    sock, _, _ = crashed("letter")
    view = Terminal("-S", sock, "start", early=b"n")
    view.sees(QUESTION)
    time.sleep(1)
    view.read()
    if view.code is not None or sessions(sock):
        fail("an n from before the question has answered it")
    view.answer(b"\x03")
    view.ends()
    print("PASS  an n that was typed before the question is no answer")


def what_was_typed_before_does_not_count():
    sock, _, _ = crashed("ahead")
    view = Terminal("-S", sock, "start", early=b"\r\rn\r")
    view.sees(QUESTION)
    view.key(b"\r")   # nobody has read it so fast
    time.sleep(1)
    view.read()
    if view.code is not None or sessions(sock):
        fail("keys from before the question have answered it")
    view.key(b"ls -la\r")
    time.sleep(1)
    if view.code is not None or sessions(sock):
        fail("a line for the shell was taken for an answer")
    view.key(b"\x03")
    if not view.ends():
        fail("Ctrl-C is no success")
    if sessions(sock):
        fail(f"Ctrl-C leaves {sessions(sock)}")
    again = Terminal("-S", sock, "start")
    again.sees(QUESTION)
    again.answer(b"n")
    attached(sock)
    leave(sock, again)
    print("PASS  keys from before are no answer, Ctrl-C leaves, and the next start asks again")


def a_living_server_is_not_called_gone():
    # Stopped, and its socket is away: it says nothing and is alive.
    sock, pid, _ = crashed("silent", stop=True)
    os.kill(pid, signal.SIGSTOP)
    sock.rename(ROOT / "silent.away")
    view = Terminal("-S", sock, "start")
    try:
        attached(sock)
        if QUESTION in view.read():
            fail("the layout of a living server was offered")
        leave(sock, view)
    finally:
        os.kill(pid, signal.SIGCONT)
        os.kill(pid, signal.SIGKILL)
    print("PASS  a server that is silent and alive is not called gone")


def two_starts_restore_once():
    sock, _, stood = crashed("two")
    first, second = Terminal("-S", sock, "start"), Terminal("-S", sock, "start")
    first.sees(QUESTION)
    second.sees(QUESTION)
    second.answer(b"\r")
    attached(sock)
    if layout(sock, "main") != stood:
        fail(f"the second one: {layout(sock, 'main')}")
    first.answer(b"\r")
    first.sees("Nothing was brought back")
    until("both in it", lambda: len(core(sock, "list-clients", "-F", "x").splitlines()) == 2)
    if sessions(sock) != ["main"] or layout(sock, "main") != stood:
        fail(f"{sessions(sock)}: {layout(sock, 'main')}")
    leave(sock, first)
    print("PASS  two at once: it comes back once, and both are in it")


def ctrl_c_ends_nobody():
    sock, _, _ = crashed("leave")
    first = Terminal("-S", sock, "start")
    first.sees(QUESTION)
    second = Terminal("-S", sock, "start")
    second.sees(QUESTION)
    second.answer(b"n")
    attached(sock)
    pane = core(sock, "list-panes", "-t", "=main:", "-F", "#{?@kovan-sidebar,,#{pane_id}}").strip()
    core(sock, "send-keys", "-t", pane, "exec sleep 600", "Enter", check=True)
    until("work in it", lambda: core(sock, "display-message", "-p", "-t", pane, "#{pane_current_command}") == "sleep")
    leave(sock, second)   # nobody looks at it, and it goes on
    first.key(b"\x03")
    if not first.ends():
        fail("Ctrl-C is no success")
    if core(sock, "display-message", "-p", "-t", pane, "#{pane_current_command}") != "sleep":
        fail("Ctrl-C at the question has ended the work of somebody else")
    print("PASS  Ctrl-C at the question ends nobody's work")


def beside():
    sheet, = (Path(ENV["XDG_STATE_HOME"]) / "kovan").glob("workspace-v1-auto-*-main.agents")
    return sheet


def rewritten(change):
    """What another computer, or this one before its last start, would have written beside the layout."""
    data = json.loads(beside().read_text())
    change(data)
    beside().write_text(json.dumps(data))


def nobody_waits_for_the_one_who_reads():
    sock, _, stood = crashed("reads")
    (ROOT / "work/docs").rename(ROOT / "work/docs-away")
    first = Terminal("-S", sock, "start")
    first.sees(QUESTION)
    first.answer(b"\r")
    first.sees("Enter opens it")   # a folder is gone, and the person reads which
    elsewhere = ROOT / "elsewhere"
    servers.append(elsewhere)
    for where, name in ((elsewhere, "other"), (sock, "main")):
        done = subprocess.run([KOVAN, "-S", where, "start", "--detach", name], env=ENV, cwd=ROOT, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
        if done.returncode:
            fail(f"a start beside somebody who reads: {done}")
    first.answer(b"\x03")
    if first.ends():
        fail(f"rc {first.code} after a Ctrl-C at the second question")
    if core(sock, "list-clients") or len(layout(sock, "main")) != len(stood) or "nobody is in it" not in first.seen:
        fail(f"Ctrl-C at the second question: {first.seen[-300:]}")
    again = Terminal("-S", sock, "start")
    attached(sock)
    if QUESTION in again.read():
        fail("asked again although it stands")
    leave(sock, again)
    (ROOT / "work/docs-away").rename(ROOT / "work/docs")
    print("PASS  nobody waits while a person reads what is gone, and a Ctrl-C there opens nothing")


def only_what_is_proven_is_offered():
    sock, _, _ = crashed("other-computer")
    rewritten(lambda data: data["made"].update(computer="0" * 64))
    view = Terminal("-S", sock, "start")
    attached(sock)
    if QUESTION in view.read():
        fail("the layout of another computer was offered")
    leave(sock, view)
    if "recover-workspace" not in view.seen:
        fail("the layout of another computer is not named")
    ENV["XDG_STATE_HOME"] += "-old"
    sock, _, _ = crashed("older-kovan")
    rewritten(lambda data: data.pop("made"))
    view = Terminal("-S", sock, "start")
    attached(sock)
    if QUESTION in view.read():
        fail("a layout that does not say where it was made was offered")
    leave(sock, view)
    ENV["XDG_STATE_HOME"] += "-boot"
    # The computer has started again, and the number of the server is that of somebody else now.
    sock, pid, stood = crashed("restarted")
    rewritten(lambda data: data["made"].update(boot="0" * 64))
    for file in list(beside().parent.glob(f"*-{pid}-main.*")):
        file.rename(file.with_name(file.name.replace(f"-{pid}-", f"-{os.getpid()}-")))
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    view.answer(b"\r")
    attached(sock)
    if layout(sock, "main") != stood:
        fail(f"after a restart of the computer: {layout(sock, 'main')}")
    leave(sock, view)
    print("PASS  offered after a restart of this computer; not from another one, not when it does not say")


def the_settings_of_the_person_hold():
    sock, _, _ = crashed("settings")
    (ROOT / ".tmux.conf").write_text("set -g @mine yes\nset -s exit-empty off\n")
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    view.answer(b"\r")
    attached(sock)
    if core(sock, "show-options", "-gv", "@mine") != "yes":
        fail("a server of the person has lost their settings")
    leave(sock, view)
    (ROOT / ".tmux.conf").rename(ROOT / "tmux.conf.was")
    print("PASS  a server of the person comes back with their settings")


def a_step_that_fails_leaves_the_name_free():
    sock, _, _ = crashed("half")
    was = kept()
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    # From now on each new session goes the moment it is there, so the building breaks off behind its first step.
    settings = ROOT / ".tmux.conf"
    settings.write_text("set-hook -g after-new-session kill-session\n")
    view.answer(b"\r")
    if not view.ends(40):
        fail(f"a half recovery is no success: {view.seen[-500:]}")
    if "main" in sessions(sock):
        fail(f"the name is not free: {sessions(sock)}")
    if any(kept().get(name) != data for name, data in was.items()):
        fail("a recovery that failed has touched the kept layout")
    settings.rename(ROOT / "tmux.conf.half")
    core(sock, "kill-server")
    # Now the first window stands, and each one after it goes at once.
    ENV["XDG_STATE_HOME"] += "-window"
    sock, _, _ = crashed("half-built")
    was = kept()
    view = Terminal("-S", sock, "start")
    view.sees(QUESTION)
    settings.write_text("set-hook -g after-new-window kill-window\n")
    view.answer(b"\r")
    if not view.ends(40):
        fail(f"half a layout is no success: {view.seen[-500:]}")
    settings.rename(ROOT / "tmux.conf.half-built")
    if "main" in sessions(sock) or not sessions(sock):
        fail(f"what was built has the good name, or is gone: {sessions(sock)}")
    if any(kept().get(name) != data for name, data in was.items()):
        fail("half a recovery has touched the kept layout")
    core(sock, "kill-server")
    print("PASS  a step that fails: the name is free, the kept layout is as it was")


def without_a_person_nothing_is_asked():
    sock, _, _ = crashed("pipe")
    done = subprocess.run([KOVAN, "-S", sock, "start"], env=ENV, cwd=ROOT, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
    if not done.returncode or QUESTION in done.stdout + done.stderr:
        fail(f"a pipe was asked: {done}")
    done = subprocess.run([KOVAN, "-S", sock, "start", "--detach"], env=ENV, cwd=ROOT, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
    if done.returncode or QUESTION in done.stdout + done.stderr or "recover-workspace" not in done.stderr:
        fail(f"--detach: {done}")
    other = crashed("other", session="studio")[0]
    view = Terminal("-S", other, "start")
    attached(other)
    if QUESTION in view.read():
        fail("the layout of another session was offered as main")
    leave(other, view)
    if "recover-workspace" not in view.seen:
        fail("the other session is not named")
    print("PASS  no question in a pipe, with --detach, or for another session")


def it_speaks_turkish():
    sock, _, _ = crashed("turkish")
    view = Terminal("-S", sock, "start", KOVAN_LANGUAGE="tr")
    view.sees("Düzeni saklandı: 2 pencere, 3 panel, kayıt az önce")
    view.answer(b"n")
    attached(sock)
    leave(sock, view)
    print("PASS  in Turkish, too")


try:
    if not CORE:
        print("SKIP  no tmux on PATH")
        sys.exit(0)
    for step in (enter_brings_it_back, n_begins_empty, a_key_from_before_the_question_is_no_answer,
                 what_was_typed_before_does_not_count, a_living_server_is_not_called_gone,
                 two_starts_restore_once, ctrl_c_ends_nobody, nobody_waits_for_the_one_who_reads, only_what_is_proven_is_offered,
                 the_settings_of_the_person_hold, a_step_that_fails_leaves_the_name_free, without_a_person_nothing_is_asked, it_speaks_turkish):
        ENV["XDG_STATE_HOME"] = str(ROOT / "state" / step.__name__)
        step()
finally:
    for sock in servers:
        if sock.exists():
            core(sock, "kill-server")
    for view in views:
        if view.code is None:
            os.close(view.fd)   # else a last picture waits for a reader, and the program with it
            try:
                os.kill(view.pid, signal.SIGKILL)
                os.waitpid(view.pid, 0)
            except (ProcessLookupError, ChildProcessError):
                pass
    time.sleep(0.3)   # most of them have gone with their line
    for pid in ours():
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    shutil.rmtree(ROOT, ignore_errors=True)
