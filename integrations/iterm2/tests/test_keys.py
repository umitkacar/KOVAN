"""Native HTML controls on real KOVAN captures. Unsupported keys remain explicit skips."""

import json
import re
import unittest
from pathlib import Path
from urllib.parse import urlencode

from kovan_iterm2 import core_link as cl
from kovan_iterm2.server import _render


def fixture(name):
    return json.loads((Path(__file__).parent / "fixtures/navigation" / (name + ".json")).read_text())


def page(view, preview_data=None, **query):
    if view == "flow":
        data = {"report": fixture("status")}
        if query.get("thread"):
            data["thread"] = fixture(query["thread"])
    else:
        data = fixture({"home": "home", "review": "review"}.get(view, "list"))
    if preview_data is not None:         # a real `kovan -t studio preview %0 --json` capture
        data = {"home": data, "preview": preview_data}
    return _render(view, data, "/token/focus", urlencode(query))


class NativeKeys(unittest.TestCase):
    def panes(self, view, **query):
        return re.findall(r'name="pane" value="(%[0-9]+)"', page(view, **query))

    def check_move(self, view):
        body = page(view, at=1)
        self.assertRegex(body, r'accesskey="k" href="\?[^"]*at=0#row-0"')
        self.assertRegex(body, r'accesskey="j" href="\?[^"]*at=2#row-2"')
        self.assertIn('id="row-1"', body)
        self.assertNotIn("<script", body)
        self.assertIn("Content-Security-Policy", body)

    def check_page(self, view):
        last = {"home": 8, "sidebar": 8, "flow": 3}[view]
        self.assertIn(f'at={last}#row-{last}">Next page', page(view))
        self.assertIn('at=0#row-0">Previous page', page(view, at=last))

    def check_ends(self, view):
        last = {"home": 12, "sidebar": 11, "flow": 3}[view]
        self.assertIn('at=0#row-0">First', page(view, at=1))
        self.assertIn(f'at={last}#row-{last}">Last', page(view, at=1))

    def test_home_j_k_mouse_wheel_l26(self):
        self.check_move("home")

    def test_home_pgup_pgdn_l27(self):
        self.check_page("home")

    def test_home_home_end_l28(self):
        self.check_ends("home")

    def test_home_enter_o_click_a_pane_l29(self):
        self.skipTest("Focus POST is available. Switching between shared monitor and interactive attach needs native routing.")

    def test_home_p_l30(self):
        # p toggles a read-only preview of the selected pane (KOVAN `preview --json`, J3).
        listing = page("home")
        self.assertRegex(listing, r'accesskey="p" href="\?[^"]*preview=1[^"]*#row-0"')
        shown = page("home", fixture("preview-studio-0"), preview="1")
        self.assertIn('<section class="preview" data-pane="%0">', shown)
        self.assertIn("Done: 3 files &lt;ok&gt; &amp; ready", shown)          # escaped, never markup
        self.assertNotIn("<script", shown)

    def test_home_item_l31(self):
        for query,expected in [("studio",12), ("Writing",12), ("guide",1), ("archive",1),
                                       ("%2",1), ("shell",10), ("claude",1), ("idle",1), ("missing",0)]:
            self.assertEqual(len(self.panes("home", q=query)), expected, query)
        self.assertIn('accesskey="/"', page("home"))
        self.assertIn('accesskey="o"', page("home", q="guide"))
        self.assertEqual(self.panes("sidebar", q="blocked"), ["%1"])
        self.assertEqual(self.panes("sidebar", q="%3"), ["%3"])

    def test_home_n_l32(self):
        self.assertEqual(self.panes("home", attention="1"), ["%1", "%2"])
        self.assertIn('accesskey="n" href="?attention=1"', page("home"))
        self.assertIn('accesskey="n" href="?"', page("home", attention=1))

    def test_home_0_l33(self):
        self.assertIn('accesskey="0"', page("home", workspace="1"))
        self.assertIn('accesskey="0" href="?"', page("home", workspace="1"))
        self.assertEqual(len(self.panes("home", workspace="0")), 13)

    def test_home_1_9_l34(self):
        self.assertEqual(len(self.panes("home", workspace="1")), 12)
        self.assertEqual(self.panes("home", workspace="2"), ["%4"])
        self.assertIn('accesskey="2"', page("home"))
        self.assertFalse(self.panes("home", workspace="9"))

    def test_home_esc_l35(self):
        self.skipTest("Clear or Back link available. HTML accesskey cannot bind Escape.")

    def test_home_r_l36(self):
        self.skipTest("Manual refresh link works. Timed reload would discard unfinished input and selection.")

    def test_home_w_l37(self):
        self.skipTest("Starting or resuming a shell is outside the focus-only POST contract.")

    def test_home_d_l38(self):
        self.skipTest("Starting a demo is not a view action. A shared demo socket cannot be used.")

    def test_home_s_l39(self):
        self.skipTest("An SSH destination needs a native launcher. No shell or SSH action on this server.")

    def test_home_item_l40(self):
        self.skipTest("Terminal font controls belong to the host application, not an HTML view.")

    def test_home_item_l41(self):
        self.skipTest("Native help disclosure available. No script-free any-key dismissal.")

    def test_home_q_l42(self):
        self.skipTest("Native Toolbelt lifecycle has no HTML close operation.")

    def test_home_enter_o_click_open_l54(self):
        # [ Open ] submits the previewed pane's own row form: the same native focus POST as Enter in the list.
        shown = page("home", fixture("preview-studio-0"), preview="1")
        self.assertIn('<button type="submit" form="pane-0">[ Open ]</button>', shown)
        self.assertRegex(shown, r'<form id="pane-0" [^>]*><input type="hidden" name="pane" value="%0">')
        self.assertRegex(shown, r'<button id="row-0" accesskey="o"')

    def test_home_p_esc_l55(self):
        # p closes the preview (Esc cannot be bound by an HTML view; p is KOVAN's other key for it).
        shown = page("home", fixture("preview-studio-0"), preview="1", q="studio")
        close = re.search(r'<a accesskey="p" href="([^"]*)">Close preview</a>', shown)
        self.assertIsNotNone(close)
        self.assertNotIn("preview=1", close.group(1))
        self.assertIn("q=studio", close.group(1))                           # the rest of the view state stays

    def test_home_preview_refuses_an_unknown_contract_version(self):
        # Same gap the Review view had: `"version": true` passed because True == 1 in Python.
        for version in (2, None, "1", True):
            data = dict(fixture("preview-studio-0"), version=version)
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, "preview.version"):
                page("home", data, preview="1")

    def test_home_pgup_pgdn_l56(self):
        # Moving while previewing keeps the preview open on the next selection (j/k and the page links).
        shown = page("home", fixture("preview-studio-0"), preview="1")
        self.assertRegex(shown, r'accesskey="j" href="\?[^"]*preview=1[^"]*at=1#row-1"')
        self.assertRegex(shown, r'<a href="\?[^"]*preview=1[^"]*at=[0-9]+#row-[0-9]+">Next page</a>')

    def test_home_item_l64(self):
        # Search, then move among the matches: j/k (HTML cannot bind the arrows) keep the query and step the selection
        # inside the filtered list only.
        body = page("home", q="studio", at=1)
        self.assertRegex(body, r'accesskey="k" href="\?q=studio&amp;at=0#row-0"')
        self.assertRegex(body, r'accesskey="j" href="\?q=studio&amp;at=2#row-2"')
        matches = re.findall(r'name="pane" value="(%[0-9]+)"', body)
        self.assertEqual(len(matches), 12)                                       # the 12 studio panes only
        last = page("home", q="guide", at=5)                                     # one match: j cannot leave it
        self.assertRegex(last, r'accesskey="j" href="\?q=guide&amp;at=0#row-0"')

    def test_home_enter_l65(self):
        # Enter in the search box applies the search (a plain GET form); the selected match opens with o (its row's
        # focus form), the same native focus request as Enter on a row.
        body = page("home")
        form = re.search(r'<form method="get">(.*?)</form>', body, re.DOTALL).group(1)
        self.assertIn('type="search"', form)
        self.assertIn('name="q"', form)
        match = page("home", q="guide")
        self.assertRegex(match, r'<form id="pane-0" [^>]*method="post"[^>]*><input type="hidden" name="pane" '
                                r'value="%[0-9]+"><button id="row-0" accesskey="o"')

    def test_home_printable_characters_l62(self):
        self.assertIn('type="search"', page("home"))
        self.assertIn('value="İzmir &amp; &lt;x&gt;"', page("home", q="İzmir & <x>"))

    def test_home_backspace_l63(self):
        body = page("home", q="notes")
        self.assertIn('type="search"', body)
        self.assertNotIn("readonly", body)
        self.assertIn('value="notes"', body)

    def test_home_enter_l64(self):
        body = page("home", q="notes")
        self.assertIn('method="get"', body)
        self.assertIn('name="q"', body)
        self.assertEqual(self.panes("home", q="notes"), ["%3"])

    def test_home_esc_l65(self):
        self.skipTest("Clear or Back link available. HTML accesskey cannot bind Escape.")

    def test_sidebar_j_k_mouse_wheel_l73(self):
        self.check_move("sidebar")

    def test_sidebar_pgup_pgdn_l74(self):
        self.check_page("sidebar")

    def test_sidebar_home_end_l75(self):
        self.check_ends("sidebar")

    def test_sidebar_click_a_window_name_at_the_top_l77(self):
        body = page("sidebar")
        self.assertIn('form="pane-1"', body)
        self.assertIn('id="pane-1"', body)
        self.assertIn('method="post" action="/token/focus"', body)
        self.assertIn('>1 inbox</button>', body)

    def test_sidebar_tab_l78(self):
        self.skipTest("Tab traverses browser controls. HTML cannot restore the previous terminal.")

    def test_sidebar_item_l79(self):
        self.skipTest("Search and focus links work. Native Escape cannot clear a query or focus a match.")

    def test_sidebar_n_l80(self):
        self.skipTest("Sidebar unread flags are absent from list JSON. State-only attention is a subset.")

    def test_sidebar_a_l81(self):
        self.skipTest("Sidebar unread flags are absent from list JSON. State-only attention is a subset.")

    def test_sidebar_r_l82(self):
        self.assertIn('accesskey="r"', page("sidebar", q="notes"))
        self.assertIn('accesskey="?"', page("sidebar"))
        self.assertNotIn('onclick=', page("sidebar", q='"><script>'))
        self.assertIn('q=notes', page("sidebar", q="notes"))

    def test_sidebar_item_l83(self):
        self.skipTest("Terminal font controls belong to the host application, not an HTML view.")

    def test_sidebar_item_l84(self):
        self.skipTest("Native help disclosure available. No script-free any-key dismissal.")

    def test_sidebar_esc_l85(self):
        self.skipTest("HTML cannot dispatch a staged Escape through search, filter and Toolbelt close.")

    def test_sidebar_q_l86(self):
        self.skipTest("Native Toolbelt lifecycle has no HTML close operation.")

    def test_desk_rail_f9_l96(self):
        self.skipTest("No native HTML binding for global function keys or cross-view keyboard focus.")

    def test_desk_rail_f10_l97(self):
        self.skipTest("No native HTML binding for global function keys or cross-view keyboard focus.")

    def test_desk_rail_j_k_mouse_wheel_l98(self):
        self.assertIn('href="?rail=1"', page("home"))
        self.assertIn('accesskey="j" href="?rail=1&amp;at=2#row-2"', page("home", rail=1, at=1))
        self.assertIn('accesskey="k" href="?rail=1&amp;at=0#row-0"', page("home", rail=1, at=1))

    def test_desk_rail_pgup_pgdn_l99(self):
        self.assertIn("at=4#row-4", page("home", rail=1))
        self.assertIn("at=2#row-2", page("home", rail=1, at=6))

    def test_desk_rail_home_end_l100(self):
        self.assertIn("at=0#row-0", page("home", rail=1))
        self.assertIn("at=12#row-12", page("home", rail=1))

    def test_desk_rail_enter_click_a_row_l101(self):
        self.skipTest("No native desk mode flag to distinguish interactive focus from monitor search.")

    def test_desk_rail_item_l102(self):
        self.skipTest("Rail filters by group, label and state. HTML cannot bind Escape to clear the query.")

    def test_desk_rail_backspace_l103(self):
        body = page("home", rail=1, q="notes")
        self.assertIn('type="search"', body)
        self.assertIn('name="rail" value="1"', body)
        self.assertEqual(self.panes("home", rail=1, q="notes"), ["%3"])

    def test_desk_rail_esc_l104(self):
        self.skipTest("Clear or Back link available. HTML accesskey cannot bind Escape.")

    def test_desk_rail_r_l105(self):
        self.skipTest("Manual refresh works. Timed reload would discard the current search and position.")

    def test_desk_rail_q_l107(self):
        self.assertIn('accesskey="q" href="?">Home', page("home", rail=1))
        self.assertNotIn('accesskey="q"', page("home"))

    def test_task_board_h_l_l115(self):
        body = page("board", lane="doing")
        self.assertIn('accesskey="h" href="?lane=todo', body)
        self.assertIn('accesskey="l" href="?lane=review', body)

    def test_task_board_j_k_l116(self):
        self.check_move("board")

    def test_task_board_1_2_3_4_l117(self):
        self.skipTest("Lane changes require a task mutation. POST is reserved for focus.")

    def test_task_board_0_l118(self):
        self.skipTest("Lane changes require a task mutation. POST is reserved for focus.")

    def test_task_board_enter_l119(self):
        self.skipTest("Native Enter submits focus, but HTML cannot close the board.")

    def test_task_board_r_l120(self):
        self.assertIn('accesskey="r"', page("board"))

    def test_task_board_q_esc_l121(self):
        self.skipTest("Native Toolbelt lifecycle has no HTML close operation.")

    def test_flow_desk_tab_l131(self):
        body = page("flow")
        self.assertLess(body.index('href="#workers"'), body.index('href="#tasks"'))
        self.assertIn('id="workers"', body)
        self.assertIn('id="tasks"', body)

    def test_flow_desk_j_k_l132(self):
        self.check_move("flow")

    def test_flow_desk_pgup_pgdn_l133(self):
        self.check_page("flow")

    def test_flow_desk_home_end_l134(self):
        self.check_ends("flow")

    def test_flow_desk_enter_l135(self):
        self.assertRegex(page("flow"), r'<a id="row-0" href="\?thread=guide">guide</a>')
        self.assertIn("Which section?", page("flow", thread="guide"))
        self.assertIn("Unread 4", page("flow", thread="guide"))

    def test_flow_desk_esc_l136(self):
        self.skipTest("Clear or Back link available. HTML accesskey cannot bind Escape.")

    def test_flow_desk_r_l137(self):
        self.assertIn('accesskey="r" href="?thread=guide"', page("flow", thread="guide"))

    def test_flow_desk_q_l138(self):
        self.skipTest("Native Toolbelt lifecycle has no HTML close operation.")

    def test_review_viewer_j_k_l146(self):
        # j/k: one line; the link anchors the selected line (guide.md, file 1 of the real capture).
        body = page("review", file="1", at="3")
        self.assertRegex(body, r'accesskey="k" href="\?file=1&amp;at=2#line-2"')
        self.assertRegex(body, r'accesskey="j" href="\?file=1&amp;at=4#line-4"')
        self.assertIn('<span id="line-3" class="diff context" aria-current="true">', body)

    def test_review_viewer_pgup_pgdn_l147(self):
        body = page("review", file="1", at="0")
        self.assertRegex(body, r'<a href="\?file=1&amp;at=7#line-7">Next page</a>')      # clamped to the last line
        self.assertRegex(body, r'<a href="\?file=1&amp;at=0#line-0">Previous page</a>')

    def test_review_viewer_h_l_l148(self):
        self.skipTest("Horizontal pan is the web view's own scroll of the <pre>; a script-free view cannot bind h/l.")

    def test_review_viewer_n_p_l149(self):
        body = page("review", file="1")
        self.assertRegex(body, r'accesskey="n" href="\?file=2"')
        self.assertRegex(body, r'accesskey="p" href="\?file=0"')
        self.assertIn('<h2 data-file="1">guide.md (modified)</h2>', body)
        self.assertIn("+Step 2 &lt;done&gt; &amp; checked", body)          # escaped, with its marker
        last = page("review", file="2")                                   # on the last file n stays there
        self.assertRegex(last, r'accesskey="n" href="\?file=2"')
        self.assertRegex(page("review", file="0"), r'accesskey="p" href="\?file=0"')

    def test_review_viewer_g_home_l150(self):
        self.assertRegex(page("review", file="1", at="5"), r'accesskey="g" href="\?file=1&amp;at=0#line-0"')

    def test_review_viewer_g_end_l151(self):
        # G·End: the Last line link (an HTML access key is case-insensitive, so G cannot differ from g).
        self.assertRegex(page("review", file="1", at="0"), r'<a href="\?file=1&amp;at=7#line-7">Last line</a>')

    def test_review_viewer_item_l152(self):
        body = page("review")
        self.assertRegex(body, r'<details><summary accesskey="\?">Keys</summary>')
        self.assertNotIn("<script", body)

    def test_review_heading_escapes_the_path(self):
        # A file name can hold markup; the heading and the file list show it as text.
        from kovan_iterm2 import views
        document = fixture("review")
        document["files"][0]["path"] = "<b>x</b>&y.md"
        body = views.render_review(document, {"file": "0"})
        self.assertIn('<h2 data-file="0">&lt;b&gt;x&lt;/b&gt;&amp;y.md (deleted)</h2>', body)
        self.assertNotIn("<b>x</b>", body)

    def test_review_refuses_an_unknown_contract_version(self):
        from kovan_iterm2 import views
        for version in (2, None, "1", True):
            document = dict(fixture("review"), version=version)
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, "review.version"):
                views.render_review(document, {})

    def test_review_viewer_q_esc_l153(self):
        # q closes the Toolbelt with the native close action (Esc cannot be bound by an HTML view).
        from kovan_iterm2.server import _render
        for document in (fixture("review"), dict(fixture("review"), files=[])):
            with self.subTest(files=len(document["files"])):
                body = _render("review", document, "/token/focus", "", "/token/native")
                self.assertRegex(body, r'<form id="native-close" method="post" action="/token/native/close">'
                                       r'<button type="submit" accesskey="q">')
                self.assertIn('action="/token/native/back"', body)
        self.assertNotIn("native-close", _render("review", fixture("review"), "/token/focus", ""))

    def test_demo_examples_enter_l161(self):
        self.skipTest("Demo lifecycle and focus belong to the native terminal, outside script-free views.")

    def test_demo_examples_tab_l162(self):
        self.skipTest("Demo lifecycle and focus belong to the native terminal, outside script-free views.")

    def test_demo_examples_q_l163(self):
        self.skipTest("Demo lifecycle and focus belong to the native terminal, outside script-free views.")

    # Managed-session prefix chords: under tmux -CC they reach the program, so `kovan-iterm2 keys` sends them through
    # this client's iTerm2 gateway (ManagedSessionKeys below; seen live on 2026-12-20).
    def test_managed_session_ctrl_b_d_l171(self):
        from kovan_iterm2 import tmux_keys
        self.assertEqual(tmux_keys.command("detach"), "detach-client")

    def test_managed_session_ctrl_b_c_l172(self):
        from kovan_iterm2 import tmux_keys
        self.assertEqual(tmux_keys.command("new-tab"), "new-window")

    def test_managed_session_ctrl_b_z_l173(self):
        from kovan_iterm2 import tmux_keys
        self.assertEqual(tmux_keys.command("zoom"), "resize-pane -Z")


class ManagedSessionKeys(unittest.TestCase):
    """PARITY rows 148-150: under tmux -CC Ctrl-b reaches the program, so `kovan-iterm2 keys` sends the fixed tmux
    command through this client's own iTerm2 gateway. Seen live on 2026-12-20 with a private server
    and the real iTerm2 (new-window -> native tab; resize-pane -Z toggles window_zoomed_flag; detach-client ->
    0 clients, panes and pids unchanged). Here: the fixed command set, the refusals, and that nothing else is sendable."""

    def test_the_three_prefix_keys_map_to_fixed_tmux_commands(self):
        from kovan_iterm2 import tmux_keys
        self.assertEqual(tmux_keys.COMMANDS, {"detach": "detach-client", "new-tab": "new-window",
                                              "zoom": "resize-pane -Z"})
        for bad in ("send-keys", "kill-server", "detach; kill-server", "", "Detach"):
            with self.assertRaises(cl.LinkError):
                tmux_keys.command(bad)

    def test_dry_run_prints_the_command_and_sends_nothing(self):
        import subprocess, sys
        here = Path(__file__).resolve().parents[1]
        for action, expected in (("detach", "detach-client"), ("new-tab", "new-window"), ("zoom", "resize-pane -Z")):
            out = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", "keys", action, "--dry-run"],
                                 cwd=here, capture_output=True, text=True, timeout=30)
            self.assertEqual((out.returncode, out.stdout.strip()), (0, expected))
        bad = subprocess.run([sys.executable, "-B", "-m", "kovan_iterm2.cli", "keys", "kill-server"], cwd=here,
                             capture_output=True, text=True, timeout=30)
        self.assertEqual(bad.returncode, 2)


class GatewayIdentity(unittest.TestCase):
    """#227 read: send() reaches exactly the one connection this client owns (owned_connections: marker + running
    process, tested in test_toolbelt). The seam is ITerm2Api; these stand-ins only record what they are sent."""

    class Conn:
        def __init__(self, cid):
            self.connection_id, self.sent = cid, []

        async def async_send_command(self, text):
            self.sent.append(text)

    class Api:
        def __init__(self, owned, conns):
            self._owned, self._conns = owned, conns

        async def owned(self, connection, argv):
            return list(self._owned)

        async def connections(self, connection):
            return list(self._conns)

    def run_send(self, owned, conns, action="detach"):
        import asyncio
        from kovan_iterm2 import tmux_keys
        return asyncio.run(tmux_keys.send(None, ["tmux"], action, api=self.Api(owned, conns)))

    def test_only_the_owned_connection_gets_the_command(self):
        foreign, mine = self.Conn("tmux"), self.Conn("tmux (2)")
        self.assertEqual(self.run_send(["tmux (2)"], [foreign, mine]), "tmux (2)")
        self.assertEqual((foreign.sent, mine.sent), ([], ["detach-client"]), "another -CC client gets nothing")

    def test_zero_or_two_owned_connections_are_refused_and_nothing_is_sent(self):
        a, b = self.Conn("a"), self.Conn("b")
        for owned in ([], ["a", "b"]):
            with self.subTest(owned=owned), self.assertRaises(cl.LinkError):
                self.run_send(owned, [a, b])
        self.assertEqual((a.sent, b.sent), ([], []))

    def test_two_attached_sessions_ask_for_one_by_name(self):
        with self.assertRaisesRegex(cl.LinkError, "-t SESSION"):
            self.run_send(["a", "b"], [self.Conn("a"), self.Conn("b")])

    def test_an_owned_id_that_is_gone_is_refused(self):
        other = self.Conn("other")
        with self.assertRaisesRegex(cl.LinkError, "closed"):
            self.run_send(["gone"], [other])
        self.assertEqual(other.sent, [])
