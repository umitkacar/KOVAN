"""Native iTerm2 actions for the Toolbelt views: close the Toolbelt (KOVAN's q) and give focus back to the terminal
(KOVAN's Tab, which an HTML view cannot bind). The server runs through a real loopback socket; the iTerm2 calls are
recorded behind toolbelt.ITerm2Api, the one narrow seam. A real iTerm2 run is in tests/e2e_native_actions.py."""
from __future__ import annotations

import asyncio
import unittest
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import ProxyHandler, build_opener, urlopen

from kovan_iterm2 import views
from kovan_iterm2.server import ViewServer
from kovan_iterm2.toolbelt import native_action
from tests import test_server as _ts
from tests.test_server import _FIXTURE_NAMES, _fixture

_FOCUS = "/token/focus"
_HISTORY = (Path(__file__).parent / "fixtures" / "views" / "history.json").read_text()
_NATIVE = "/token/native"


class NativeRoutes(unittest.TestCase):
    """The two POST routes, with the same capability and origin rules as /focus."""

    _request = _ts.ViewServerTests._request      # borrowed helpers; the class itself is not collected here
    _post = _ts.ViewServerTests._post

    def setUp(self) -> None:
        self.native_calls: list[str] = []
        self.native_result: bool | Exception = True

        def native(action: str) -> bool:
            self.native_calls.append(action)
            if isinstance(self.native_result, Exception):
                raise self.native_result
            return self.native_result

        snapshots = {name: _fixture(name) for name in _FIXTURE_NAMES}
        self.server = ViewServer(lambda name: snapshots[name], lambda pane: True, native=native, port=0)
        self.addCleanup(self.server.stop)
        self.server.start()
        self.opener = build_opener(ProxyHandler({}), _ts._NoRedirect())
        self.sidebar_url = self.server.url("sidebar")
        parsed = urlsplit(self.sidebar_url)
        self.origin = f"{parsed.scheme}://{parsed.netloc}"
        self.token = parsed.path.split("/")[1]

    def native_post(self, action: str, **kwargs):
        return self._post(body=b"", url=f"{self.origin}/{self.token}/native/{action}",
                          referer=self.sidebar_url, **kwargs)

    def test_close_and_back_run_their_fixed_action_and_return_to_the_view(self) -> None:
        for action in ("close", "back"):
            with self.subTest(action=action):
                status, headers, body = self.native_post(action)
                self.assertEqual(status, 303)
                self.assertEqual(headers.get("Location"), urlsplit(self.sidebar_url).path)
                self.assertEqual(body, b"")
        self.assertEqual(self.native_calls, ["close", "back"])

    def test_unknown_action_is_404_and_runs_nothing(self) -> None:
        for action in ("open", "close/x", "CLOSE", ""):
            with self.subTest(action=action):
                status, _, _ = self.native_post(action)
                self.assertEqual(status, 404)
        self.assertEqual(self.native_calls, [])

    def test_another_origin_is_refused_before_the_action(self) -> None:
        status, _, _ = self.native_post("close", origin="http://127.0.0.1:1")
        self.assertEqual(status, 403)
        self.assertEqual(self.native_calls, [])

    def test_a_wrong_capability_is_404(self) -> None:
        status, _, _ = self._post(body=b"", url=f"{self.origin}/not-the-token/native/close", referer=self.sidebar_url)
        self.assertEqual(status, 404)
        self.assertEqual(self.native_calls, [])

    def test_nothing_to_act_on_is_404_and_a_failure_is_502(self) -> None:
        self.native_result = False
        self.assertEqual(self.native_post("close")[0], 404)
        self.native_result = RuntimeError("iTerm2 went away")
        status, _, body = self.native_post("back")
        self.assertEqual(status, 502)
        self.assertNotIn(b"went away", body)                # no callback error text over HTTP

    def test_views_link_the_native_routes_only_when_the_server_has_them(self) -> None:
        status, _, body = self._request(self.sidebar_url)
        self.assertEqual(status, 200)
        self.assertIn(f'action="/{self.token}/native/close"'.encode(), body)
        self.assertIn(f'action="/{self.token}/native/back"'.encode(), body)


class WithoutNative(unittest.TestCase):
    def test_a_server_without_native_has_no_routes_and_no_controls(self) -> None:
        snapshots = {name: _fixture(name) for name in _FIXTURE_NAMES}
        server = ViewServer(lambda name: snapshots[name], lambda pane: True, port=0)
        self.addCleanup(server.stop)
        server.start()
        with urlopen(server.url("sidebar"), timeout=5) as response:       
            self.assertNotIn(b"/native/", response.read())


class _Forms(HTMLParser):
    def __init__(self, html: str):
        super().__init__()
        self.forms: dict[str, dict] = {}
        self._current = None
        self.scripts = 0
        self.feed(html)

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "script":
            self.scripts += 1
        if tag == "form" and a.get("id", "").startswith("native-"):
            self._current = {"attrs": a, "inputs": [], "buttons": []}
            self.forms[a["id"]] = self._current
        elif tag == "input" and self._current is not None:
            self._current["inputs"].append(a)
        elif tag == "button" and self._current is not None:
            self._current["buttons"].append(a)

    def handle_endtag(self, tag):
        if tag == "form":
            self._current = None


class NativeControls(unittest.TestCase):
    def rendered(self):
        return {
            "sidebar": views.render_sidebar(_fixture("sidebar"), focus_url=_FOCUS, navigation={}, native_url=_NATIVE),
            "board": views.render_board(_fixture("sidebar"), focus_url=_FOCUS, native_url=_NATIVE),
            "home": views.render_home(_fixture("home"), focus_url=_FOCUS, navigation={}, native_url=_NATIVE),
            "flow": views.render_flow(_HISTORY, native_url=_NATIVE),
        }

    def test_every_view_has_back_and_close_as_plain_forms_without_inputs(self) -> None:
        for name, html in self.rendered().items():
            with self.subTest(view=name):
                forms = _Forms(html)
                self.assertEqual(forms.scripts, 0)
                self.assertEqual(forms.forms["native-back"]["attrs"]["action"], _NATIVE + "/back")
                self.assertEqual(forms.forms["native-close"]["attrs"]["action"], _NATIVE + "/close")
                self.assertEqual(forms.forms["native-back"]["attrs"]["method"], "post")
                self.assertEqual(forms.forms["native-close"]["inputs"], [])       # nothing from the page
                self.assertEqual(forms.forms["native-close"]["buttons"][0].get("accesskey"), "q")

    def test_sidebar_q_closes_the_toolbelt_l86(self) -> None:
        # keyboard.md:86, Sidebar **q**: close this sidebar. The Toolbelt is the sidebar of this window.
        forms = _Forms(self.rendered()["sidebar"])
        self.assertEqual(forms.forms["native-close"]["buttons"][0].get("accesskey"), "q")

    def test_desk_rail_keeps_q_for_home(self) -> None:
        html = views.render_home(_fixture("home"), focus_url=_FOCUS, navigation={"rail": "1"}, native_url=_NATIVE)
        forms = _Forms(html)
        self.assertNotIn("accesskey", forms.forms["native-close"]["buttons"][0])

    def test_no_native_url_means_no_controls(self) -> None:
        html = views.render_sidebar(_fixture("sidebar"), focus_url=_FOCUS, navigation={})
        self.assertNotIn("native-", html)

    def test_a_network_path_native_url_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            views.render_board(_fixture("sidebar"), focus_url=_FOCUS, native_url="//evil.example/native")


class _Session:
    def __init__(self):
        self.activations = []

    async def async_activate(self, select_tab=True, order_window_front=True):
        self.activations.append((select_tab, order_window_front))


class _Recorder:
    """Stands in only for the iTerm2 process behind ITerm2Api; native_action's own logic runs for real."""

    def __init__(self, shown=True, session=None):
        self.shown, self.session, self.toggles = shown, session, 0

    async def toolbelt_shown(self, connection):
        return self.shown

    async def toggle_toolbelt(self, connection):
        self.toggles += 1
        self.shown = not self.shown

    async def current_session(self, connection):
        return self.session


class NativeAction(unittest.TestCase):
    def run_action(self, action, api):
        return asyncio.run(native_action(object(), action, api))

    def test_close_hides_a_shown_toolbelt_once(self) -> None:
        api = _Recorder(shown=True)
        self.assertTrue(self.run_action("close", api))
        self.assertEqual((api.toggles, api.shown), (1, False))

    def test_close_never_reopens_a_hidden_toolbelt(self) -> None:
        api = _Recorder(shown=False)
        self.assertFalse(self.run_action("close", api))
        self.assertEqual(api.toggles, 0)

    def test_back_activates_the_current_terminal_session(self) -> None:
        session = _Session()
        self.assertTrue(self.run_action("back", _Recorder(session=session)))
        self.assertEqual(session.activations, [(True, True)])

    def test_back_without_a_terminal_window_is_false(self) -> None:
        self.assertFalse(self.run_action("back", _Recorder(session=None)))

    def test_an_unknown_action_raises(self) -> None:
        with self.assertRaises(ValueError):
            self.run_action("open", _Recorder())
