#!/usr/bin/env python3
"""An own view is suspended in the moment in which it starts tmux. It has to leave the list of the views, and to come back.

usage: suspended_view.py KOVAN SOCKET PIN WORD

The view runs in a terminal and a process group of its own, and somebody types all the time. The whole group is stopped again
and again, until the view is found waiting (state D) for a child that was stopped before it had begun. Linux does not wake
the view for its own stop then. Exit 77: that moment was not met, so nothing was tested.
"""
import hashlib
import json
import os
import pty
import signal
import subprocess
import sys
import threading
import time

kovan, socket, pin, word = sys.argv[1:5]
env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
view, fd = pty.fork()
if view == 0:
    os.execvpe(kovan, [kovan, "-S", socket, "machine-join", pin, "--interactive", "--own-window", "--view", word], env)
over = threading.Event()


def paint():
    while not over.is_set():
        try:
            os.read(fd, 65536)
        except OSError:
            return


def type_on():
    while not over.is_set():
        try:
            os.write(fd, b"x")
        except OSError:
            return
        time.sleep(0.002)


def state(pid):
    try:
        with open(f"/proc/{pid}/stat", "rb") as file:
            return file.read().rpartition(b")")[2].split()[0].decode()
    except OSError:
        return ""


def stopped_children():
    with open(f"/proc/{view}/task/{view}/children") as file:
        return [child for child in file.read().split() if state(child) in "Tt" and state(child)]


def listed():
    answer = subprocess.run([kovan, "-S", socket, "snapshot", "--views"], capture_output=True, env=env, check=True).stdout
    mine = hashlib.sha256(word.encode()).hexdigest()
    return [one["pin"] for one in json.loads(answer)["views"] if one["word_hash"] == mine]


def wait_for(what, seconds=10.0):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if found := what():
            return found
        time.sleep(0.05)
    sys.exit(f"suspended view: {what.__name__} did not come")


threading.Thread(target=paint, daemon=True).start()
if not os.path.exists(f"/proc/{view}/task/{view}/children"):
    print("SKIP  this Linux does not say which children a process has")
    os.kill(view, signal.SIGKILL)
    sys.exit(77)
before = wait_for(listed)
threading.Thread(target=type_on, daemon=True).start()
met, tries, end = False, 0, time.monotonic() + 25
try:
    while not met and time.monotonic() < end:
        tries += 1
        os.killpg(view, signal.SIGSTOP)
        time.sleep(0.002)
        if state(view) == "D" and stopped_children():
            time.sleep(0.1)
            met = state(view) == "D" and bool(stopped_children())
        if not met:
            os.killpg(view, signal.SIGCONT)
            time.sleep(0.004)
    if not met:
        print(f"SKIP  in {tries} tries the view was never stopped while it started tmux")
        sys.exit(77)
    for _ in range(3):
        if listed():
            sys.exit("suspended view: it is in the list although it can show nothing")
    if state(view) != "D":
        sys.exit("suspended view: it went on by itself, so nothing was tested")
    os.killpg(view, signal.SIGCONT)
    if wait_for(listed) != before:
        sys.exit("suspended view: it came back with another binding")
    print(f"PASS  a view that was stopped while it started tmux leaves the list and comes back (try {tries})")
finally:
    over.set()
    os.killpg(view, signal.SIGCONT)
    os.kill(view, signal.SIGKILL)
    os.waitpid(view, 0)
