"""Check the real, offline Kovan demo on a fresh private tmux socket."""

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
    binary = Path(os.environ.get("KOVAN_BIN", "target/debug/kovan")).resolve(strict=True)
    root = Path(tempfile.mkdtemp(prefix="kovan-demo-", dir="/tmp"))
    socket = root / "demo.sock"
    # No inherited tmux session, user configuration or provider environment.
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(root),
        "XDG_CONFIG_HOME": str(root),
        "SHELL": "/bin/sh",
        "TERM": "xterm-256color",
        "LANG": os.environ.get("LANG", "en_US.UTF-8"),
    }

    def run(*args):
        return subprocess.check_output(
            args, cwd=root, env=env, text=True, stdin=subprocess.DEVNULL, timeout=15
        ).rstrip("\n")

    def tmux(*args):
        return run("tmux", "-S", str(socket), *args)

    def kovan(*args):
        return run(binary, "-S", str(socket), *args)

    def panes():
        fmt = "#{window_id}|#{pane_id}|#{pane_pid}|#{pane_dead}|#{@kovan-sample}|#{@kovan-sidebar}"
        return sorted(tmux("list-panes", "-s", "-t", "=demo:", "-F", fmt).splitlines())

    def focused():
        return tmux("display-message", "-p", "-t", "=demo:", "#{pane_id}")

    def inventory():
        return json.loads(kovan("list"))

    expected = {"design-system": "blocked", "api-tests": "working", "release-notes": "done"}

    def states_match(rows):
        return len(rows) == 3 and {row["name"]: row["state"] for row in rows} == expected

    try:
        kovan("demo", "--detach")
        assert tmux("list-sessions", "-F", "#{session_name}") == "demo"
        rows = wait_for("initial demo states", inventory, states_match)
        before = panes()
        samples, sidebars = {}, {}
        for line in before:
            window, pane, _pid, dead, sample, sidebar = line.split("|")
            assert dead == "0" and (sample == "1") != (sidebar == "1"), line
            group = samples if sample == "1" else sidebars
            assert window not in group, before
            group[window] = pane
        assert len(samples) == 3 and samples.keys() == sidebars.keys(), before
        assert {row["id"] for row in rows} == set(samples.values()), rows
        design = next(row["id"] for row in rows if row["name"] == "design-system")
        assert [row["id"] for row in rows if row["active"]] == [design] and focused() == design
        side = next(sidebars[win] for win, pane in samples.items() if pane == design)

        # The board is a second projection. Changing its lane must never
        # report completion of the agent or move focus.
        kovan("task", design, "Check the labels")
        kovan("lane", design, "todo")
        summary = kovan("board", "--print")
        assert "TODO (1)" in summary and "Check the labels" in summary
        entry = next(row for row in inventory() if row["id"] == design)
        assert entry["lane"] == "todo" and entry["state"] == "blocked"
        assert panes() == before and focused() == design
        kovan("lane", design, "auto")
        kovan("task", "--clear", design)
        assert "REVIEW (1)" in kovan("board", "--print")
        assert all(row["task"] == "" and row["lane"] == "" for row in inventory())

        def sample_key(key):
            # Check all six identities and markers immediately before every key.
            if design not in samples.values() or panes() != before or focused() != design:
                raise AssertionError("Demo pane identity or focus changed")
            tmux("send-keys", "-t", design, key)

        def visible_state(state):
            label = {"idle": "STANDBY", "blocked": "NEEDS YOU"}.get(state, state.upper())
            wait_for(
                f"sidebar showing design-system {state}",
                lambda: tmux("capture-pane", "-p", "-t", side),
                lambda screen: any(
                    "design-system" in line and label in line
                    for line in screen.splitlines()
                ),
            )

        visible_state("blocked")
        for state in ("working", "done", "idle", "blocked"):
            sample_key("Enter")
            expected["design-system"] = state
            wait_for(state, inventory, states_match)
            visible_state(state)
        sample_key("Tab")
        wait_for("local sidebar focus", focused, lambda pane: pane == side)

        # Move the cursor to a different row. Tab returns to the previous
        # terminal even when that row differs from the current selection.
        assert panes() == before and focused() == side
        tmux("send-keys", "-t", side, "Down", "Tab")
        wait_for("sidebar return", focused, lambda pane: pane == design)

        # Switch windows and immediately use the destination's own sidebar.
        # Its older session snapshot must never return us to the source.
        api = next(row["id"] for row in rows if row["name"] == "api-tests")
        api_side = next(sidebars[win] for win, pane in samples.items() if pane == api)
        sample_key("Tab")
        wait_for("sidebar refocus", focused, lambda pane: pane == side)
        assert panes() == before
        tmux("send-keys", "-t", side, "/", "api", "Enter")
        wait_for("api focus", focused, lambda pane: pane == api)
        assert panes() == before
        tmux("send-keys", "-t", api, "Tab")
        wait_for("api sidebar", focused, lambda pane: pane == api_side)
        assert panes() == before
        tmux("send-keys", "-t", api_side, "Tab")
        wait_for("local return after window switch", focused, lambda pane: pane == api)

        kovan("demo", "--detach")
        assert panes() == before and states_match(inventory())
        assert tmux("list-sessions", "-F", "#{session_name}") == "demo"
        print("PASS  three demo windows, independent task board, Enter cycle, sidebar status, Tab focus and stable reopen")
    finally:
        if socket.is_socket():
            run("tmux", "-S", str(socket), "kill-session", "-t", "=demo")


if __name__ == "__main__":
    main()
