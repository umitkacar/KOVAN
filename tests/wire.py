#!/usr/bin/env python3
"""A question to tmux without a program for it (src/mux/wire.rs). The answers are those of the program, nothing is started, a key
goes out once also when the line breaks behind it, and a server gets no file of the person. Real servers of this test alone; what
stands between is written here in tmux's own messages (vendor/tmux/tmux-protocol.h)."""
import contextlib
import json
import os
import pty
import re
import select
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
from fcntl import LOCK_EX, flock, ioctl
from pathlib import Path

KOVAN = os.path.realpath(os.environ.get("KOVAN_BIN", "target/debug/kovan"))
CORE = shutil.which("tmux")
base = os.path.realpath(os.environ.get("TMPDIR") or "/tmp")
# A copy of the program stays here and the next run writes over it, as in test-root.sh: it is large, and a run leaves little else.
PLACE = Path(base if len(base) <= 60 else os.path.realpath("/tmp")) / f"kv-wire-{os.getuid()}"
PLACE.mkdir(mode=0o700, exist_ok=True)
state = PLACE.lstat()
if not stat.S_ISDIR(state.st_mode) or state.st_uid != os.getuid() or state.st_mode & 0o077:
    sys.exit(f"FAIL wire.py: {PLACE} is not a folder of this test")
lock = open(PLACE / "lock", "a")
flock(lock, LOCK_EX)
ROOT = Path(tempfile.mkdtemp(prefix="r.", dir=PLACE))
ENV = {"PATH": os.environ["PATH"], "HOME": str(ROOT), "XDG_STATE_HOME": str(ROOT / "state"), "XDG_RUNTIME_DIR": str(ROOT / "run"),
       "SHELL": "/bin/sh", "TERM": "xterm-256color", "LANG": "en_US.UTF-8"}
REAL, STARTED, GOT = ROOT / "s", ROOT / "started", ROOT / "got"
VERSION, COMMAND, EXIT = 12, 200, 203
READ_OPEN, READ, READ_DONE, WRITE_OPEN, WRITE = 300, 301, 302, 303, 304


def fail(why):
    print(f"FAIL wire.py: {why}", file=sys.stderr)
    sys.exit(1)


def core(*args):
    done = subprocess.run([CORE, "-S", str(REAL), *args], env=ENV, capture_output=True, text=True, timeout=20)
    if done.returncode:
        fail(f"tmux {args}: {done.stderr}")
    return done.stdout.strip()


# KOVAN with a core that writes down each of its starts and is the real one behind that.
app = PLACE / "app"
(app / "bin").mkdir(parents=True, exist_ok=True)
(app / "lib/kovan").mkdir(parents=True, exist_ok=True)
(ROOT / "run").mkdir(mode=0o700)
shutil.copy2(KOVAN, app / "bin/kovan")
between = app / "lib/kovan/tmux"
between.write_text(f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{STARTED}'\nexec '{CORE}' \"$@\"\n")
between.chmod(0o755)


def starts():
    return STARTED.read_text().splitlines() if STARTED.exists() else []


def kovan(*args, sock=REAL, program=False, limit=20):
    STARTED.write_text("")
    env = {**ENV, **({"KOVAN_ASK_BY_PROGRAM": "1"} if program else {})}
    begun = time.monotonic()
    done = subprocess.run([app / "bin/kovan", "-S", str(sock), *args], env=env, capture_output=True, text=True, timeout=limit)
    done.took = time.monotonic() - begun
    return done


def message(kind, *numbers, data=b"", version=8):
    body = struct.pack(f"={len(numbers)}i", *numbers) + data
    return struct.pack("=IIII", kind, 16 + len(body), version, os.getpid()) + body


def messages(sock, buffer):
    """The whole messages that have come, one by one; ends with the line."""
    while True:
        while len(buffer) >= 16 and len(buffer) >= (size := struct.unpack_from("=I", buffer, 4)[0] & 0x7FFFFFFF):
            one, buffer = buffer[:size], buffer[size:]
            yield struct.unpack_from("=I", one)[0], one
        try:
            more, given, _, _ = socket.recv_fds(sock, 65536, 16)
            for one in given:   # the program hands over its input and output; macOS keeps what nobody takes
                os.close(one)
        except OSError:
            return
        if not more:
            return
        buffer += more


class Listening:
    """Something in the place of the server, each time at a new place. `serve` has one line to itself."""
    places = 0

    def __init__(self, serve):
        Listening.places += 1
        self.place = ROOT / f"line{Listening.places}"
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.bind(str(self.place))
        self.socket.listen(64)
        self.serve, self.kinds, self.lines = serve, [], 0
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        while True:
            try:
                one, _ = self.socket.accept()
            except OSError:
                return
            self.lines += 1
            threading.Thread(target=self.serve, args=(self, one), daemon=True).start()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        with contextlib.suppress(OSError):   # macOS: a socket that listens is not connected
            self.socket.shutdown(socket.SHUT_RDWR)
        self.socket.close()


def answering(*answer):
    """Waits for the command, then says this and leaves the line open for a moment."""
    def serve(self, line):
        for kind, _ in messages(line, b""):
            self.kinds.append(kind)
            if kind == COMMAND:
                try:
                    for part in answer:
                        line.sendall(part)
                except OSError:
                    pass
        line.close()
    return serve


def passing(cut=lambda kind, data: False):
    """A line to the real server. When `cut` says so of a message to it, that one still arrives, whole, and nothing comes back."""
    def serve(self, line):
        far = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        far.connect(str(REAL))
        gone = threading.Event()

        def back():
            while not gone.is_set():
                try:
                    part = far.recv(65536)
                    if not part:
                        break
                    if not gone.is_set():
                        line.sendall(part)
                except OSError:
                    break
            if not gone.is_set():
                line.close()

        threading.Thread(target=back, daemon=True).start()
        for kind, data in messages(line, b""):
            if cut(kind, data):
                gone.set()
                far.sendall(data + message(READ_DONE, struct.unpack_from("=i", data, 16)[0], 0))
                line.shutdown(socket.SHUT_RDWR)
                time.sleep(1)
                break
            try:
                far.sendall(data)
            except OSError:
                break
        far.close()
    return serve


class View:
    """The own view of an agent at a terminal."""

    def __init__(self, pin, sock):
        STARTED.write_text("")
        self.pid, self.fd = pty.fork()
        if not self.pid:
            os.execve(app / "bin/kovan", ["kovan", "-S", str(sock), "machine-join", pin, "--interactive", "--own-window", "--last"], ENV)
        ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
        self.seen = b""

    def until(self, look, limit=10):
        end = time.monotonic() + limit
        while time.monotonic() < end:
            if select.select([self.fd], [], [], 0.02)[0]:
                try:
                    self.seen += os.read(self.fd, 65536)
                except OSError:
                    return look()
            if look():
                return True
        return False

    def end(self):
        try:
            os.write(self.fd, b"\x1d")
        except OSError:
            pass
        # macOS: a terminal does not close before somebody has read what stands in it.
        done, code = os.waitpid(self.pid, os.WNOHANG)
        while not done:
            if select.select([self.fd], [], [], 0.02)[0]:
                with contextlib.suppress(OSError):
                    os.read(self.fd, 65536)
            done, code = os.waitpid(self.pid, os.WNOHANG)
        os.close(self.fd)
        return code


def steady(text):
    """Without what differs from one moment to the next."""
    return re.sub(r'"(captured|finished|evidence|printed|still|since)_ms":\d+', r'"\1_ms":0', text)


servers = []
try:
    core("-f", "/dev/null", "new-session", "-d", "-s", "work", "-n", "first", "-x", "100", "-y", "30", f"stty -icanon -echo; exec cat > '{GOT}'")
    servers.append(int(core("display-message", "-p", "#{pid}")))
    core("set-option", "-s", "exit-empty", "off")
    letters = "ğüşıöç İĞ · 表意文字 · 🐝 · \\033[1;31mred\\033[0m \\033[48;5;220mground\\033[0m"
    core("new-window", "-d", "-t", "work", "-n", "çiçek", f"printf '{letters}\\n%.0s' $(seq 60); exec cat")
    core("new-session", "-d", "-s", "other", "-x", "180", "-y", "50", "exec cat")
    time.sleep(0.5)
    pins = [".".join(str(p["pin"][k]) for k in ("server", "started", "session", "window", "pane", "pid"))
            for p in sorted(json.loads(kovan("snapshot", program=True).stdout)["panes"], key=lambda p: p["pin"]["pane"])]
    if len(pins) != 3:
        fail(f"three panes, not {len(pins)}")

    for words in (["snapshot"], ["snapshot", "--names", "--views"], ["snapshot", "--names", "--clients"], ["-t", "=work", "list"],
                  ["-t", "=work", "preview", "%1", "--json", "--lines", "50"], ["question", pins[1]], ["checkpoints"],
                  ["-t", "=nobody", "list"], ["question", pins[1][:-1] + "0"], ["-t", "=work", "preview", "%99", "--json"]):
        by_program = kovan(*words, program=True)
        if not starts():
            fail(f"{words}: the program was not asked, so this compares nothing")
        ours = kovan(*words)
        if starts():
            fail(f"{words}: a program was started: {starts()[0][:150]}")
        for name in ("stdout", "stderr", "returncode"):
            one, two = getattr(by_program, name), getattr(ours, name)
            if steady(str(one)) != steady(str(two)):
                fail(f"{words}: {name} differs:\n{str(one)[:600]}\n{str(two)[:600]}")
    # A server that refuses, with the words of tmux and its code, says the same to both.
    refusing = [message(WRITE_OPEN, 2, 2, 0), message(WRITE, 2, data=b"can't find pane: %9\n"), message(EXIT, 1)]
    with Listening(answering(*refusing)) as line:
        by_program, ours = (kovan("snapshot", sock=line.place, program=way) for way in (True, False))
    if (by_program.stderr, by_program.returncode) != (ours.stderr, ours.returncode) or "can't find pane: %9" not in ours.stderr or not ours.returncode:
        fail(f"a refusal: {by_program.returncode} {by_program.stderr!r}, {ours.returncode} {ours.stderr!r}")
    print("PASS  the answers are those of the program, letter by letter, and no program is started")

    view = View(pins[0], REAL)
    if not view.until(lambda: b"\x1b" in view.seen):
        fail("the view shows nothing")
    os.write(view.fd, b"abc")
    if not view.until(lambda: GOT.read_bytes() == b"abc"):
        fail(f"three keys, and there is {GOT.read_bytes()!r}; the view says {view.seen[-400:]!r}")
    os.write(view.fd, "ğ🐝".encode() * 300)        # longer than one message of tmux, when it is written as send-keys has it
    if not view.until(lambda: GOT.read_bytes() == b"abc" + "ğ🐝".encode() * 300):
        fail(f"a long input came as {len(GOT.read_bytes())} bytes")
    if view.end() or starts():
        fail(f"the view ended badly or started a program: {starts()[:2]}")
    print("PASS  keys go to the program in the pane, and no program is started for them")

    with Listening(passing()) as line:
        if steady(kovan("snapshot", sock=line.place).stdout) != steady(kovan("snapshot").stdout) or not line.lines:
            fail("a line in between changes the answer")
    for held in (b"send-keys", b"capture-pane"):
        before = GOT.read_bytes()
        armed = threading.Event()
        with Listening(passing(lambda kind, data: armed.is_set() and kind == READ and held in data)) as line:
            view = View(pins[0], line.place)
            if not view.until(lambda: b"\x1b" in view.seen):
                fail("the view behind a line shows nothing")
            armed.set()
            os.write(view.fd, b"x")
            view.until(lambda: False, 1.5)
            # The key was carried out, or it was never sent, and nobody has asked a program to send it again.
            code, after = view.end(), GOT.read_bytes()
        if after not in ((before + b"x",) if held == b"send-keys" else (before, before + b"x")):
            fail(f"the line broke behind {held}: {after[len(before):]!r}")
        if not code or any("send-keys" in one or "source-file" in one for one in starts()):
            fail(f"the line broke behind {held}: code {code}, {starts()}")
    print("PASS  a line that breaks behind a key ends the view, and the key has gone out once")

    evil = ROOT / "evil"
    for what, answer in {
        "to read a file": [message(READ_OPEN, 3, -1, data=b"/etc/passwd\0")],
        "to read the input of a question that has none": [message(READ_OPEN, 3, 0, data=b"-\0")],
        "to write a file": [message(WRITE_OPEN, 3, -1, 0, data=str(evil).encode() + b"\0"), message(WRITE, 3, data=b"x")],
        "to write a file for its output": [message(WRITE_OPEN, 1, 1, 0, data=str(evil).encode() + b"\0"), message(WRITE, 1, data=b"x")],
        "nothing it knows": [message(4242)],
        "a message without a head": [struct.pack("=IIII", WRITE, 5, 8, 1)],
        "a message that is too long": [struct.pack("=IIII", WRITE, 1 << 20, 8, 1)],
        "a word without its number": [message(WRITE_OPEN)],
        "more than anybody can read": [message(WRITE_OPEN, 1, 1, 0)] + [message(WRITE, 1, data=b"x" * 16000)] * 400,
    }.items():
        with Listening(answering(*answer)) as line:
            done = kovan("snapshot", sock=line.place)
        if not done.returncode or "kovan: " not in done.stderr or "panicked" in done.stderr or done.took > 2:
            fail(f"a server asks {what}: {done.returncode}, {done.took:.1f} s, {done.stderr[:300]}")
        if evil.exists() or READ in line.kinds or starts():
            fail(f"a server asks {what}: it got it, or a program was asked behind it: {line.kinds} {starts()}")
    print("PASS  a server gets no file of the person, and nonsense is an error")

    # Another version: nothing of the question was heard, so the program may ask, and it has the words for it.
    with Listening(lambda self, line: (line.recv(16), line.sendall(message(VERSION, version=9)), time.sleep(0.5), line.close())) as line:
        done = kovan("snapshot", sock=line.place)
    if not done.returncode or not starts() or "version" not in done.stderr:
        fail(f"another version: {done.returncode} {starts()} {done.stderr[:300]}")
    # And one that is not there at all.
    done = kovan("snapshot", sock=ROOT / "nobody")
    if not done.returncode or not starts():
        fail(f"no server: {done.returncode} {starts()} {done.stderr[:300]}")
    print("PASS  what is wrong before the question is left to the program")

    os.kill(servers[0], signal.SIGSTOP)
    try:
        done = kovan("snapshot")
    finally:
        os.kill(servers[0], signal.SIGCONT)
    if not done.returncode or not 2.5 < done.took < 5 or starts():
        fail(f"a server that stands still: {done.returncode}, {done.took:.1f} s, {starts()}")
    with Listening(lambda self, line: (time.sleep(0.1), line.close())) as line:
        done = kovan("snapshot", sock=line.place)
    if not done.returncode or done.took > 2 or starts():
        fail(f"a server that hangs up: {done.returncode}, {done.took:.1f} s, {starts()}")
    print("PASS  a server that stands still or hangs up is an error in time")
finally:
    for pid in servers:
        try:
            os.kill(pid, signal.SIGCONT)
        except OSError:
            pass
    for name in ("work", "other"):
        subprocess.run([CORE, "-S", str(REAL), "kill-session", "-t", f"={name}"], env=ENV, capture_output=True)
    for pid in servers:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
