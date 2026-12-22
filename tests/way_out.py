#!/usr/bin/env python3
"""The own view ends in the middle of a large paste. Behind it waits the next program of the same terminal.

usage: way_out.py KOVAN SOCKET PIN HOW RECEIVED, and for the program in the pane: way_out.py program HOW RECEIVED

This terminal writes 64 KB and reads what the view paints at the same time. It answers in order, behind what it was asked to
write before. The text holds what looks like an answer. After 2 KB the view has a reason to end, and the rest belongs to
nobody: the next program has to get what is typed for it afterwards, and not one byte more. A shell would have run the rest,
line by line. RECEIVED is the file of the program in the pane. HOW:

  key       Ctrl-]                               still     Ctrl-], then the line stands still for 1.5 seconds
  signal    TERM, twice                          lines     the same for a paste without marks
  gone      another program takes the pane       display   the display of the view goes away, not its input
  mode      the program leaves its paste marks   deaf      a terminal that never answers
  between   a tmux between the terminal and the view answers for itself
  between-lines   the same without marks, and the line stands still, right behind the answer of that tmux
  every     the text holds every answer that one question can have, and an end mark, and the line stands still there
  slow-lines      a terminal that pastes slowly, 16 letters each 125 ms, without marks, and answers between two parts
  between-first-lines   as between-lines, but Ctrl-] stands behind the first 100 letters

Nobody can see the end of a paste without marks. When one was cut, the view shows a code, and a person types it here when
everything has been written. Before that the view may not leave.
"""
import contextlib
import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import termios
import time

if sys.argv[1] == "program":
    # It writes down what it gets. After 1000 bytes it leaves its paste marks, or shows something new each time.
    how, received = sys.argv[2:4]
    with open(received, "ab", 0) as file:
        os.write(1, b"ASK" if how.endswith("lines") else b"\x1b[?2004hASK")
        count = 0
        while part := os.read(0, 4096):
            file.write(part)
            if how == "mode" and count < 1000 <= count + len(part):
                os.write(1, b"\x1b[?2004l")
            count += len(part)
            if how == "display" and count >= 1000:
                os.write(1, b"\r%d" % count)
    sys.exit()

kovan, socket, pin, how, received = sys.argv[1:6]
folder = os.path.dirname(received)
behind, replaced, middle = (os.path.join(folder, f"{name}-{how}") for name in ("behind", "replaced", "middle"))
env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
marked = not how.endswith("lines")
asked = re.compile(rb"\x1b\[5n|\x1b\[(\d+);(\d+)H\x1b\[6n")
wants = re.compile(rb"Type (\d{4}) to leave")
needs_code = how.endswith("lines") or how == "every"
stands = 1.5 if how in ("still", "lines", "between-lines", "between-first-lines", "every") else 0
key_at = {"slow-lines": 160, "between-first-lines": 100}.get(how, 2048)
ROWS, COLUMNS = 20, 72
SIZE = struct.pack("HHHH", ROWS, COLUMNS, 0, 0)

command = [kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window"]
screen = None
if how == "display":
    screen, slave = os.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, SIZE)
    env["DISPLAY_OF_VIEW"] = os.ttyname(slave)
script = """
file=$1; shift
if [ -n "${DISPLAY_OF_VIEW:-}" ]; then "$@" > "$DISPLAY_OF_VIEW"; else "$@"; fi
stty raw -echo; : > "$file.ready"; timeout --foreground 1.5 cat > "$file"; stty sane; : > "$file.done"
"""
command = ["bash", "-c", script, "next", behind, *command]
if how.startswith("between"):
    command = ["tmux", "-S", middle, "-f", "/dev/null", "new-session", "-s", "middle", "-x", "72", "-y", "20", *command]
child, fd = pty.fork()
if child == 0:
    os.execvpe(command[0], command, env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, SIZE)
os.set_blocking(fd, False)
seen, at, waiting, sent, halt = b"", 0, b"", 0, 0
started = time.monotonic()


def stop(why):
    sys.exit(f"way out, {how}: {why}; last seen: {seen[-300:]!r}")


def step(writes=True, seconds=0.05):
    """Reads what is there, and writes what fits. The answer to a question goes behind what was to be written before."""
    global seen, at, waiting, sent
    if time.monotonic() - started > 60:
        stop("no end in a minute")
    readers = [fd] if screen is None else [fd, screen]
    readable, writable, _ = select.select(readers, [fd] if waiting and writes else [], [], seconds)
    for one in readable:
        try:
            seen += os.read(one, 65536)
        except OSError:
            if not os.path.exists(behind + ".done"):
                stop("the terminal closed")
            return
    for question in asked.finditer(seen, at):
        at = question.end()
        answer = b"\x1b[%b;%bR" % question.groups() if question.group(1) else b"\x1b[0n"
        if how == "slow-lines":
            os.write(fd, answer)
            writes = False
        elif how != "deaf":
            waiting += answer
    if how == "slow-lines" and not writes:
        time.sleep(0.125)
    elif writable:
        size = 16 if how == "slow-lines" else 512
        if sent < halt:
            size = min(size, halt - sent)
        try:
            size = os.write(fd, waiting[:size])
        except BlockingIOError:
            return
        waiting, sent = waiting[size:], sent + size
        if how == "slow-lines":
            time.sleep(0.125)


def wait(seconds, writes=True):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        step(writes)


def content(path):
    with open(path, "rb") as file:
        return file.read()


while b"ASK" not in seen or waiting:
    step()
wait(0.3)
many = 40 if how == "slow-lines" else 4000
body = b"".join(b"echo line-%d%b\r" % (n, b"" if n % 50 else b" \x1b[0n\x1b[7;7R") for n in range(many))
if marked:
    body = b"\x1b[200~" + body + b"\x1b[201~"
by_key = how not in ("signal", "gone", "mode", "display")
if by_key:
    body = body[:key_at] + b"\x1d" + body[key_at:]
halt = 6000 if stands else 0
if how == "every":
    places = b"".join(b"\x1b[%d;%dR" % (r, c) for r in range(1, ROWS + 1) for c in range(1, COLUMNS + 1))
    body = body[:halt] + places + b"\x1b[201~" + body[halt:]
    halt += len(places) + 6
elif how in ("between-lines", "between-first-lines"):
    halt = key_at + 1
whole, reason, stood, code = len(body), None, False, None
waiting, sent = body, 0
while not os.path.exists(behind + ".ready"):
    step()
    if reason is None and sent > key_at and (by_key or os.path.getsize(received)):
        reason = time.monotonic()
        if how == "signal":
            view = subprocess.run(["pgrep", "-P", str(child)], capture_output=True, text=True, check=True).stdout.split()[0]
            with contextlib.suppress(ProcessLookupError):
                os.kill(int(view), signal.SIGTERM)
                wait(0.05)
                os.kill(int(view), signal.SIGTERM)
        elif how == "gone":
            subprocess.run(["tmux", "-S", socket, "respawn-pane", "-k", "-t", "%" + pin.split(".")[4], f"cat > {replaced}"],
                           check=True, env=env)
        elif how == "display":
            os.close(screen)
            os.close(slave)
            screen = None
    if stands and not stood and sent >= halt:
        stood = True
        wait(stands, writes=False)
    asks = wants.search(seen)
    if asks and not waiting and code is None:
        # Everything was written. The person waits a little, and the view has to be there still.
        wait(0.7)
        if os.path.exists(behind + ".ready"):
            stop("the view left before the code was typed")
        code = asks.group(1)
        for digit in code:
            waiting += bytes([digit])
            wait(0.03)
ended = time.monotonic()
if reason is None:
    stop("the view ended before the paste began")
waiting += b"AFTER"
while not os.path.exists(behind + ".done"):
    step()
got = content(behind)
if got != b"AFTER":
    stop(f"the next program got {len(got)} bytes, {got.count(13)} line ends, and not the 5 that were typed for it")
if (code is not None) != needs_code:
    stop(f"the view asked for a code: {code is not None}")
if os.path.exists(replaced) and content(replaced):
    stop("the program that took the place got a part of the paste")
arrived = content(received)
if marked and how not in ("gone", "mode") and not arrived.endswith(b"\x1b[201~"):
    stop(f"the paste was left open in the program: {arrived[-20:]!r}")
print(f"way out, {how}: {ended - reason:.1f} s, {whole} bytes to write, the program had {len(arrived)}")
