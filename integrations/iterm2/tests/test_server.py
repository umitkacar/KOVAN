# integrations/iterm2/tests/test_server.py
"""HTTP integration tests for KOVAN's iTerm2 Toolbelt server.

MEASURED:
- views.py:1-2 describes the supplied implementation as
  "Pure HTML renderers for KOVAN's iTerm2 Toolbelt views."
- views.py:12-13 identifies the home fixture's flat fields as
  "group", "session", "panes", and "unavailable".
- views.py:14-15 identifies "def parse_list(document: str | bytes)"
  as the pane snapshot validation entry point.

HYPOTHESIS:
- The fixture directory contains list, home, inbox, and history JSON
  snapshots. Alternative pane and history fixture names are supported.
- Sidebar attention filtering selects blocked, down, and done panes.
- Redirects preserve same-origin view query strings.

The fixture files were not supplied with the renderer. Their exact names
and contents could not be verified. These tests have not been executed.
"""

from __future__ import annotations

from html.parser import HTMLParser
import json
from pathlib import Path
import sys
import tempfile
from typing import Any
import unittest
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import (
    HTTPRedirectHandler,
    ProxyHandler,
    Request,
    build_opener,
)

from kovan_iterm2.server import KovanSource, ViewServer


_FIXTURES = Path(__file__).resolve().parent / "fixtures" / "views"
_FORM_TYPE = "application/x-www-form-urlencoded"

_FIXTURE_NAMES = {
    "sidebar": ("list.json", "panes.json", "sidebar.json", "board.json"),
    "board": ("list.json", "panes.json", "board.json", "sidebar.json"),
    "home": ("home.json",),
    "inbox": ("inbox.json",),
    "flow": ("history.json", "flow.json"),
}

_VIEW_TITLES = {
    "sidebar": "PANES",
    "board": "TASK BOARD",
    "home": "HOME",
    "inbox": "INBOX",
    "flow": "FLOW",
}


def _fixture(name: str) -> Any:
    """Read a real view fixture as a parsed JSON snapshot."""
    candidates = _FIXTURE_NAMES[name]

    for filename in candidates:
        path = _FIXTURES / filename
        if path.is_file():
            return json.loads(path.read_bytes())

    # Permit a shared pane snapshot stored in a home fixture.
    if name in ("sidebar", "board"):
        home_path = _FIXTURES / "home.json"
        if home_path.is_file():
            records = json.loads(home_path.read_bytes())
            for record in records:
                if not record.get("unavailable") and record.get("panes"):
                    return record["panes"]

    raise FileNotFoundError(
        f"No fixture for {name!r} in {_FIXTURES}; "
        f"expected one of {', '.join(candidates)}"
    )


class _NoRedirect(HTTPRedirectHandler):
    """Expose the original 303 instead of following it with GET."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class _PaneForms(HTMLParser):
    """Collect native focus controls without depending on HTML formatting."""

    def __init__(self) -> None:
        super().__init__()
        self.pane_ids: list[str] = []
        self.actions: list[str] = []

    def handle_starttag(
        self,
        tag: str,
        attrs: list[tuple[str, str | None]],
    ) -> None:
        attributes = dict(attrs)

        if tag == "form" and attributes.get("method", "").lower() == "post":
            action = attributes.get("action")
            if action is not None:
                self.actions.append(action)

        if tag == "input" and attributes.get("name") == "pane":
            value = attributes.get("value")
            if value is not None:
                self.pane_ids.append(value)


def _forms(body: bytes) -> _PaneForms:
    parser = _PaneForms()
    parser.feed(body.decode("utf-8"))
    parser.close()
    return parser


class ViewServerTests(unittest.TestCase):
    """Exercise the server through a real ephemeral loopback socket."""

    def setUp(self) -> None:
        self.snapshots = {
            name: _fixture(name)
            for name in _FIXTURE_NAMES
        }
        self.loaded: list[str] = []
        self.focused: list[str] = []

        def source(name: str) -> Any:
            self.loaded.append(name)
            return self.snapshots[name]

        self.focus_result = True

        def focus(pane_id: str) -> bool:
            self.focused.append(pane_id)
            return self.focus_result

        self.server = ViewServer(source, focus, port=0)
        self.addCleanup(self.server.stop)
        self.server.start()

        self.opener = build_opener(ProxyHandler({}), _NoRedirect())
        self.sidebar_url = self.server.url("sidebar")

        parsed = urlsplit(self.sidebar_url)
        self.origin = f"{parsed.scheme}://{parsed.netloc}"
        self.token = parsed.path.split("/")[1]
        self.focus_path = f"/{self.token}/focus"
        self.focus_url = self.origin + self.focus_path

    def _request(
        self,
        url: str,
        *,
        data: bytes | None = None,
        headers: dict[str, str] | None = None,
        method: str | None = None,
    ) -> tuple[int, Any, bytes]:
        request = Request(
            url,
            data=data,
            headers=headers or {},
            method=method,
        )

        try:
            response = self.opener.open(request, timeout=5)
        except HTTPError as error:
            response = error

        with response:
            status = response.getcode()
            response_headers = response.headers
            body = response.read()

        self.assertEqual(response_headers.get("Cache-Control"), "no-store")
        self.assertEqual(
            response_headers.get("X-Content-Type-Options"),
            "nosniff",
        )

        if response_headers.get_content_type() == "text/html":
            self.assertNotEqual(
                response_headers.get("Referrer-Policy"),
                "no-referrer",
            )
        else:
            self.assertEqual(
                response_headers.get("Referrer-Policy"),
                "no-referrer",
            )

        return status, response_headers, body

    def _post(
        self,
        pane: str = "%17",
        *,
        body: bytes | None = None,
        origin: str | None = None,
        referer: str | None = None,
        content_type: str = _FORM_TYPE,
        include_origin: bool = True,
        url: str | None = None,
    ) -> tuple[int, Any, bytes]:
        headers = {"Content-Type": content_type}

        if include_origin:
            headers["Origin"] = self.origin if origin is None else origin

        if referer is not None:
            headers["Referer"] = referer

        if body is None:
            body = urlencode({"pane": pane}).encode("ascii")

        return self._request(
            self.focus_url if url is None else url,
            data=body,
            headers=headers,
            method="POST",
        )

    def test_url_uses_ephemeral_loopback_port_and_capability(self) -> None:
        parsed = urlsplit(self.sidebar_url)

        self.assertEqual(parsed.scheme, "http")
        self.assertEqual(parsed.hostname, "127.0.0.1")
        self.assertIsNotNone(parsed.port)
        self.assertGreater(parsed.port, 0)
        self.assertRegex(self.token, r"^[A-Za-z0-9_-]{32}$")
        self.assertEqual(parsed.path, f"/{self.token}/view/sidebar")

        for name in _VIEW_TITLES:
            with self.subTest(name=name):
                self.assertEqual(
                    self.server.url(name),
                    f"{self.origin}/{self.token}/view/{name}",
                )

    def test_token_is_fresh_per_server(self) -> None:
        other = ViewServer(
            lambda name: self.snapshots[name],
            lambda pane_id: True,
        )
        self.addCleanup(other.stop)
        other.start()

        other_token = urlsplit(other.url("sidebar")).path.split("/")[1]
        self.assertNotEqual(other_token, self.token)

        status, _, body = self._request(
            f"{self.origin}/{other_token}/view/sidebar"
        )
        self.assertEqual(status, 404)
        self.assertEqual(body, b"")
        self.assertEqual(self.loaded, [])

    def test_get_requires_exact_token_prefix(self) -> None:
        replacement = "A" if self.token[0] != "A" else "B"
        wrong_token = replacement + self.token[1:]

        paths = (
            "/",
            "/view/sidebar",
            "/wrong/view/sidebar",
            f"/{wrong_token}/view/sidebar",
            f"/{self.token[:-1]}/view/sidebar",
            f"/{self.token}extra/view/sidebar",
            f"/extra/{self.token}/view/sidebar",
            f"/{self.token}%2Fview/sidebar",
            f"/{self.token}/view/unknown",
            f"/{self.token}/view/sidebar/extra",
            f"/{self.token}/focus",
        )

        for path in paths:
            with self.subTest(path=path):
                status, _, body = self._request(self.origin + path)
                self.assertEqual(status, 404)
                self.assertEqual(body, b"")

        self.assertEqual(self.loaded, [])
        self.assertEqual(self.focused, [])

    def test_post_requires_exact_token_prefix(self) -> None:
        paths = (
            "/focus",
            "/wrong/focus",
            f"/{self.token}extra/focus",
            f"/{self.token}/view/sidebar",
            f"/{self.token}/focus/extra",
        )

        for path in paths:
            with self.subTest(path=path):
                status, _, body = self._post(url=self.origin + path)
                self.assertEqual(status, 404)
                self.assertEqual(body, b"")

        self.assertEqual(self.focused, [])

    def test_each_view_returns_html_csp_and_security_headers(self) -> None:
        for name, title in _VIEW_TITLES.items():
            with self.subTest(name=name):
                status, headers, body = self._request(self.server.url(name))

                self.assertEqual(status, 200)
                self.assertEqual(headers.get_content_type(), "text/html")
                self.assertEqual(headers.get_content_charset(), "utf-8")
                self.assertEqual(headers.get("Cache-Control"), "no-store")
                self.assertEqual(
                    int(headers["Content-Length"]),
                    len(body),
                )

                csp = headers.get("Content-Security-Policy")
                self.assertIsNotNone(csp)
                self.assertIn("default-src 'none'", csp)
                self.assertIn("style-src 'unsafe-inline'", csp)
                self.assertIn("form-action 'self'", csp)

                document = body.decode("utf-8")
                self.assertIn("<!doctype html>", document.lower())
                self.assertIn(f"<title>KOVAN / {title}</title>", document)

                if name in ("sidebar", "board", "home"):
                    forms = _forms(body)
                    for action in forms.actions:
                        self.assertEqual(action, self.focus_path)

        self.assertEqual(self.loaded, list(_VIEW_TITLES))
        self.assertEqual(self.focused, [])

    def test_sidebar_renders_native_focus_forms(self) -> None:
        panes = self.snapshots["sidebar"]
        self.assertTrue(panes, "A nonempty pane fixture is required")

        status, _, body = self._request(self.sidebar_url)
        self.assertEqual(status, 200)

        forms = _forms(body)
        self.assertEqual(forms.pane_ids, [pane["id"] for pane in panes])
        self.assertEqual(forms.actions, [self.focus_path] * len(panes))

    def test_sidebar_attention_filter(self) -> None:
        panes = self.snapshots["sidebar"]
        expected = [
            pane["id"]
            for pane in panes
            if pane["state"] in {"blocked", "down", "done"}
        ]

        status, _, body = self._request(self.sidebar_url + "?attention=1")
        self.assertEqual(status, 200)
        self.assertEqual(_forms(body).pane_ids, expected)

        status, _, body = self._request(self.sidebar_url + "?attention=0")
        self.assertEqual(status, 200)
        self.assertEqual(
            _forms(body).pane_ids,
            [pane["id"] for pane in panes],
        )

    def test_sidebar_query_filter_and_url_decoding(self) -> None:
        panes = self.snapshots["sidebar"]
        self.assertTrue(panes, "A nonempty pane fixture is required")

        # Use fixture-derived records with distinctive searchable text.
        # Preserve every schema field except the displayed task.
        first = dict(panes[0])
        first["task"] = "Investigate A+B & review"
        self.snapshots["sidebar"] = [first, *panes[1:]]

        query = "a+b & REVIEW"
        url = self.sidebar_url + "?" + urlencode({"q": query})
        status, _, body = self._request(url)

        self.assertEqual(status, 200)
        self.assertEqual(_forms(body).pane_ids, [first["id"]])

        url = self.sidebar_url + "?" + urlencode(
            {"q": "no-such-pane-7f8a31d421"}
        )
        status, _, body = self._request(url)

        self.assertEqual(status, 200)
        self.assertEqual(_forms(body).pane_ids, [])
        self.assertIn(b"No matching panes.", body)

    def test_sidebar_combines_attention_and_query(self) -> None:
        panes = self.snapshots["sidebar"]
        self.assertTrue(panes, "A nonempty pane fixture is required")

        blocked = dict(panes[0])
        blocked.update(
            id="%90001",
            state="blocked",
            task="Shared filter phrase",
        )

        working = dict(panes[0])
        working.update(
            id="%90002",
            state="working",
            task="Shared filter phrase",
        )

        done = dict(panes[0])
        done.update(
            id="%90003",
            state="done",
            task="Unrelated task",
        )

        self.snapshots["sidebar"] = [blocked, working, done]

        query = urlencode({"attention": "1", "q": "shared filter"})
        status, _, body = self._request(self.sidebar_url + "?" + query)

        self.assertEqual(status, 200)
        self.assertEqual(_forms(body).pane_ids, ["%90001"])

    def test_focus_post_calls_focus_and_redirects_to_referer(self) -> None:
        referer = self.server.url("board")
        status, headers, body = self._post("%17", referer=referer)

        self.assertEqual(status, 303)
        self.assertEqual(headers.get("Location"), urlsplit(referer).path)
        self.assertEqual(body, b"")
        self.assertEqual(self.focused, ["%17"])
        self.assertEqual(self.loaded, [])

    def test_focus_of_a_pane_not_shown_is_404_not_a_redirect(self) -> None:
        self.focus_result = False
        status, headers, _ = self._post("%99", referer=self.server.url("sidebar"))

        self.assertEqual(status, 404)
        self.assertIsNone(headers.get("Location"))
        self.assertEqual(self.focused, ["%99"])

    def test_focus_preserves_sidebar_query(self) -> None:
        query = urlencode({"attention": "1", "q": "task A+B"})
        referer = self.sidebar_url + "?" + query

        status, headers, _ = self._post("%42", referer=referer)

        self.assertEqual(status, 303)
        self.assertEqual(
            headers.get("Location"),
            f"/{self.token}/view/sidebar?{query}",
        )
        self.assertEqual(self.focused, ["%42"])

    def test_focus_accepts_same_origin_referer_without_origin(self) -> None:
        referer = self.server.url("home")
        status, headers, _ = self._post(
            "%9",
            include_origin=False,
            referer=referer,
        )

        self.assertEqual(status, 303)
        self.assertEqual(headers.get("Location"), urlsplit(referer).path)
        self.assertEqual(self.focused, ["%9"])

    def test_focus_accepts_origin_without_referer(self) -> None:
        status, headers, _ = self._post("%0")

        self.assertEqual(status, 303)
        self.assertEqual(
            headers.get("Location"),
            f"/{self.token}/view/sidebar",
        )
        self.assertEqual(self.focused, ["%0"])

    def test_focus_redirect_rejects_non_view_and_external_referers(self) -> None:
        referers = (
            self.origin + "/",
            self.origin + "/other/view/board",
            self.origin + self.focus_path,
            self.origin + f"/{self.token}/view/../focus",
            self.origin + f"/{self.token}/view/unknown",
            f"https://example.invalid/{self.token}/view/board",
            f"http://127.0.0.1.invalid/{self.token}/view/board",
        )

        for referer in referers:
            with self.subTest(referer=referer):
                status, headers, _ = self._post("%8", referer=referer)

                self.assertEqual(status, 303)
                self.assertEqual(
                    headers.get("Location"),
                    f"/{self.token}/view/sidebar",
                )

        self.assertEqual(self.focused, ["%8"] * len(referers))

    def test_focus_rejects_bad_pane_ids(self) -> None:
        invalid = (
            "",
            "%",
            "17",
            "%-1",
            "%1.5",
            "%1 ",
            " %1",
            "%1\n",
            "%1/2",
            "%12abc",
            "%１２",
            "%1;echo",
        )

        for pane in invalid:
            with self.subTest(pane=pane):
                status, _, _ = self._post(pane)
                self.assertEqual(status, 400)

        self.assertEqual(self.focused, [])

    def test_focus_rejects_missing_and_duplicate_pane_fields(self) -> None:
        bodies = (
            b"",
            b"other=value",
            b"pane=",
            b"pane=%251&pane=%252",
            b"pane",
            b"pane=%FF",
        )

        for body in bodies:
            with self.subTest(body=body):
                status, _, _ = self._post(body=body)
                self.assertEqual(status, 400)

        self.assertEqual(self.focused, [])

    def test_focus_rejects_wrong_origin(self) -> None:
        port = urlsplit(self.sidebar_url).port
        other_port = 1 if port != 1 else 2

        origins = (
            "null",
            "https://example.invalid",
            f"http://localhost:{port}",
            f"https://127.0.0.1:{port}",
            f"http://127.0.0.1:{other_port}",
            f"http://127.0.0.1:{port}.example.invalid",
            self.origin + "/",
        )

        for origin in origins:
            with self.subTest(origin=origin):
                status, _, _ = self._post(origin=origin)
                self.assertEqual(status, 403)

        self.assertEqual(self.focused, [])

    def test_wrong_origin_cannot_fall_back_to_valid_referer(self) -> None:
        status, _, _ = self._post(
            origin="https://example.invalid",
            referer=self.sidebar_url,
        )

        self.assertEqual(status, 403)
        self.assertEqual(self.focused, [])

    def test_focus_requires_origin_or_same_origin_referer(self) -> None:
        for referer in (
            None,
            "https://example.invalid/",
            "http://localhost/",
            "http://127.0.0.1:1/",
            "/relative/path",
        ):
            with self.subTest(referer=referer):
                status, _, _ = self._post(
                    include_origin=False,
                    referer=referer,
                )
                self.assertEqual(status, 403)

        self.assertEqual(self.focused, [])

    def test_focus_rejects_oversize_body(self) -> None:
        prefix = b"pane=%251&padding="
        body = prefix + b"x" * (4097 - len(prefix))
        self.assertEqual(len(body), 4097)

        status, _, _ = self._post(body=body)

        self.assertIn(status, (400, 413))
        self.assertEqual(self.focused, [])

    def test_focus_accepts_body_at_size_limit(self) -> None:
        prefix = b"pane=%251&padding="
        body = prefix + b"x" * (4096 - len(prefix))
        self.assertEqual(len(body), 4096)

        status, _, _ = self._post(body=body)

        self.assertEqual(status, 303)
        self.assertEqual(self.focused, ["%1"])

    def test_focus_rejects_wrong_content_type(self) -> None:
        for content_type in (
            "application/json",
            "text/plain",
            "multipart/form-data",
            "application/octet-stream",
        ):
            with self.subTest(content_type=content_type):
                status, _, _ = self._post(content_type=content_type)
                self.assertIn(status, (400, 415))

        self.assertEqual(self.focused, [])

    def test_focus_accepts_form_content_type_with_charset(self) -> None:
        status, _, _ = self._post(
            "%31",
            content_type=_FORM_TYPE + "; charset=UTF-8",
        )

        self.assertEqual(status, 303)
        self.assertEqual(self.focused, ["%31"])

    def test_every_page_can_be_read_again(self) -> None:
        """No page reloads by itself: Inbox, Flow and Desk stood still at what they said when they were opened."""
        from kovan_iterm2 import server as module
        empty = {
            "sidebar": [], "board": [], "home": [], "flow": [],
            "inbox": {"complete": True, "items": [], "errors": [], "working": 0, "idle": 0, "unknown": 0},
            "desk": {"inventory": {"version": 1, "complete": True, "machines": []}},
        }
        self.assertEqual(set(empty), {view.name for view in module.REGISTRY if not view.optional})
        for name, snapshot in empty.items():
            with self.subTest(view=name):
                self.assertRegex(module._render(name, snapshot, "/t/focus", ""), r'<a accesskey="r" href="[^"]*">Refresh</a>')

    def test_an_inbox_that_is_not_complete_is_shown_with_its_reasons(self) -> None:
        """`kovan inbox --json` prints the report and then exits 1."""
        import sys as _sys
        from kovan_iterm2.server import KovanSource
        report = ('{"complete": false, "items": [], "errors": ["Session lookup failed."], "working": 0, "idle": 0, '
                  '"unknown": 0}')
        kovan = [_sys.executable, "-c", f"import sys; print({report!r}); sys.exit(1)"]
        server = ViewServer(KovanSource(kovan, None), lambda pane_id: True)
        self.addCleanup(server.stop)
        server.start()
        status, _, body = self._request(server.url("inbox"))
        self.assertEqual(status, 200)
        self.assertIn(b"Session lookup failed.", body)

    def test_source_exception_returns_fixed_502(self) -> None:
        secret = "private-source-exception-3a71"

        def source(name: str) -> Any:
            raise RuntimeError(secret)

        server = ViewServer(source, lambda pane_id: True)
        self.addCleanup(server.stop)
        server.start()

        status, headers, body = self._request(server.url("sidebar"))

        self.assertEqual(status, 502)
        self.assertEqual(headers.get_content_type(), "text/html")
        self.assertIn(b"Unable to load view.", body)
        self.assertIn(b'<a accesskey="r" href="?">Refresh</a>', body, "the way on when KOVAN has started")
        self.assertNotIn(secret.encode("ascii"), body)
        self.assertNotIn(b"RuntimeError", body)
        self.assertNotIn(b"Traceback", body)

    def test_invalid_source_snapshot_returns_fixed_502(self) -> None:
        self.snapshots["sidebar"] = {"private": "invalid-snapshot-secret"}

        status, _, body = self._request(self.sidebar_url)

        self.assertEqual(status, 502)
        self.assertIn(b"Unable to load view.", body)
        self.assertNotIn(b"invalid-snapshot-secret", body)

    def test_focus_exception_returns_fixed_502(self) -> None:
        secret = "private-focus-exception-918f"

        def focus(pane_id: str) -> bool:
            raise RuntimeError(secret)

        server = ViewServer(lambda name: self.snapshots[name], focus)
        self.addCleanup(server.stop)
        server.start()

        parsed = urlsplit(server.url("sidebar"))
        origin = f"{parsed.scheme}://{parsed.netloc}"
        token = parsed.path.split("/")[1]

        status, headers, body = self._request(
            f"{origin}/{token}/focus",
            data=urlencode({"pane": "%12"}).encode("ascii"),
            headers={
                "Content-Type": _FORM_TYPE,
                "Origin": origin,
            },
            method="POST",
        )

        self.assertEqual(status, 502)
        self.assertEqual(headers.get_content_type(), "text/html")
        self.assertIn(b"Unable to focus pane.", body)
        self.assertIn(f'href="/{token}/view/sidebar">Back</a>'.encode(), body)
        self.assertNotIn(secret.encode("ascii"), body)
        self.assertNotIn(b"RuntimeError", body)
        self.assertNotIn(b"Traceback", body)
        self.assertIsNone(headers.get("Location"))

    def test_host_other_than_ipv4_loopback_is_refused(self) -> None:
        hosts = (
            "0.0.0.0",
            "localhost",
            "::1",
            "::",
            "127.0.0.2",
            "192.0.2.10",   # RFC 5737 documentation address
            "",
        )

        for host in hosts:
            with self.subTest(host=host):
                with self.assertRaises(ValueError):
                    ViewServer(
                        lambda name: self.snapshots[name],
                        lambda pane_id: True,
                        host=host,
                    )

    def test_unknown_view_url_is_refused(self) -> None:
        for name in ("unknown", "", "../focus", "sidebar?attention=1"):
            with self.subTest(name=name):
                with self.assertRaises(ValueError):
                    self.server.url(name)

    def test_start_and_stop_are_idempotent(self) -> None:
        original_url = self.server.url("sidebar")

        self.server.start()
        self.assertEqual(self.server.url("sidebar"), original_url)

        status, _, _ = self._request(original_url)
        self.assertEqual(status, 200)

        self.server.stop()
        self.server.stop()

        with self.assertRaises(RuntimeError):
            self.server.url("sidebar")

        self.server.start()
        status, _, _ = self._request(self.server.url("sidebar"))
        self.assertEqual(status, 200)


class NavigationKeyTests(unittest.TestCase):
    """The server keeps only the fixed navigation keys, independent of the views' own filter."""

    def test_only_fixed_navigation_keys_pass(self) -> None:
        from urllib.parse import parse_qs

        from kovan_iterm2.server import NAVIGATION_KEYS, _navigation

        self.assertEqual(NAVIGATION_KEYS, {"q", "attention", "workspace", "at", "lane", "rail", "preview", "file"})
        query = "q=a&attention=1&workspace=0&at=T1&lane=review&rail=open&evil=1&focus=%251&q=second"
        self.assertEqual(
            _navigation(parse_qs(query, keep_blank_values=True)),
            {"q": "a", "attention": "1", "workspace": "0", "at": "T1", "lane": "review", "rail": "open"},
        )


class KovanSourceTests(unittest.TestCase):
    """Exercise KovanSource with real subprocesses and no patched objects."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def _python_source(
        self,
        program: str,
        groups_file: str | None = None,
    ) -> KovanSource:
        return KovanSource(
            [sys.executable, "-c", program],
            groups_file,
        )

    def test_flow_refuses_a_thread_not_in_the_report_before_show(self) -> None:
        # A real child process answers `flow P status` and logs every call; `show` must never run
        # for a well-formed id that the report does not list.
        log = self.directory / "calls.log"
        program = (
            "import json, sys\n"
            "args = sys.argv[2:]\n"
            "open(sys.argv[1], 'a').write(' '.join(args) + '\\n')\n"
            "if args[-1] == 'status':\n"
            "    json.dump({'project': 'demo', 'jobs': [{'id': 'T1'}]}, sys.stdout)\n"
            "else:\n"
            "    json.dump({'id': args[-1], 'project': 'demo'}, sys.stdout)\n"
        )
        source = KovanSource([sys.executable, "-c", program, str(log)], None)

        with self.assertRaisesRegex(ValueError, "Unknown task"):
            source.flow("demo", None, "T9")
        self.assertEqual(log.read_text().split("\n")[:-1], ["flow demo status"])

        snapshot = source.flow("demo", None, "T1")
        self.assertEqual(snapshot["thread"]["id"], "T1")
        self.assertIn("flow demo show T1", log.read_text())

    def test_command_dispatch_and_closed_standard_input(self) -> None:
        # A real child process reports its arguments and stdin as JSON.
        program = (
            "import json, sys\n"
            "json.dump({'argv': sys.argv[1:], "
            "'stdin': sys.stdin.read()}, sys.stdout)\n"
        )
        groups_file = str(self.directory / "groups with spaces.json")
        source = self._python_source(program, groups_file)

        expected = {
            "sidebar": ["list"],
            "board": ["list"],
            "inbox": ["inbox", "--json"],
            "flow": ["history", "--json"],
            "home": ["home", "--groups", groups_file, "--json"],
        }

        for name, arguments in expected.items():
            with self.subTest(name=name):
                self.assertEqual(
                    source(name),
                    {"argv": arguments, "stdin": ""},
                )

    def test_source_returns_parsed_fixture_json(self) -> None:
        snapshot = _fixture("inbox")
        document = json.dumps(snapshot, ensure_ascii=False)
        fixture_path = self.directory / "snapshot.json"
        fixture_path.write_text(document, encoding="utf-8")

        program = (
            "import pathlib, sys\n"
            "sys.stdout.buffer.write("
            "pathlib.Path(sys.argv[1]).read_bytes())\n"
        )
        source = KovanSource(
            [sys.executable, "-c", program, str(fixture_path)],
            None,
        )

        self.assertEqual(source("inbox"), snapshot)

    def test_home_without_groups_file_is_refused_before_execution(self) -> None:
        source = KovanSource(
            [str(self.directory / "nonexistent-executable")],
            None,
        )

        with self.assertRaises(ValueError):
            source("home")

    def test_unknown_view_is_refused_before_execution(self) -> None:
        source = KovanSource(
            [str(self.directory / "nonexistent-executable")],
            None,
        )

        with self.assertRaises(ValueError):
            source("unknown")

    def test_nonzero_exit_status_is_not_ignored(self) -> None:
        import subprocess

        source = self._python_source(
            "import sys\n"
            "print('[]')\n"
            "sys.exit(7)\n"
        )

        with self.assertRaises(subprocess.CalledProcessError) as raised:
            source("sidebar")

        self.assertEqual(raised.exception.returncode, 7)

    def test_invalid_json_is_not_accepted(self) -> None:
        source = self._python_source("print('not valid JSON')")

        with self.assertRaises(json.JSONDecodeError):
            source("board")

    def test_subprocess_has_five_second_timeout(self) -> None:
        import subprocess

        source = self._python_source(
            "import time\n"
            "time.sleep(30)\n"
            "print('[]')\n"
        )

        with self.assertRaises(subprocess.TimeoutExpired) as raised:
            source("flow")

        self.assertEqual(raised.exception.timeout, 5)


if __name__ == "__main__":
    unittest.main()
