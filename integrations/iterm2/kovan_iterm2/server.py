# integrations/iterm2/kovan_iterm2/server.py
"""Local HTTP server for KOVAN's native iTerm2 Toolbelt views.

Serves the views.py renderers on 127.0.0.1 only, behind a fresh per-run token compared in constant time. The pages
carry no script; a same-origin form POST asks the front end to focus a pane (toolbelt.focus_pane), and a pane that is
not shown answers 404. Concurrent views are served by a threaded loopback server. Exercised by tests/test_server.py
and by the end-to-end Toolbelt run in a real iTerm2 window.
"""

from __future__ import annotations

import hmac
import json
import os
import re
import secrets
import subprocess
import threading
from collections.abc import Callable
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any
from urllib.parse import parse_qs, urlsplit

from . import views

__all__ = ["KovanSource", "ViewServer"]


_HOST = "127.0.0.1"
_MAX_BODY = 4096
_FORM_TYPE = "application/x-www-form-urlencoded"
_PANE_ID = re.compile(r"%[0-9]+")
_CONTENT_LENGTH = re.compile(r"[0-9]+")

_CSP = (
    "default-src 'none'; "
    "style-src 'unsafe-inline'; "
    "form-action 'self'; "
    "base-uri 'none'"
)

_SOURCE_ERROR = "Unable to load view. Without a KOVAN session there is nothing to show: start one with `kovan-iterm2 start`."
_FOCUS_ERROR = "Unable to focus pane."
_NOT_SHOWN = "Pane is not shown in iTerm2. Open its session with `kovan-iterm2 open -t SESSION`."
_NATIVE_ERROR = "Unable to run the iTerm2 action."
NATIVE_ACTIONS = frozenset({"close", "back"})


# A session's name has no colon in tmux. The time of the last save stands behind the reason.
_NOT_SAVED = re.compile(r"(?P<session>[^:]+): NOT SAVED: (?P<why>.*?)(?:, last change written [^,]+)?")


class KovanSource:
    """Read parsed JSON snapshots from a fixed KOVAN command prefix."""

    def __init__(
        self,
        kovan_argv_prefix: list[str],
        groups_file: str | None,
        desk: dict[str, Any] | None = None,
        default_groups=None,
    ) -> None:
        if not kovan_argv_prefix:
            raise ValueError("kovan_argv_prefix must not be empty")

        self._prefix = tuple(kovan_argv_prefix)
        self._groups_file = groups_file
        # Called for Home when no groups file was given: returns a groups file with one group per session.
        self._default_groups = default_groups
        # {"file": machines file, "inputs": {name: bool}, "kinds": {name: "ssh"|"local"}, "start": session or None}
        self._desk = desk

    def __call__(self, name: str) -> Any:
        if name in ("sidebar", "board"):
            arguments = ["list"]
        elif name == "inbox":
            # `inbox` exits 1 behind a report that is not complete. The page says so itself, with the reasons.
            return self._json(["inbox", "--json"], ok=(0, 1))
        elif name == "flow":
            arguments = ["history", "--json"]
        elif name == "home":
            groups = self._groups_file
            if groups is None and self._default_groups is not None:
                groups = self._default_groups()
            if groups is None:
                raise ValueError("home requires a groups file")
            arguments = ["home", "--groups", groups, "--json"]
        elif name == "desk":
            if self._desk is None:
                raise ValueError("desk requires a machines file")
            # `machines` exits 1 when a machine is offline, after printing the full result: still a snapshot.
            inventory = self._json(["machines", self._desk["file"], "--json"], ok=(0, 1))
            return {"inventory": inventory, "inputs": dict(self._desk["inputs"]), "kinds": dict(self._desk["kinds"]),
                    "start": self._desk.get("start")}
        else:
            raise ValueError("Unknown view")

        return self._json(arguments)

    def flow(self, project: str, member: str | None, thread: str) -> dict[str, Any]:
        """Read the operator-selected project only. Never tick or advance a cursor."""
        for value in [project, *([member] if member is not None else [])]:
            if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,47}", value):
                raise ValueError("Invalid Flow name")
        prefix = ["flow", project]
        report = self._json([*prefix, "status"])
        if report["project"] != project:
            raise ValueError("Unexpected project")
        snapshot = {"report": report}
        if thread:
            if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,47}", thread):
                raise ValueError("Invalid task ID")
            if not any(job["id"] == thread for job in report["jobs"]):
                raise ValueError("Unknown task")
            task = self._json([*prefix, "show", thread])
            if task["id"] != thread or task["project"] != project:
                raise ValueError("Unexpected task")
            snapshot["thread"] = task
        if member:
            snapshot["mail"] = self._json([*prefix, "mail", member])
        return snapshot

    def preview(self, session: str, pane_id: str) -> Any:
        """`kovan -t SESSION preview %ID --json`: read only (no input, no focus or mode change)."""
        if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,47}", session) or not _PANE_ID.fullmatch(pane_id):
            raise ValueError("Invalid preview target")
        return self._json(["-t", session, "preview", pane_id, "--json", "--lines", "40"])

    def unsaved(self) -> list[tuple[str, str]]:
        """`kovan -S SOCKET checkpoints`: the sessions whose layout is not saved, and why. Whoever has switched the saves off knows
        it, so that one is left out, as in KOVAN's own sidebar."""
        result = subprocess.run([*self._prefix, "checkpoints"], stdin=subprocess.DEVNULL, capture_output=True, timeout=5, check=True)
        found = (_NOT_SAVED.fullmatch(line) for line in result.stdout.decode("utf-8").splitlines())
        return [(row["session"], row["why"]) for row in found if row and "KOVAN_CHECKPOINTS=off" not in row["why"]]

    def _json(self, arguments: list[str], ok: tuple[int, ...] = (0,)) -> Any:
        result = subprocess.run(
            [*self._prefix, *arguments],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=10 if arguments[:1] == ["machines"] else 5,
        )
        if result.returncode not in ok:
            raise subprocess.CalledProcessError(result.returncode, arguments[:1])
        return json.loads(result.stdout)


class ReviewSource:
    """`kovan review --json` in one repository directory (the working tree the viewer shows). Read only."""

    def __init__(self, kovan: str, directory: str) -> None:
        if not os.path.isabs(directory) or not os.path.isdir(directory):
            raise ValueError("review directory must be an existing absolute path")
        self._argv = (kovan, "review", "--json")
        self._directory = directory

    def __call__(self) -> Any:
        result = subprocess.run(self._argv, cwd=self._directory, stdin=subprocess.DEVNULL, capture_output=True,
                                timeout=15, check=True)
        return json.loads(result.stdout)


_FLEET_HOST = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,47}")
_FLEET_CSP = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">"


class FleetSource:
    """`kovan fleet HOST=FILE... --html`: KOVAN's own offline page over saved `inbox --json` files. Read only.
    KOVAN exits 1 after printing when a snapshot is incomplete; that page is still shown (it says so itself)."""

    def __init__(self, kovan: str, pairs: list[str]) -> None:
        if not 1 <= len(pairs) <= 64:
            raise ValueError("fleet takes 1 to 64 HOST=FILE pairs")
        for pair in pairs:
            host, sep, path = pair.partition("=")
            if not sep or not _FLEET_HOST.fullmatch(host) or not os.path.isabs(path):
                raise ValueError("fleet pairs are HOST=ABSOLUTE_FILE")
        self._argv = (kovan, "fleet", *pairs, "--html")

    def __call__(self) -> str:
        result = subprocess.run(self._argv, stdin=subprocess.DEVNULL, capture_output=True, timeout=15, check=False)
        if result.returncode not in (0, 1) or not result.stdout:
            raise OSError("kovan fleet failed")
        return result.stdout.decode("utf-8")


def render_fleet_page(page: Any) -> str:
    """Serve KOVAN's fleet page as it is, only when it carries KOVAN's strict policy and no script at all."""
    if not isinstance(page, str) or not page.startswith("<!doctype html>") or _FLEET_CSP not in page[:2048] \
            or re.search(r"<\s*script|\son[a-z]+\s*=|javascript:", page, re.IGNORECASE):
        raise ValueError("fleet page is not KOVAN's script-free page")
    return page


NAVIGATION_KEYS = frozenset({"q", "attention", "workspace", "at", "lane", "rail", "preview", "file"})


def _navigation(parameters: dict[str, list[str]]) -> dict[str, str]:
    """Keep only the fixed navigation keys; their first value each. Anything else never reaches a view."""
    return {key: values[0] for key, values in parameters.items() if key in NAVIGATION_KEYS}


@dataclass(frozen=True)
class _Context:
    """What a renderer may use besides the snapshot: the two local action URLs and the parsed query."""

    focus_url: str
    native_url: str | None
    parameters: dict[str, list[str]]
    navigation: dict[str, str]


def _sidebar(snapshot: Any, c: _Context) -> str:
    panes, unsaved = (snapshot["panes"], snapshot["unsaved"]) if isinstance(snapshot, dict) else (snapshot, ())
    return views.render_sidebar(panes, focus_url=c.focus_url, unsaved=unsaved,
                                attention_only=c.parameters.get("attention", [""])[0] == "1",
                                query=c.parameters.get("q", [""])[0], navigation=c.navigation,
                                native_url=c.native_url)


def _board(snapshot: Any, c: _Context) -> str:
    return views.render_board(snapshot, focus_url=c.focus_url, navigation=c.navigation, native_url=c.native_url)


def _home(snapshot: Any, c: _Context) -> str:
    if isinstance(snapshot, dict) and "home" in snapshot:
        return views.render_home(snapshot["home"], focus_url=c.focus_url, navigation=c.navigation,
                                 preview=snapshot.get("preview"), native_url=c.native_url)
    return views.render_home(snapshot, focus_url=c.focus_url, navigation=c.navigation, native_url=c.native_url)


def _flow(snapshot: Any, c: _Context) -> str:
    if isinstance(snapshot, dict) and "report" in snapshot:
        return views.render_project(snapshot, c.navigation.get("at", ""), native_url=c.native_url)
    return views.render_flow(snapshot, native_url=c.native_url)


@dataclass(frozen=True)
class View:
    """One Toolbelt view: its URL name, its Toolbelt title and its renderer. An optional view exists only when the
    server was given its source (the Review view needs --review-dir)."""

    name: str
    title: str
    render: Callable[[Any, _Context], str]
    optional: bool = False


# The one registry, in Toolbelt order. A new view is one row here (plus its source when it is optional).
REGISTRY: tuple[View, ...] = (
    View("sidebar", "Sidebar", _sidebar),
    View("board", "Board", _board),
    View("home", "Home", _home),
    View("inbox", "Inbox", lambda snapshot, c: views.render_inbox(snapshot)),
    View("flow", "Flow", _flow),
    View("desk", "Desk", lambda snapshot, c: views.render_desk(snapshot)),
    View("review", "Review", lambda snapshot, c: views.render_review(snapshot, c.navigation, c.native_url),
         optional=True),
    View("fleet", "Fleet", lambda snapshot, c: render_fleet_page(snapshot), optional=True),
)
_BY_NAME = {view.name: view for view in REGISTRY}
_VIEW_NAMES = frozenset(_BY_NAME)


def _render(
    name: str,
    snapshot: Any,
    focus_url: str,
    query_string: str,
    native_url: str | None = None,
) -> str:
    """Dispatch a snapshot to its registered pure HTML renderer."""
    view = _BY_NAME.get(name)
    if view is None:
        raise ValueError("Unknown view")
    parameters = parse_qs(query_string, keep_blank_values=True)
    return view.render(snapshot, _Context(focus_url, native_url, parameters, _navigation(parameters)))


class _HTTPServer(ThreadingHTTPServer):
    """HTTP transport carrying the owning ViewServer's configuration."""

    daemon_threads = True

    def __init__(
        self,
        address: tuple[str, int],
        owner: ViewServer,
    ) -> None:
        self.owner = owner
        super().__init__(address, _RequestHandler)

    @property
    def origin(self) -> str:
        return f"http://{_HOST}:{self.server_port}"

    def handle_error(self, request: Any, client_address: Any) -> None:
        # Do not expose request URLs, capability tokens, or tracebacks.
        pass


class _RequestHandler(BaseHTTPRequestHandler):
    """Serve token-protected views and same-origin focus submissions."""

    server: _HTTPServer

    def log_message(self, format: str, *args: Any) -> None:
        # Default access logging would disclose the capability token.
        pass

    def send_error(
        self,
        code: int,
        message: str | None = None,
        explain: str | None = None,
    ) -> None:
        # Replace the standard HTML error document with an empty response.
        self._reply(code)

    def _reply(
        self,
        status: int,
        body: bytes = b"",
        *,
        html: bool = False,
        location: str | None = None,
    ) -> None:
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")

        if html:
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Security-Policy", _CSP)
            # Preserve the Referer for local form submissions without
            # allowing the capability URL to leak to another origin.
            self.send_header("Referrer-Policy", "same-origin")
        else:
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Referrer-Policy", "no-referrer")

        if location is not None:
            self.send_header("Location", location)

        self.send_header("Content-Length", str(len(body)))
        self.end_headers()

        if body and self.command != "HEAD":
            self.wfile.write(body)

    def _problem(self, status: int, text: str, href: str, label: str) -> None:
        """What did not work, and the way on: a Toolbelt view has no address bar and no Back button."""
        self._reply(status, views.render_message(text, href, label).encode("utf-8"), html=True)

    def _route(self) -> tuple[str, str] | None:
        """Check the exact capability segment before dispatching a route."""
        # BaseHTTPRequestHandler normalizes leading double slashes.
        # Check the original request target to reject that alternate form.
        parts = self.requestline.split()
        if len(parts) < 2 or not parts[1].startswith("/"):
            return None
        if parts[1].startswith("//"):
            return None

        path, _, query = self.path.partition("?")
        if not path.startswith("/"):
            return None

        token, separator, remainder = path[1:].partition("/")
        if not separator:
            return None

        try:
            supplied = token.encode("ascii")
        except UnicodeEncodeError:
            return None

        expected = self.server.owner._token.encode("ascii")
        if not hmac.compare_digest(supplied, expected):
            return None

        return "/" + remainder, query

    def _referer_path(self) -> str | None:
        """Return a same-origin Referer path and query, never an authority."""
        referers = self.headers.get_all("Referer", [])
        if len(referers) != 1:
            return None

        referer = referers[0]
        if (
            not referer.isascii()
            or "\\" in referer
            or re.search(r"[\x00-\x20\x7f]", referer)
        ):
            return None

        try:
            parsed = urlsplit(referer)
        except ValueError:
            return None

        if (
            parsed.scheme != "http"
            or parsed.netloc != f"{_HOST}:{self.server.server_port}"
        ):
            return None

        path = parsed.path or "/"
        if parsed.query:
            path += "?" + parsed.query
        return path

    def _same_origin(self) -> bool:
        """Prefer Origin; a supplied invalid Origin cannot use a fallback."""
        origins = self.headers.get_all("Origin", [])
        if origins:
            return len(origins) == 1 and origins[0] == self.server.origin

        return self._referer_path() is not None

    def _return_path(self) -> str:
        """Restrict redirects to known views under this server's token."""
        prefix = f"/{self.server.owner._token}/view/"
        fallback = prefix + "sidebar"

        referer = self._referer_path()
        if referer is None:
            return fallback

        path, _, _ = referer.partition("?")
        if not path.startswith(prefix):
            return fallback

        if path[len(prefix):] not in _VIEW_NAMES:
            return fallback

        return referer

    def _read_pane(self) -> str | None:
        """Read a bounded URL-encoded form, replying on validation errors."""
        content_types = self.headers.get_all("Content-Type", [])
        if (
            len(content_types) != 1
            or self.headers.get_content_type() != _FORM_TYPE
        ):
            self._reply(415)
            return None

        # Do not accept ambiguous framing or chunked submissions.
        if self.headers.get_all("Transfer-Encoding", []):
            self._reply(400)
            return None

        lengths = self.headers.get_all("Content-Length", [])
        if len(lengths) != 1:
            self._reply(400)
            return None

        raw_length = lengths[0].strip()
        if _CONTENT_LENGTH.fullmatch(raw_length) is None:
            self._reply(400)
            return None

        # Bound conversion before calling int(), even for enormous headers.
        normalized = raw_length.lstrip("0") or "0"
        if len(normalized) > len(str(_MAX_BODY)):
            self._reply(413)
            return None

        length = int(normalized)
        if length > _MAX_BODY:
            self._reply(413)
            return None

        try:
            body = self.rfile.read(length)
        except OSError:
            self._reply(400)
            return None

        if len(body) != length:
            self._reply(400)
            return None

        try:
            fields = parse_qs(
                body.decode("utf-8"),
                keep_blank_values=True,
                strict_parsing=True,
                encoding="utf-8",
                errors="strict",
                max_num_fields=_MAX_BODY,
            )
        except (UnicodeError, ValueError):
            self._reply(400)
            return None

        panes = fields.get("pane", [])
        if len(panes) != 1 or _PANE_ID.fullmatch(panes[0]) is None:
            self._reply(400)
            return None

        return panes[0]

    def do_GET(self) -> None:
        route = self._route()
        if route is None:
            self._reply(404)
            return

        path, query = route
        if not path.startswith("/view/"):
            self._reply(404)
            return

        name = path[len("/view/"):]
        if name not in _VIEW_NAMES:
            self._reply(404)
            return

        owner = self.server.owner
        try:
            if name == "flow" and owner._flow_source is not None:
                thread = parse_qs(query).get("thread", [""])[0]
                snapshot = owner._flow_source(thread)
            elif name in owner._optional_sources:
                if owner._optional_sources[name] is None:
                    self._reply(404)
                    return
                snapshot = owner._optional_sources[name]()
            else:
                snapshot = owner._source(name)
                if name == "home":
                    snapshot = owner._remember_home(snapshot)
                if name == "home" and owner._preview_source is not None:
                    snapshot = owner._with_preview(snapshot, query)
                if name == "sidebar" and owner._unsaved_source is not None:
                    snapshot = owner._with_unsaved(snapshot)
            document = _render(
                name,
                snapshot,
                f"/{owner._token}/focus",
                query,
                f"/{owner._token}/native" if owner._native is not None else None,
            )
            body = document.encode("utf-8")
        except Exception:  # noqa: BLE001 - do not expose callback errors over HTTP
            self._problem(502, _SOURCE_ERROR, "?" + query, "Refresh")
            return

        self._reply(200, body, html=True)

    def do_POST(self) -> None:
        route = self._route()
        if route is not None and route[0].startswith("/native/"):
            self._native_action(route[0][len("/native/"):])
            return
        if route is None or route[0] != "/focus":
            self._reply(404)
            return

        if not self._same_origin():
            self._reply(403)
            return

        pane_id = self._read_pane()
        if pane_id is None:
            return

        try:
            shown = self.server.owner._focus(pane_id)
        except Exception:  # noqa: BLE001 - do not expose callback errors over HTTP
            self._problem(502, _FOCUS_ERROR, self._return_path(), "Back")
            return

        if shown is False:
            # No tab of this core shows the pane (closed window, other server): say so, do not pretend.
            self._problem(404, _NOT_SHOWN, self._return_path(), "Back")
            return

        self._reply(303, location=self._return_path())

    def _native_action(self, action: str) -> None:
        """Run one fixed iTerm2 action (close the Toolbelt, back to the terminal); no body, nothing from the page."""
        owner = self.server.owner
        if owner._native is None or action not in NATIVE_ACTIONS:
            self._reply(404)
            return
        if not self._same_origin():
            self._reply(403)
            return
        try:
            done = owner._native(action)
        except Exception:  # noqa: BLE001 - do not expose callback errors over HTTP
            self._problem(502, _NATIVE_ERROR, self._return_path(), "Back")
            return
        if done is False:
            self._problem(404, _NATIVE_ERROR, self._return_path(), "Back")
            return
        self._reply(303, location=self._return_path())


class ViewServer:
    """Manage a loopback-only HTTP server with a per-instance capability."""

    def __init__(
        self,
        source: Callable[[str], Any],
        focus: Callable[[str], bool],
        *,
        flow_source: Callable[[str], Any] | None = None,
        preview_source: Callable[[str, str], Any] | None = None,
        unsaved_source: Callable[[], list[tuple[str, str]]] | None = None,
        review_source: Callable[[], Any] | None = None,
        fleet_source: Callable[[], Any] | None = None,
        lifetime_of: Callable[[str], Any] | None = None,
        native: Callable[[str], bool] | None = None,
        host: str = _HOST,
        port: int = 0,
    ) -> None:
        if host != _HOST:
            raise ValueError("ViewServer must bind to 127.0.0.1")

        self._source = source
        self._flow_source = flow_source
        self._preview_source = preview_source
        self._unsaved_source = unsaved_source
        self._review_source = review_source
        self._optional_sources = {"review": review_source, "fleet": fleet_source}
        self._focus = focus
        self._native = native
        self._host = host
        self._port = port
        self._token = secrets.token_urlsafe(24)
        self._home_memory: dict[tuple[Any, Any], tuple[list, int, Any]] = {}
        self._lifetime_of = lifetime_of
        self._memory_lock = threading.Lock()      # not self._lock: stop() holds that while joining request threads
        self._httpd: _HTTPServer | None = None
        self._thread: threading.Thread | None = None
        self._lock = threading.Lock()

    def start(self) -> None:
        """Bind the configured port and start serving in a background thread."""
        with self._lock:
            if self._httpd is not None:
                return

            httpd = _HTTPServer((self._host, self._port), self)
            thread = threading.Thread(
                target=httpd.serve_forever,
                kwargs={"poll_interval": 0.05},
                name="kovan-iterm2-view-server",
                daemon=True,
            )

            try:
                thread.start()
            except BaseException:
                httpd.server_close()
                raise

            self._httpd = httpd
            self._thread = thread

    def stop(self) -> None:
        """Stop serving, release the listening socket, and join the thread."""
        with self._lock:
            httpd = self._httpd
            thread = self._thread

            if httpd is None:
                return

            try:
                httpd.shutdown()
            finally:
                httpd.server_close()
                if thread is not None:
                    thread.join()
                self._httpd = None
                self._thread = None

    def _remember_home(self, groups: Any) -> Any:
        """KOVAN's desk STALE rule (desk.md: a session that did not answer shows its last good read): keep the last
        readable panes of each (socket, session); a session that comes back unavailable gets them with stale_ms, the
        time of that read. Without a previous read it stays unavailable."""
        import time

        if not isinstance(groups, list) or self._lifetime_of is None:
            return groups              # without the server's lifetime a remembered %N could name another pane
        now = int(time.time() * 1000)
        lifetimes: dict[Any, Any] = {}

        def lifetime(socket: Any) -> Any:
            if socket not in lifetimes:
                lifetimes[socket] = self._lifetime_of(socket) if isinstance(socket, str) else None
            return lifetimes[socket]

        result = []
        with self._memory_lock:
            for row in groups:
                if not isinstance(row, dict):
                    result.append(row)
                    continue
                key = (row.get("socket"), row.get("session"))   # one entry per session of one server
                if row.get("unavailable") is False and isinstance(row.get("panes"), list):
                    current = lifetime(row.get("socket"))
                    if current is not None:
                        self._home_memory[key] = (row["panes"], now, current)
                elif row.get("unavailable") is True and key in self._home_memory:
                    panes, seen, then = self._home_memory[key]
                    if lifetime(row.get("socket")) == then:
                        row = {**row, "unavailable": False, "panes": panes, "stale_ms": seen}
                    else:
                        del self._home_memory[key]              # the server restarted: its old %N mean nothing
                result.append(row)
        return result

    def _with_preview(self, groups: Any, query: str) -> Any:
        """Home with preview=1: fetch the selected pane's preview; a failed read shows as unavailable (None)."""
        navigation = _navigation(parse_qs(query, keep_blank_values=True))
        if navigation.get("preview") != "1":
            return groups
        selected = views.home_selection(groups, navigation)
        if selected is None:
            return groups
        try:
            preview = self._preview_source(*selected)
        except Exception:  # noqa: BLE001 - a pane that closed or left the session must not break Home
            preview = None
        return {"home": groups, "preview": preview}

    def _with_unsaved(self, panes: Any) -> Any:
        """The panes, and what is not saved. An older KOVAN has no answer to that: then the view is as it was."""
        try:
            unsaved = self._unsaved_source()
        except Exception:  # noqa: BLE001 - a second reading must not take the panes away
            unsaved = []
        return {"panes": panes, "unsaved": unsaved}

    def available_views(self) -> tuple[View, ...]:
        """The registry minus the optional views whose source this server was not given."""
        return tuple(view for view in REGISTRY
                     if not view.optional or self._optional_sources.get(view.name) is not None)

    def url(self, name: str) -> str:
        """Return the complete capability URL for a running server's view."""
        if name not in _VIEW_NAMES:
            raise ValueError("Unknown view")

        with self._lock:
            if self._httpd is None:
                raise RuntimeError("ViewServer is not running")

            return f"{self._httpd.origin}/{self._token}/view/{name}"
