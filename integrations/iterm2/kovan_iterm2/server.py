# integrations/iterm2/kovan_iterm2/server.py
"""Local HTTP server for KOVAN's native iTerm2 Toolbelt views.

MEASURED:
- views.py:1-2 identifies the supplied module as the HTML renderer:
  "Pure HTML renderers for KOVAN's iTerm2 Toolbelt views."
- views.py:12-13 describes the home snapshot as flat records with
  "group", "session", "panes", and "unavailable".
- views.py:14-15 identifies "def parse_list(document: str | bytes)"
  as the snapshot validation entry point.

HYPOTHESIS:
- A threaded loopback server is appropriate for concurrent Toolbelt views.
- A false focus result is a completed focus attempt, not an HTTP failure.
- Retaining a same-origin view's query string preserves sidebar filters.

This implementation has not been executed.
"""

from __future__ import annotations

from collections.abc import Callable
import hmac
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import re
import secrets
import subprocess
import threading
from typing import Any
from urllib.parse import parse_qs, urlsplit

from . import views


__all__ = ["ViewServer", "KovanSource"]


_HOST = "127.0.0.1"
_MAX_BODY = 4096
_FORM_TYPE = "application/x-www-form-urlencoded"
_PANE_ID = re.compile(r"%[0-9]+")
_CONTENT_LENGTH = re.compile(r"[0-9]+")
_VIEW_NAMES = frozenset({"sidebar", "board", "home", "inbox", "flow"})

_CSP = (
    "default-src 'none'; "
    "style-src 'unsafe-inline'; "
    "form-action 'self'; "
    "base-uri 'none'"
)

_SOURCE_ERROR = b"Unable to load view.\n"
_FOCUS_ERROR = b"Unable to focus pane.\n"
_NOT_SHOWN = b"Pane is not shown in iTerm2.\n"


class KovanSource:
    """Read parsed JSON snapshots from a fixed KOVAN command prefix."""

    def __init__(
        self,
        kovan_argv_prefix: list[str],
        groups_file: str | None,
    ) -> None:
        if not kovan_argv_prefix:
            raise ValueError("kovan_argv_prefix must not be empty")

        self._prefix = tuple(kovan_argv_prefix)
        self._groups_file = groups_file

    def __call__(self, name: str) -> Any:
        if name in ("sidebar", "board"):
            arguments = ["list"]
        elif name == "inbox":
            arguments = ["inbox", "--json"]
        elif name == "flow":
            arguments = ["history", "--json"]
        elif name == "home":
            if self._groups_file is None:
                raise ValueError("home requires a groups file")
            arguments = ["home", "--groups", self._groups_file, "--json"]
        else:
            raise ValueError("Unknown view")

        result = subprocess.run(
            [*self._prefix, *arguments],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=5,
            check=True,
        )
        return json.loads(result.stdout)


def _render(
    name: str,
    snapshot: Any,
    focus_url: str,
    query_string: str,
) -> str:
    """Dispatch a snapshot to its corresponding pure HTML renderer."""
    if name == "sidebar":
        parameters = parse_qs(query_string, keep_blank_values=True)
        return views.render_sidebar(
            snapshot,
            focus_url=focus_url,
            attention_only=parameters.get("attention", [""])[0] == "1",
            query=parameters.get("q", [""])[0],
        )

    if name == "board":
        return views.render_board(snapshot, focus_url=focus_url)

    if name == "home":
        return views.render_home(snapshot, focus_url=focus_url)

    if name == "inbox":
        return views.render_inbox(snapshot)

    if name == "flow":
        return views.render_flow(snapshot)

    raise ValueError("Unknown view")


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
            snapshot = owner._source(name)
            document = _render(
                name,
                snapshot,
                f"/{owner._token}/focus",
                query,
            )
            body = document.encode("utf-8")
        except Exception:
            self._reply(502, _SOURCE_ERROR)
            return

        self._reply(200, body, html=True)

    def do_POST(self) -> None:
        route = self._route()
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
        except Exception:
            self._reply(502, _FOCUS_ERROR)
            return

        if shown is False:
            # No tab of this core shows the pane (closed window, other server): say so, do not pretend.
            self._reply(404, _NOT_SHOWN)
            return

        self._reply(303, location=self._return_path())


class ViewServer:
    """Manage a loopback-only HTTP server with a per-instance capability."""

    def __init__(
        self,
        source: Callable[[str], Any],
        focus: Callable[[str], bool],
        *,
        host: str = _HOST,
        port: int = 0,
    ) -> None:
        if host != _HOST:
            raise ValueError("ViewServer must bind to 127.0.0.1")

        self._source = source
        self._focus = focus
        self._host = host
        self._port = port
        self._token = secrets.token_urlsafe(24)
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

    def url(self, name: str) -> str:
        """Return the complete capability URL for a running server's view."""
        if name not in _VIEW_NAMES:
            raise ValueError("Unknown view")

        with self._lock:
            if self._httpd is None:
                raise RuntimeError("ViewServer is not running")

            return f"{self._httpd.origin}/{self._token}/view/{name}"
