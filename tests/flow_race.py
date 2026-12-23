"""Exercise duplicate delivery and dropped replies on one private local coordinator."""
import concurrent.futures
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import threading
import time

if not __debug__:
    raise RuntimeError("Run with assertions enabled")

binary = str(Path(os.environ.get("KOVAN_BIN", "target/debug/kovan")).resolve(strict=True))
root = Path(tempfile.mkdtemp(prefix="kv-race-"))
env = dict(os.environ, HOME=str(root), XDG_STATE_HOME=str(root / "state"), SHELL="/bin/sh")
for name in ("TMUX", "TMUX_PANE"):
    env.pop(name, None)
socket = str(root / "lab")
mux = ["tmux", "-S", socket]
prefix = [binary, "-S", socket, "flow", "race"]


def call(command):
    return subprocess.check_output(command, text=True, timeout=10, env=env)


def race(pool, command, winners):
    barrier = threading.Barrier(2)

    def invoke():
        barrier.wait(timeout=5)
        begin = time.monotonic_ns()
        result = subprocess.run(command, capture_output=True, text=True, timeout=10, env=env)
        return begin, time.monotonic_ns(), result

    futures = [pool.submit(invoke) for _ in range(2)]
    calls = [f.result() for f in futures]
    assert max(x[0] for x in calls) < min(x[1] for x in calls)
    assert sum(x[2].returncode == 0 for x in calls) == winners
    if winners == 1:
        assert all("this step is recorded already" in x[2].stderr
                   for x in calls if x[2].returncode != 0)
    # Deliberately discard the replies. The next call has only the request ID.
    return (max(x[1] for x in calls) - min(x[0] for x in calls)) / 1e6


def measure():
    call(mux + ["set-option", "-pt", "%0", "@kovan-agent", "codex"])
    call(prefix + ["enroll", "reader", "review", "%0"])
    submit_times, start_times = [], []
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        for i in range(100):
            name = f"r{i}"
            submit = prefix + ["submit", name, "writer", "review", "Review draft"]
            submit_times.append(race(pool, submit, 2))
            receipt = json.loads(call(submit))
            assert receipt["id"] == name and receipt["state"] == "recorded"
            assert [e["kind"] for e in receipt["events"]] == ["submitted", "recorded"]
            for verb in ["seen", "accept"]:
                call(prefix + [verb, name, "reader", "1"])
            start_times.append(race(pool, prefix + ["started", name, "reader", "1"], 1))
            result = prefix + ["result", name, "reader", "1", "ok", "Checked", name]
            call(result)
            record = json.loads(call(result))
            assert [e["kind"] for e in record["events"]] == [
                "submitted", "recorded", "seen", "accepted", "started", "result"
            ]
    rows = json.loads(call(prefix + ["status"]))["jobs"]
    assert len(rows) == len({row["id"] for row in rows}) == 100
    assert all(row["state"] == "result" for row in rows)
    for label, times in [("submit", submit_times), ("start", start_times)]:
        print(f"{label}: n=100 pairs, median={statistics.median(times):.1f} ms, p95={sorted(times)[94]:.1f} ms")
    print("PASS 100 requests, 100 recorded starts, 100 results, 0 verified automatically")


call(mux + ["-f", "/dev/null", "new-session", "-d", "-s", "race", "-x", "120", "-y", "28",
            "/bin/sh", "-c", "printf '› Ask Codex to do anything\\nGPT-6.x Astra · demo · medium\\n← to return · ? for shortcuts'; exec /bin/cat"])
try:
    measure()
finally:
    call(mux + ["kill-session", "-t", "=race"])
