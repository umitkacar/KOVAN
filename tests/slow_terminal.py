#!/usr/bin/env python3
"""A terminal that is slow to obey, for own-window.sh. It runs the own view in a PTY of its own.

usage: slow_terminal.py KOVAN SOCKET PIN begins|leaves lines-before|line-N|lines-after|cut-N|escape|hand

The program in the pane shows ASK and changes its paste mode at the next key: it begins to want paste marks, or it leaves
them. The view tells this terminal and puts a question behind it. Before or after its answer the terminal sends:
  lines-before  two lines without marks, made before it knew: the view has to end
  line-N        the same with N letters and one line end: the view reads it in parts
  lines-after   the same behind its answer: they are new and arrive
  cut-N         a paste whose first mark is cut after N bytes, made before it knew: the view has to end
  escape        the Escape key, and then its answer: the key arrives
  hand          a letter and Enter in one read, and then its answer: both arrive
At the start the view asks whether this terminal makes marks at all, and it says yes. On the way out the view asks where the
cursor is, and this terminal says so at once. After a paste without marks the view asks for a code, and a person types it.
"""
import fcntl
import os
import pty
import re
import select
import struct
import subprocess
import sys
import termios
import time

kovan, socket, pin, change, what = sys.argv[1:6]
env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
ANSWER = b"\x1b[0n"
FIRST = b"\x1b[?2004h\x1b[?2004$p\x1b[?2004l\x1b[5n"
PASTE = b"\x1b[200~one\r\x1b[201~"
PLACE = re.compile(rb"\x1b\[(\d+);(\d+)H\x1b\[6n")
CODE = re.compile(rb"Type (\d{4}) to leave")
child, fd = pty.fork()
if child == 0:
    os.execvpe(kovan, [kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window"], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 72, 0, 0))
seen, told = b"", 0


def read_until(want, seconds=10.0):
    """True when `want` came, False when the view ended first."""
    end = time.monotonic() + seconds
    global seen, told
    while want not in seen:
        if not select.select([fd], [], [], max(0.0, end - time.monotonic()))[0]:
            sys.exit(f"slow terminal, {what}: no {want!r} in {seen[-300:]!r}")
        try:
            got = os.read(fd, 65536)
        except OSError:
            got = b""
        if not got:
            return False
        seen += got
        for place in PLACE.finditer(seen, told):
            told = place.end()
            os.write(fd, b"\x1b[%b;%bR" % place.groups())
        if code := CODE.search(got):
            time.sleep(0.7)
            os.write(fd, code.group(1))
    return True


def ends(reason=b""):
    if read_until(b"NOTHING ENDS WITH THIS"):
        sys.exit(f"slow terminal, {what}: the view goes on")
    if reason not in seen:
        sys.exit(f"slow terminal, {what}: no reason was given: {seen[-300:]!r}")


if not read_until(b"ASK"):
    sys.exit(f"slow terminal, {what}: the view ended early: {seen[-300:]!r}")
seen, told = seen[seen.index(FIRST) + len(FIRST):], 0
os.write(fd, b"\x1b[?2004;1$y" + ANSWER)
if change == "leaves":
    read_until(b"\x1b[?2004h\x1b[5n")
    os.write(fd, ANSWER)
    time.sleep(0.1)
subprocess.run(["tmux", "-S", socket, "send-keys", "-t", "%" + pin.split(".")[4], "x"], check=True, env=env)
if not read_until(b"\x1b[?2004h\x1b[5n" if change == "begins" else b"\x1b[?2004l\x1b[5n"):
    sys.exit(f"slow terminal, {what}: the view ended before it told us the new mode")
time.sleep(0.1)
if what == "lines-before" or what.startswith("line-"):
    os.write(fd, b"one\rtwo\r" if what == "lines-before" else b"a" * int(what.split("-")[1]) + b"\r")
    ends(b"send it again")
elif what == "lines-after":
    os.write(fd, ANSWER)
    time.sleep(0.1)
    os.write(fd, b"one\rtwo\r")
elif what in ("escape", "hand"):
    os.write(fd, b"\x1b" if what == "escape" else b"q\r")
    time.sleep(0.2)
    os.write(fd, ANSWER)
else:
    cut = int(what.split("-")[1])
    os.write(fd, PASTE[:cut])
    time.sleep(0.2)
    os.write(fd, PASTE[cut:])
    ends(b"paste it again")
if what in ("lines-after", "escape", "hand"):
    time.sleep(0.5)
    os.write(fd, b"\x1d")
    ends()
os.waitpid(child, 0)
