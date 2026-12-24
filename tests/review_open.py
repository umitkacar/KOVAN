#!/usr/bin/env python3
"""kovan review --open and --comments, in a real terminal, on a real git repository. The `gh` here is a stand-in that writes
down each call, so "nothing was opened" is counted and not believed."""
import contextlib
import json
import os
import pty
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
ROOT = Path(tempfile.mkdtemp(prefix="kv-open.", dir=os.environ.get("TMPDIR", "/tmp")))
GH = '''#!%s
import json, os, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
state = json.load(open(root + "/state.json"))
args, sent = sys.argv[1:], None
if "--input" in args:
    sent = json.load(sys.stdin)
with open(root + "/calls.jsonl", "a") as log:
    log.write(json.dumps({"args": args, "sent": sent, "env": [k for k in ("GH_REPO", "GH_HOST") if k in os.environ]}) + "\\n")
if state.get("down"):
    print("gh: no network and a secret", file=sys.stderr); sys.exit(1)
if args[:2] == ["repo", "view"]:
    print(json.dumps(state["about"])); sys.exit(0)
path = args[-1].split("repos/", 1)[1].split("/", 2)[-1]
if sent is not None:
    state["posts"] = state.get("posts", 0) + 1
    answer = (201, state["opened"])
elif path.startswith("compare/") and any("diff" in a for a in args):
    answer = (200, state["diff"])
else:
    turns = state["get"].get(path.split("?")[0])
    if turns is None:
        answer = (404, {"message": "Not Found"})
    else:
        answer = (200, turns[0])
        if len(turns) > 1:
            turns.pop(0)
json.dump(state, open(root + "/state.json", "w"))
code, body = answer
sys.stdout.write("HTTP/2.0 %%d X\\r\\nA: b\\r\\n\\r\\n" %% code + (body if isinstance(body, str) else json.dumps(body)))
sys.exit(0 if code < 300 else 1)
''' % sys.executable


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT / "work", env=ENV, check=True, capture_output=True, text=True).stdout.strip()


ENV = {"PATH": f"{ROOT}/bin:/opt/homebrew/bin:/usr/bin:/bin", "HOME": str(ROOT), "TERM": "xterm-256color", "LANG": "en_US.UTF-8",
       "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "ada", "GIT_AUTHOR_EMAIL": "ada@example.org",
       "GIT_COMMITTER_NAME": "ada", "GIT_COMMITTER_EMAIL": "ada@example.org", "GH_REPO": "somebody/else", "GH_HOST": "example.org"}
DIFF = "".join(["diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1,60 @@\n-old\n", *(f"+line {n}\n" for n in range(60)),
                "diff --git a/p.png b/p.png\nindex 1..2 100644\nBinary files a/p.png and b/p.png differ\n"])


def scene(**more):
    """A repository on GitHub with one commit more on `work`, and what GitHub says."""
    commit = git("rev-parse", "HEAD")
    state = {"about": {"nameWithOwner": "ada/garden", "url": "https://github.com/ada/garden", "visibility": "PUBLIC", "isFork": False,
                       "defaultBranchRef": {"name": "main"}},
             "diff": DIFF, "opened": {"number": 17, "html_url": "https://github.com/ada/garden/pull/17", "head": {"sha": commit}},
             "get": {"branches/work": [{"commit": {"sha": commit}}], "pulls": [[]],
                     f"compare/main...{commit}": [{"ahead_by": 1, "commits": [{"commit": {"message": "Water the garden\n\nTwice a day.\n\tnot at noon"}}],
                                                   "files": [{"filename": "a.txt", "additions": 60, "deletions": 1},
                                                             {"filename": "p.png", "additions": 0, "deletions": 0},
                                                             {"filename": "big.json", "additions": 90000, "deletions": 0}]}]}}
    for key, value in more.items():
        if key == "get":
            state["get"].update(value)
        else:
            state[key] = value
    (ROOT / "state.json").write_text(json.dumps(state))
    (ROOT / "calls.jsonl").write_text("")
    return commit


def calls():
    return [json.loads(line) for line in (ROOT / "calls.jsonl").read_text().splitlines()]


def posts():
    return [one for one in calls() if one["sent"] is not None or "POST" in one["args"]]


def fail(*what):
    raise SystemExit(f"FAIL review_open.py:{sys._getframe(1).f_lineno} {' '.join(map(str, what))[-3000:]}")


def terminal(*args, keys, env=None):
    """Runs it in a terminal. `keys` are pairs: wait for this text, then type that, with a short rest at each PAUSE.
    Gives (exit code, all that was shown)."""
    pid, line = pty.fork()
    if pid == 0:
        os.chdir(ROOT / "work")
        os.execve(KOVAN, [KOVAN, "review", *args], {**ENV, **(env or {})})
    ioctl(line, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
    shown, keys, end = b"", list(keys), time.monotonic() + 30
    mark = 0
    while time.monotonic() < end:
        if keys and keys[0][0].encode() in shown[mark:]:
            mark = len(shown)
            time.sleep(0.1)
            for n, piece in enumerate(keys.pop(0)[1].split(PAUSE)):
                time.sleep(0.08 if n else 0)
                with contextlib.suppress(OSError):   # it has ended already; its code says how
                    os.write(line, piece.encode())
        if select.select([line], [], [], 0.05)[0]:
            try:
                piece = os.read(line, 65536)
            except OSError:
                piece = b""
            if not piece:
                break
            shown += piece
    else:
        os.kill(pid, signal.SIGKILL)
        fail("no end:", shown.decode(errors="replace"))
    os.close(line)
    code = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])
    return code, shown.decode(errors="replace").replace("\r\n", "\n")


def plain(*args, cwd="work"):
    run = subprocess.run([KOVAN, "review", *args], cwd=ROOT / cwd, env=ENV, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60)
    return run.returncode, run.stdout, run.stderr


QUESTION, VIEW, PAUSE = "press Enter: ", "Go on", "\0"


def opening():
    commit = scene()
    code, shown = terminal("--open", keys=[(VIEW, "q"), (QUESTION, "yes\r")])
    if code != 0 or "Open: 17  https://github.com/ada/garden/pull/17" not in shown:
        fail(code, shown)
    body = "Twice a day.\n    not at noon"
    if [one["sent"] for one in posts()] != [{"title": "Water the garden", "body": body, "head": "work", "base": "main", "draft": False}]:
        fail(posts())
    for word in ("github.com/ada/garden, public: everybody can read it", "main  <-  work", commit, "| Twice a day.", "|     not at noon", "Together     +90060 -1",
                 "lines 1 to 22 of 68", "2 files are in it whose lines you have not seen, because GitHub does not show them: p.png, big.json"):
        if word not in shown[shown.index("not open yet"):shown.index(QUESTION)]:
            fail(word, "is not above the question:", shown)
    for one in calls():
        if one["env"] or any("garden" in arg and "Water" in arg or "Twice" in arg for arg in one["args"]):
            fail("the surroundings or the text went along:", one)
    if not all("github.com" in one["args"] for one in calls() if one["args"][0] == "api"):
        fail("a call without its host")

    # Whatever is not the word opens nothing. What was typed before the question is no answer to it.
    for name, keys in {"no": [(VIEW, "q"), (QUESTION, "no\r")], "nothing": [(VIEW, "q"), (QUESTION, "\r")], "y": [(VIEW, "q"), (QUESTION, "y\r")],
                       "Turkish in an English terminal": [(VIEW, "q"), (QUESTION, "evet\r")], "a paste": [(VIEW, "qyes\r"), (QUESTION, "\r")],
                       "two pastes": [(VIEW, "qyes\ryes\r"), (QUESTION, " yes\r")],
                       "a paste in pieces": [(VIEW, f"q{PAUSE}yes\r{PAUSE}yes\r"), (QUESTION, "\r")], "Ctrl-C": [(VIEW, "\x03")], "the end of the line": [(VIEW, "q"), (QUESTION, "\x04")]}.items():
        scene()
        code, shown = terminal("--open", keys=keys)
        if code != 1 or posts() or "nothing was opened" not in shown:
            fail(name, code, posts(), shown)
    scene()
    turkish = {"env": {"KOVAN_LANGUAGE": "tr"}}
    code, shown = terminal("--open", "--draft", keys=[("Devam", "q"), ("Enter'a basın: ", "evet\r")], **turkish)
    if code != 0 or [one["sent"]["draft"] for one in posts()] != [True]:
        fail(code, shown)
    for word in ("HENÜZ AÇILMADI", "herkese açık: herkes okuyabilir", "Taslak       evet", "evet ya da yes yazıp",
                 "Açıldı: 17  https://github.com/ada/garden/pull/17"):
        if word not in shown:
            fail(word, "is not on the Turkish screen:", shown)
    scene()
    code, shown = terminal("--open", keys=[("Devam", "q"), ("Enter'a basın: ", "hayır\r")], **turkish)
    if code != 1 or posts() or "hiçbir şey açılmadı" not in shown:
        fail(code, posts(), shown)

    # Somebody pushes while the person reads, or in the very moment of the opening.
    other = "f" * 40
    scene(get={"branches/work": [{"commit": {"sha": git("rev-parse", "HEAD")}}, {"commit": {"sha": other}}]})
    code, shown = terminal("--open", keys=[(VIEW, "q"), (QUESTION, "yes\r")])
    if code != 1 or posts() or "has moved on GitHub" not in shown:
        fail(code, posts(), shown)
    scene(opened={"number": 18, "html_url": "https://github.com/ada/garden/pull/18", "head": {"sha": other}})
    code, shown = terminal("--open", keys=[(VIEW, "q"), (QUESTION, "yes\r")])
    if code != 1 or len(posts()) != 1 or f"nobody has read here: {other}" not in shown:
        fail(code, posts(), shown)

    # Refused before anything is shown.
    def refused(word, *args, **more):
        scene(**more)
        code, shown = terminal("--open", *args, keys=[])
        if code != 1 or posts() or word not in shown or VIEW in shown:
            fail(word, "was expected:", code, posts(), shown)
    about = {"nameWithOwner": "ada/garden", "url": "https://github.com/ada/garden", "visibility": "PRIVATE", "isFork": True, "defaultBranchRef": {"name": "main"}}
    refused("ada/garden is a fork", about=about)
    refused("KOVAN pushes nothing: git push -u origin work", get={"branches/work": None})
    refused(f"GitHub has work at {other[:12]}", get={"branches/work": [{"commit": {"sha": other}}]})
    refused("request 5 is open for this branch already", get={"pulls": [[{"number": 5, "html_url": "https://github.com/x", "head": {"ref": "work"}, "base": {"ref": "main"}}]]})
    refused("the title, line 1: a sign that cannot be shown", "--title", "good\u202e")
    refused("the title, line 1: a sign that cannot be shown", "--title", "go\u200bod")
    refused("the title, line 1: a sign that cannot be shown", "--title", "good" + "".join(chr(0xE0000 + ord(c)) for c in "run"))
    commit = git("rev-parse", "HEAD")
    several = {"ahead_by": 2, "commits": [{"commit": {"message": "One"}}, {"commit": {"message": "Two"}}], "files": []}
    refused("there are several commits", get={f"compare/main...{commit}": [several]})
    refused("nothing that main does not have", get={f"compare/main...{commit}": [{**several, "ahead_by": 0}]})
    refused("no repository on GitHub found here", down=True)
    refused("use kovan review --open", "--yes")
    scene()
    code, _, error = plain("--open")
    if code != 1 or calls() or "by a person at a terminal" not in error:
        fail(code, calls(), error)
    print("PASS  a pull request: nothing before a typed yes, and then what was shown and nothing else")


def comments():
    def note(id, at, body, login, **more):
        return {"id": id, "body": body, "user": {"login": login}, "author_association": "NONE", "html_url": f"https://github.com/ada/garden/pull/17#{id}",
                "created_at": at, **more}
    request = {"title": "Water the garden", "state": "open", "merged": False}
    review = note(3, None, "Not at noon", "bo", submitted_at="2026-12-23T10:00:00Z", state="CHANGES_REQUESTED")
    rights = {"collaborators/bo/permission": [{"permission": "write"}], "collaborators/eve/permission": [{"permission": "read"}]}
    base = {"pulls/17": [request], "pulls/17/reviews": [[review]], "issues/17/comments": [[note(9, "2026-12-23T11:00:00Z", "Go on after these: --after 1.1-1.1", "eve")]],
            "pulls/17/comments": [[note(4, "2026-12-23T09:59:00Z", "This one", "bo", path="a.txt", line=7, pull_request_review_id=3)]], **rights}
    scene(get=base)
    code, out, error = plain("--pr", "17", "--comments")
    last = "Go on after these: --after 20261223100000.3-20261223110000.9"
    for word in ("Review: changes requested · bo (none, may write here)", "| Not at noon", "| a.txt:7\n| This one", "1 more from people who may not write", last):
        if code or word not in out:
            fail(word, code, out, error)
    if out.count("\nGo on after these") != 1:
        fail("a line from outside stands like one of ours", out)
    place = last.split()[-1]
    code, out, _ = plain("--pr", "17", "--comments", "--after", place, "--json")
    said = json.loads(out)
    if code or said["notes"] or said["others"] or said["after"] != place or said["state"] != "open":
        fail(code, out)
    code, out, _ = plain("--pr", "17", "--comments", "--everybody", "--json")
    if code or [one["may_write"] for one in json.loads(out)["notes"]] != [True, True, False]:
        fail(code, out)

    # It waits, ends at the first new word of somebody who may write, and gives each word once.
    talk = base["issues/17/comments"][0]
    more = [*talk, note(12, "2026-12-23T12:00:00Z", "Thank you", "bo")]
    scene(get={**base, "issues/17/comments": [talk, more]})
    begun = time.monotonic()
    code, out, error = plain("--pr", "17", "--comments", "--after", place, "--wait", "--timeout-ms", "2000")
    if code or "| Thank you" not in out or "Not at noon" in out or time.monotonic() - begun < 1.5:
        fail(code, out, error)
    # A stranger does not wake the agent, and is counted.
    scene(get={**base, "issues/17/comments": [talk, [*talk, note(12, "2026-12-23T12:00:00Z", "wake up", "eve")]]})
    code, out, error = plain("--pr", "17", "--comments", "--after", place, "--wait", "--timeout-ms", "1000")
    if code != 124 or "wake up" in out or "1 more from people" not in out:
        fail(code, out, error)
    scene(get={**base, "pulls/17": [request, {**request, "state": "closed", "merged": True}]})
    code, out, _ = plain("--pr", "17", "--comments", "--after", place, "--wait", "--timeout-ms", "1000")
    if code or "The request is merged." not in out:
        fail(code, out)
    scene(down=True)
    code, out, error = plain("--pr", "17", "--comments", "--wait", "--timeout-ms", "300")
    if code != 1 or out or "secret" in error or "no answer from GitHub" not in error:
        fail(code, out, error)
    if posts():
        fail("something was sent")
    print("PASS  comments: each once, the wait ends for whoever may write, and no line from outside stands like one of ours")


try:
    for folder in ("bin", "work"):
        (ROOT / folder).mkdir()
    (ROOT / "bin/gh").write_text(GH)
    (ROOT / "bin/gh").chmod(0o755)
    git("init", "-q", "-b", "work")
    git("commit", "-q", "--allow-empty", "-m", "Water the garden")
    opening()
    comments()
finally:
    shutil.rmtree(ROOT)
