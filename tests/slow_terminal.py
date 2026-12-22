#!/usr/bin/env python3
"""A terminal that is slow to obey, for own-window.sh. It runs the own view in a PTY of its own.

usage: slow_terminal.py KOVAN SOCKET PIN before|after

The program in the pane shows ASK, wants no paste marks, and asks for them at the next key. This terminal sees that
wish and then sends two lines in one piece, as it does for a paste without marks:
  before  the lines come before its answer: made under the old mode, so the view has to end and send nothing
  after   the answer comes first: the lines are new, and they arrive
"""
import fcntl
import os
import pty
import select
import struct
import subprocess
import sys
import termios
import time

kovan, socket, pin, when = sys.argv[1:5]
env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
child, fd = pty.fork()
if child == 0:
    os.execvpe(kovan, [kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window"], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 72, 0, 0))
seen = b""


def read_until(want, seconds=10.0):
    """True when `want` came, False when the view ended first."""
    global seen
    end = time.monotonic() + seconds
    while want not in seen:
        if not select.select([fd], [], [], max(0.0, end - time.monotonic()))[0]:
            sys.exit(f"slow terminal: no {want!r} in {seen[-300:]!r}")
        try:
            got = os.read(fd, 65536)
        except OSError:
            got = b""
        if not got:
            return False
        seen += got
    return True


if not read_until(b"ASK"):
    sys.exit(f"slow terminal: the view ended early: {seen[-300:]!r}")
subprocess.run(["tmux", "-S", socket, "send-keys", "-t", "%" + pin.split(".")[4], "x"], check=True, env=env)
if not read_until(b"\x1b[?2004h\x1b[5n"):
    sys.exit("slow terminal: the view ended before it asked for marks")
time.sleep(0.1)
if when == "after":
    os.write(fd, b"\x1b[0n")
    time.sleep(0.1)
os.write(fd, b"one\rtwo\r")
if when == "before":
    if read_until(b"NOTHING ENDS WITH THIS"):
        sys.exit("slow terminal: the view goes on")
    if b"send them again" not in seen:
        sys.exit(f"slow terminal: no reason was given: {seen[-300:]!r}")
else:
    time.sleep(0.5)
    os.write(fd, b"\x1d")
    if read_until(b"NOTHING ENDS WITH THIS"):
        sys.exit("slow terminal: the view goes on")
os.waitpid(child, 0)
