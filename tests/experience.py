"""Exercise Kovan's keyboard UI in an isolated two-window tmux session."""

if not __debug__:
    raise RuntimeError("Enable Python assertions to run these checks")

import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def wait_for(description, read, matches):
    deadline = time.monotonic() + 8
    while True:
        value = read()
        if matches(value):
            return value
        if time.monotonic() >= deadline:
            raise AssertionError(f"Timeout waiting for {description}, last value {value!r}")
        time.sleep(0.05)


def main():
    env = os.environ.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env["SSH_CONNECTION"] = "inherited"
    binary = Path(env.get("KOVAN_BIN", "target/debug/kovan")).resolve(strict=True)
    # Keep the Unix socket short on both macOS and Linux. mkdtemp creates mode 0700.
    socket = Path(tempfile.mkdtemp(prefix="kovan-ui-", dir="/tmp")) / "test.sock"
    signal = socket.with_name("show-working")
    # The sidebar saves the layout: into this folder, not into that of the person who runs the test.
    env.update(HOME=str(socket.parent), XDG_STATE_HOME=str(socket.with_name("state")))
    session = "experience"

    def run(*args):
        return subprocess.check_output(
            args, env=env, text=True, stdin=subprocess.DEVNULL, timeout=10
        ).rstrip("\n")

    def tmux(*args):
        return run("tmux", "-S", str(socket), *args)

    def kovan(command):
        return run(binary, "-S", str(socket), command)

    # Emit OSC 2 directly on the pane's tty. The second title must change
    # the sidebar without adding a single character to the visible buffer.
    title_program = r"""
        printf '\033]2;Action Required\007second-sentinel\n'
        n=0
        while [ ! -f "$1" ]; do
            n=$((n + 1))
            [ "$n" -lt 400 ] || exit 1
            sleep 0.05
        done
        printf '\033]2;⠋ running\007'
        exec /bin/cat
    """

    def capture(pane):
        return tmux("capture-pane", "-p", "-t", pane)

    def focused():
        return tmux("display-message", "-p", "-t", session + ":", "#{window_id} #{pane_id}")

    def identities():
        fmt = "#{window_id} #{pane_id} #{pane_pid}"
        return sorted(tmux("list-panes", "-s", "-t", session, "-F", fmt).splitlines())

    def inventory():
        return json.loads(kovan("list"))

    origin = tmux(
        "-f", "/dev/null", "new-session", "-d", "-s", session, "-n", "one",
        "-x", "140", "-y", "35", "-P", "-F", "#{window_id} #{pane_id}",
        "/bin/sh", "-c", "echo first-sentinel; exec /bin/cat",
    )
    try:
        first_window, first = origin.split()
        target = tmux(
            "new-window", "-d", "-n", "two", "-P", "-F", "#{window_id} #{pane_id}",
            "/bin/sh", "-c", title_program, "title-test", signal,
        )
        second_window, second = target.split()
        assert first_window != second_window and focused() == origin
        for pane, label, text in [
            (first, "Orchid", "first-sentinel"), (second, "Saffron", "second-sentinel")
        ]:
            wait_for(text, lambda: capture(pane), lambda screen: screen == text)
            tmux("set-option", "-p", "-t", pane, "@kovan-name", label)
        before = identities()
        tmux("set-option", "-p", "-t", second, "@kovan-agent", "codex")
        assert tmux("display-message", "-p", "-t", second, "#{pane_title}") == "Action Required"

        # The label contains a record break and field separators, even though
        # it is a single tmux option. Repeated reads must preserve both panes.
        noisy = "Orchid\n%999\x1fextra\trow"
        tmux("set-option", "-p", "-t", first, "@kovan-name", noisy)
        assert tmux("display-message", "-p", "-t", first, "#{@kovan-name}") == noisy
        for _ in range(3):
            rows = inventory()
            assert sorted(row["id"] for row in rows) == sorted([first, second]), rows
            assert [row["id"] for row in rows if row["active"]] == [first], rows
            name = next(row["name"] for row in rows if row["id"] == first)
            assert "Orchid" in name and not any(ord(ch) < 32 for ch in name), rows
            assert focused() == origin and identities() == before
        tmux("set-option", "-p", "-t", first, "@kovan-name", "Orchid")
        tmux("set-option", "-w", "-t", first_window, "remain-on-exit", "on")
        kovan("open")
        marked = tmux("list-panes", "-t", first_window, "-F", "#{pane_id} #{@kovan-sidebar}")
        [side] = [line.split()[0] for line in marked.splitlines() if line.endswith(" 1")]
        assert side not in {first, second} and focused() == origin

        def screen():
            return capture(side)

        def key(*keys):
            # Only send to the newly opened sidebar, even after switching windows.
            marker = tmux("display-message", "-p", "-t", side, "#{pane_id} #{@kovan-sidebar}")
            if marker != f"{side} 1":
                raise AssertionError(f"Sidebar identity changed: {marker!r}")
            tmux("send-keys", "-t", side, *keys)

        wait_for("both rows", screen, lambda s: "Orchid" in s and "Saffron" in s and "NEEDS YOU" in s)
        rows = inventory()
        assert sorted(row["id"] for row in rows) == sorted([first, second]), rows
        destination = next(row for row in rows if row["id"] == second)
        assert destination["name"] == "Saffron" and destination["state"] == "blocked", rows
        assert capture(second) == "second-sentinel"
        signal.touch(exist_ok=False)
        wait_for("OSC 2 title change", screen, lambda s: "WORKING" in s and "NEEDS YOU" not in s)
        assert tmux("display-message", "-p", "-t", second, "#{pane_title}") == "⠋ running"
        assert capture(second) == "second-sentinel"
        assert next(row for row in inventory() if row["id"] == second)["state"] == "working"

        assert tmux("display-message", "-pt", side, "#{pane_width}") == "26"
        assert "▌pick" in screen() and "▸focus" in screen()
        key("+")
        wait_for("native zoom hint", screen, lambda s: "Ctrl+0" in s)
        key("?")
        wait_for("help", screen, lambda s: "KEYS" in s and "Focus pane" in s and "Zoom / reset" in s)
        key("Escape")
        wait_for("normal view", screen, lambda s: "Orchid" in s and "Saffron" in s)
        key("-l", "/Saff")
        wait_for("filtered list", screen, lambda s: "Saffron" in s and "Orchid" not in s)
        key("Enter")  # A single key opens the selected result.
        wait_for("destination focus", focused, lambda current: current == target)
        key("Escape")

        def on_row(name):
            return lambda frame: any("▌▸" in row and name in row for row in frame.splitlines())

        wait_for("selected Saffron", screen, on_row("Saffron"))
        tmux("select-window", "-t", first_window)
        wait_for("external focus follows Orchid", screen, on_row("Orchid"))
        # SGR left click on the second agent row in this private sidebar.
        view = screen().splitlines()
        line = next(y for y, row in enumerate(view, 1) if "Saffron" in row)
        key("-l", f"\x1b[<0;3;{line}M")
        wait_for("clicked Saffron", focused, lambda current: current == target)
        wait_for("click and focus agree", screen, on_row("Saffron"))
        key("q")
        wait_for("original windows and processes", identities, lambda panes: panes == before)
        assert focused() == target
        assert capture(first) == "first-sentinel" and capture(second) == "second-sentinel"
        print("PASS  two windows, label isolation, OSC 2, SSH zoom hint, help, one Enter, external focus, click, clean exit and no stray input")
    finally:
        run("tmux", "-S", str(socket), "kill-session", "-t", "=" + session)


if __name__ == "__main__":
    main()
