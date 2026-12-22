#!/usr/bin/env python3
"""The own view ends in the middle of a large paste. Behind it waits the next program of the same terminal.

usage: way_out.py KOVAN SOCKET PIN key|signal|gone|mode FILE RECEIVED

This terminal writes 64 KB between paste marks and reads what the view paints at the same time. After 2 KB the view has a
reason to end: Ctrl-], a TERM signal, a pane that is gone, or a program that leaves its paste marks (it does that by
itself). The next program writes into FILE what it still gets. A shell would have run it, line by line. RECEIVED is the file
of the program in the pane: a reason from outside waits until the paste has begun there.
"""
import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import time

kovan, socket, pin, how, behind, received = sys.argv[1:7]
env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
QUESTION, ANSWER = b"\x1b[5n", b"\x1b[0n"
view = [kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window"]
script = 'file=$1; shift; "$@"; stty raw -echo; timeout --foreground 1 cat > "$file"; stty sane; echo BEHIND'
child, fd = pty.fork()
if child == 0:
    os.execvpe("bash", ["bash", "-c", script, "next", behind, *view], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 72, 0, 0))
os.set_blocking(fd, False)
seen, answered, paste = b"", 0, b""
started = time.monotonic()


def step(seconds=0.2):
    """Reads what is there and writes what fits. The answer to a question goes behind what was pasted before."""
    global seen, answered, paste
    readable, writable, _ = select.select([fd], [fd] if paste else [], [], seconds)
    if readable:
        try:
            seen += os.read(fd, 65536)
        except OSError:
            sys.exit(f"way out, {how}: the terminal closed: {seen[-300:]!r}")
    while seen.count(QUESTION) > answered:
        answered += 1
        paste += ANSWER
    if writable and paste:
        try:
            paste = paste[os.write(fd, paste[:512]):]
        except BlockingIOError:
            pass
    if time.monotonic() - started > 60:
        sys.exit(f"way out, {how}: no end in a minute: {seen[-300:]!r}")


while b"ASK" not in seen or paste:
    step()
end = time.monotonic() + 0.3
while time.monotonic() < end:
    step(0.05)
body = b"\x1b[200~" + b"".join(b"echo line-%d\r" % n for n in range(4000)) + b"\x1b[201~"
if how == "key":
    body = body[:2048] + b"\x1d" + body[2048:]
whole, done = len(body), False
paste = body
while b"BEHIND" not in seen:
    step()
    if not done and whole - len(paste) >= 2048 and os.path.getsize(received):
        done = True
        if how == "signal":
            own = subprocess.run(["pgrep", "-P", str(child)], capture_output=True, text=True, check=True).stdout.split()
            os.kill(int(own[0]), signal.SIGTERM)
        elif how == "gone":
            subprocess.run(["tmux", "-S", socket, "respawn-pane", "-k", "-t", "%" + pin.split(".")[4], "cat > replaced"],
                           check=True, env=env)
os.waitpid(child, 0)
print(f"way out, {how}: {time.monotonic() - started:.1f} s, the terminal had {whole} bytes to write")
