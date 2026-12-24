# integrations/iterm2/kovan_iterm2/views.py
"""Pure HTML renderers for KOVAN's iTerm2 Toolbelt views.

MEASURED (from the supplied reference files):
- board-head.rs:22-23 defines LANES as ["todo", "doing", "review", "done"]
  and lane colors as [250, 117, 183, 121].
- board-head.rs:35-40 selects the lane using
  ".position(|&lane| lane == self.lane).unwrap_or(0)".
- board-head.rs:42-51 maps states to terminal colors, independently of lanes.
- board-head.rs:53-59 uses "self.task.trim().is_empty()" for title fallback.
- board-head.rs:62-91 replaces "c.is_control() || c.is_whitespace()" with
  spaces and filters specific invisible characters.
- home.json:1 contains flat records with "group", "session", "panes", and
  "unavailable" rather than nested session arrays.
- state-ref.py:130-145 exposes "def parse_list(document: str | bytes)"
  for snapshot validation.

HYPOTHESIS (presentation choices not established by the supplied files):
- The terminal palette uses the standard xterm-256 RGB mapping.
- Inbox pane items expose a pane ID and state, with optional descriptive
  fields. Only a handoff item is present in the supplied inbox fixture.
- The CSS approximates the terminal presentation within a Toolbelt web view.

"""

from __future__ import annotations

import json
import re
from collections.abc import Iterable
from dataclasses import asdict
from datetime import UTC, datetime, timedelta
from html import escape
from typing import Any
from urllib.parse import urlencode

from .badges import SHELL, style_of
from .plain import INVISIBLE
from .state import Pane, display_state, parse_list

__all__ = [
    "render_board",
    "render_flow",
    "render_home",
    "render_inbox",
    "render_sidebar",
]


_LANES = ("todo", "doing", "review", "done")
_ATTENTION = frozenset({"blocked", "down", "done"})

# Standard xterm-256 palette values from board-head.rs:15-23, 42-51.
_LANE_COLORS = {
    "todo": "#bcbcbc",     # 250
    "doing": "#87d7ff",    # 117
    "review": "#d7afff",   # 183
    "done": "#87ffaf",     # 121
}

_STATE_COLORS = {
    "blocked": "#ffaf5f",  # 215
    "working": "#87d7ff",  # 117
    "idle": "#87ffaf",     # 121
    "done": "#d7afff",     # 183
    "down": "#ff8787",     # 210
    "unknown": "#b2b2b2",  # 249
}

_CSP = (
    '<meta http-equiv="Content-Security-Policy" '
    'content="default-src \'none\'; style-src \'unsafe-inline\'; '
    'form-action \'self\'">'
)

# Rust char::is_control() covers the Unicode Cc category. Its whitespace
# predicate covers Unicode White_Space. Python's additional C0 whitespace
# characters are already included in the control ranges.
_CONTROL_OR_SPACE = re.compile(r"[\x00-\x1f\x7f-\x9f\s]")

_INVISIBLE = INVISIBLE  # one set for views and native text (plain.py)

_CSS = """
:root {
    color-scheme: dark;
    --night: #121212;
    --slate: #262626;
    --navy: #00005f;
    --ink: #eeeeee;
    --muted: #b2b2b2;
    --gold: #ffd75f;
    --coral: #ff8787;
}
* {
    box-sizing: border-box;
}
nav { margin-bottom: 12px; line-height: 2; }
nav form { margin: 4px 0; }
input[type="search"] { width: 100%; font: inherit; }
a { color: #87d7ff; }
:target { outline: 2px solid var(--gold); }
pre { white-space: pre-wrap; overflow-wrap: anywhere; }
body {
    margin: 0;
    padding: 12px;
    background: var(--night);
    color: var(--ink);
    font: 13px/1.5 ui-monospace, "SFMono-Regular", Menlo, monospace;
    overflow-wrap: anywhere;
}
h1, h2, h3, p {
    margin: 0;
}
h1 {
    margin-bottom: 14px;
    color: var(--gold);
    font-size: 14px;
    letter-spacing: .06em;
}
h2 {
    margin: 12px 0 8px;
    color: var(--gold);
    font-size: 13px;
}
h3 {
    margin: 8px 0 5px;
    color: var(--ink);
    font-size: 13px;
}
form {
    margin: 0 0 5px;
}
button {
    display: block;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-left: 3px solid var(--state, var(--muted));
    border-radius: 3px;
    background: var(--slate);
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
    overflow-wrap: anywhere;
}
button:hover, button:focus-visible {
    background: var(--navy);
}
button:focus-visible {
    outline: 2px solid var(--gold);
    outline-offset: 1px;
}
.row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
}
.title {
    min-width: 0;
    font-weight: 600;
    white-space: pre-wrap;
}
.badge {
    color: var(--state, var(--muted));
    white-space: nowrap;
}
.meta, .empty, .counts {
    color: var(--muted);
}
.meta {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    white-space: pre-wrap;
}
.empty {
    padding: 8px 0;
}
.board {
    display: grid;
    grid-template-columns: repeat(4, minmax(9rem, 1fr));
    gap: 10px;
    overflow-x: auto;
    padding-bottom: 6px;
}
.lane {
    min-width: 0;
}
.lane h2 {
    margin-top: 0;
    padding-bottom: 5px;
    border-bottom: 1px solid currentColor;
    color: var(--lane);
}
.card .title {
    display: block;
    margin-top: 4px;
}
.record {
    margin: 0 0 7px;
    padding: 8px 10px;
    border-left: 3px solid var(--state, var(--muted));
    border-radius: 3px;
    background: var(--slate);
}
.counts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    margin-bottom: 12px;
}
.warning {
    margin-bottom: 12px;
    padding: 8px 10px;
    border: 1px solid var(--coral);
    color: var(--coral);
}
.warning ul {
    margin: 5px 0 0;
    padding-left: 20px;
}
.stale {
    color: var(--amber, #ffcb6b);
}
.unavailable {
    color: var(--coral);
}
.session {
    margin-bottom: 12px;
}
"""


def _clean(text: str) -> str:
    """Match the character transformation in board-head.rs clean()."""
    return _INVISIBLE.sub("", _CONTROL_OR_SPACE.sub(" ", text))


def _html(value: str | int) -> str:
    """Clean display text before escaping it for an HTML context."""
    return escape(_clean(str(value)), quote=True)


def _document(title: str, body: str) -> str:
    """Build a complete document from already escaped body fragments."""
    heading = _html(title)
    return (
        "<!doctype html>\n"
        '<html lang="en">\n'
        "<head>\n"
        '<meta charset="utf-8">\n'
        f"{_CSP}\n"
        '<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        f"<title>KOVAN / {heading}</title>\n"
        f"<style>{_CSS}</style>\n"
        "</head>\n"
        "<body>\n"
        f"<header><h1>KOVAN &nbsp; / &nbsp; {heading}</h1></header>\n"
        f"<main>{body}</main>\n"
        "</body>\n"
        "</html>\n"
    )


def render_message(text: str, href: str, label: str) -> str:
    """A page for what did not work, with one way on. `href` is a query or a local absolute path of this server."""
    target = _html(href) if href.startswith("?") else _focus_action(href)
    return _document("NOT NOW", f'<p>{_html(text)}</p><nav aria-label="Navigation"><a accesskey="r" href="{target}">'
                                f'{_html(label)}</a></nav>')


def _refresh() -> str:
    """No page reloads by itself, so every page has this link (docs/iterm2.md, "Keys that work differently here")."""
    return f'<nav aria-label="Navigation">{_link("Refresh", "r", {})}</nav>'


def _native_controls(native_url: str | None, *, close_key: str = "q") -> str:
    """Two native iTerm2 actions as plain POST forms: return keyboard focus to the terminal (KOVAN's Tab, which an
    HTML view cannot bind) and close the Toolbelt (KOVAN's q). No inputs: the server runs a fixed action."""
    if native_url is None:
        return ""
    action = _focus_action(native_url)
    shortcut = f' accesskey="{close_key}"' if close_key else ""
    return (
        '<nav class="native">'
        f'<form id="native-back" method="post" action="{action}/back">'
        '<button type="submit">Back to the terminal</button></form>'
        f'<form id="native-close" method="post" action="{action}/close">'
        f'<button type="submit"{shortcut}>Close the Toolbelt{" (" + close_key + ")" if close_key else ""}</button></form>'
        "</nav>"
    )


def _stale(value: Any, where: str) -> str:
    if type(value) is not int or value < 0:
        raise ValueError(f"{where}.stale_ms: expected a non-negative integer")
    try:
        when = datetime.fromtimestamp(value / 1000, UTC).strftime("%H:%M:%SZ")
    except (OverflowError, OSError, ValueError):
        when = f"t={value}"
    return f'<p class="stale">STALE · last read {when} · this session did not answer in time</p>'


def _empty(message: str) -> str:
    return f'<p class="empty">{_html(message)}</p>'


def _focus_action(focus_url: str) -> str:
    """Accept local absolute paths, never network-path references."""
    if not isinstance(focus_url, str) or not focus_url.startswith("/"):
        raise ValueError("focus_url must be a string starting with '/'")

    # Browsers can interpret double slashes or backslashes as an authority.
    # Reject controls rather than allowing URL normalization to change it.
    if (
        focus_url.startswith("//")
        or "\\" in focus_url
        or re.search(r"[\x00-\x1f\x7f-\x9f]", focus_url)
    ):
        raise ValueError("focus_url must be a local absolute path")

    return escape(focus_url, quote=True)


def _decode(value: Any, where: str) -> Any:
    """Accept an already decoded value or a complete JSON document."""
    if not isinstance(value, (str, bytes)):
        return value

    try:
        return json.loads(value)
    except (ValueError, TypeError, RecursionError) as exc:
        raise ValueError(f"{where}: invalid JSON: {exc}") from exc


def _array(value: Any, where: str) -> list[Any]:
    if not isinstance(value, list):
        raise ValueError(f"{where}: expected a JSON array")  # noqa: TRY004 - public renderer contract uses ValueError
    return value


def _object(value: Any, where: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ValueError(f"{where}: expected a JSON object")  # noqa: TRY004 - public renderer contract uses ValueError
    return value


def _field(
    row: dict[str, Any],
    key: str,
    expected: type,
    where: str,
) -> Any:
    if key not in row:
        raise ValueError(f"{where}: missing {key}")

    value = row[key]
    if type(value) is not expected:
        raise ValueError(f"{where}.{key}: expected {expected.__name__}")

    return value


def _text(row: dict[str, Any], key: str, where: str) -> str:
    return _field(row, key, str, where)


def _optional_text(
    row: dict[str, Any],
    key: str,
    where: str,
    default: str = "",
) -> str:
    if key not in row:
        return default
    return _text(row, key, where)


def _number(row: dict[str, Any], key: str, where: str) -> int:
    value = _field(row, key, int, where)
    if value < 0:
        raise ValueError(f"{where}.{key}: expected a non-negative integer")
    return value


def _panes(value: Any, where: str = "panes") -> tuple[Pane, ...]:
    """Delegate all pane schema, state, and ID validation to state.py."""
    if isinstance(value, (str, bytes)):
        return parse_list(value)

    if not isinstance(value, (list, tuple)):
        raise ValueError(f"{where}: expected a pane array")  # noqa: TRY004 - public renderer contract uses ValueError

    # Allow callers to pass the tuple returned by state.parse_list directly.
    rows = [asdict(row) if isinstance(row, Pane) else row for row in value]

    try:
        document = json.dumps(rows, allow_nan=False)
    except (TypeError, ValueError, RecursionError) as exc:
        raise ValueError(f"{where}: invalid pane data: {exc}") from exc

    try:
        return parse_list(document)
    except ValueError as exc:
        raise ValueError(f"{where}: {exc}") from exc


def _title(pane: Pane) -> str:
    return pane.task if pane.task.strip() else pane.name


def _state_color(state: str) -> str:
    return _STATE_COLORS.get(state, _STATE_COLORS["unknown"])


def _link(label: str, key: str, params: dict[str, str], fragment: str = "") -> str:
    url = "?" + urlencode(params) + fragment
    shortcut = f' accesskey="{key}"' if key else ""
    return f'<a{shortcut} href="{_html(url)}">{_html(label)}</a>'


def _position(query: dict[str, str], count: int) -> int:
    raw = query.get("at", "")
    index = int(raw) if re.fullmatch(r"[0-9]{1,9}", raw) else 0
    return min(index, max(0, count - 1))


def _navigation(query: dict[str, str], count: int, *, search=False, groups=(), attention_rows=()) -> str:
    # Preserve only recognized fields. Movement is a GET, never an implicit focus.
    links = [_link("Refresh", "r", query)]
    rail = query.get("rail") == "1" and bool(groups)
    if search:
        filters = {k: v for k, v in query.items() if k in ("workspace", "attention", "rail")}
        keep = "".join(f'<input type="hidden" name="{k}" value="{_html(v)}">' for k, v in filters.items())
        links.append(f'<form method="get">{keep}<input type="search" accesskey="/" '
                     f'name="q" aria-label="Search" value="{_html(query.get("q", ""))}"></form>')
        toggle = {k: v for k, v in query.items() if k not in ("attention", "at")}
        if query.get("attention") != "1":
            toggle["attention"] = "1"
        links.extend([_link("All states" if "attention" not in toggle else "Needs You", "n", toggle),
                      _link("Clear", "", {}), ('<details><summary accesskey="?">Help</summary>'
                      'Use browser access keys: / search, n attention, a next attention, j/k move, r refresh. '
                      'Tab to a pane and press Enter to focus it.</details>')])
        if groups:
            links.append(_link("Home" if rail else "Desk rail", "q" if rail else "", {} if rail else {"rail": "1"}))
            other = {k: v for k, v in query.items() if k in ("attention", "q", "rail")}
            links.append(_link("All workspaces", "0", other))
            for i, group in enumerate(groups, 1):
                links.append(_link(group, str(i) if i <= 9 else "", dict(other, workspace=str(i))))
    if count:
        pos = _position(query, count)
        step = 4 if rail else 8
        for label, key, target in (
            ("First", "", 0), ("Previous page", "", pos - step), ("Previous", "k", pos - 1),
            ("Next", "j", pos + 1), ("Next page", "", pos + step), ("Last", "", count - 1),
        ):
            at = min(count - 1, max(0, target))
            links.append(_link(label, key, dict(query, at=str(at)), f"#row-{at}"))
        if attention_rows:                        # sidebar 'a': the next row that needs you, wrapping to the first
            at = next((i for i in attention_rows if i > pos), attention_rows[0])
            links.append(_link("Next attention", "a", dict(query, at=str(at)), f"#row-{at}"))
    return '<nav aria-label="Navigation">' + " · ".join(links) + "</nav>"


def needs_you(pane: Pane) -> bool:
    """KOVAN's sidebar attention: the pane's own flag from list --json (alert or unread, KOVAN J2) when KOVAN sends
    it; an older KOVAN without the field falls back to the states that always need you."""
    return pane.attention if pane.attention is not None else pane.state in _ATTENTION


def _matches(pane: Pane, query: dict[str, str], *context: str) -> bool:
    if query.get("attention") == "1" and not needs_you(pane):
        return False
    needle = _clean(query.get("q", "")).casefold()
    fields = (pane.id, pane.name, pane.window, pane.task, pane.state, pane.agent or "shell", *context)
    return not needle or any(needle in _clean(value).casefold() for value in fields)


def _focus_form(pane: Pane, action: str, *, card: bool = False,
                index: int = 0, selected: bool = False) -> str:
    """Render one native POST focus control without JavaScript."""
    pane_id = _html(pane.id)
    title = _html(_title(pane))
    window = _html(pane.window)
    color = _html(_state_color(pane.state))

    if card:
        content = (
            '<span class="row">'
            f'<span class="pane-id">{pane_id}</span>'
            f'<span class="badge">[{_html("shell" if style_of(pane) is SHELL else display_state(pane.state))}]</span>'
            "</span>"
            f'<span class="title">{title}</span>'
            f'<span class="meta">· {window} / {_html(pane.name)}</span>'
        )
        form_class = "card"
    else:
        content = (
            '<span class="row">'
            f'<span class="title">{title}</span>'
            f'<span class="badge">{_html(style_of(pane).badge)}</span>'
            "</span>"
            f'<span class="meta">{window}</span>'
        )
        form_class = "pane"

    shortcut = ' accesskey="o"' if selected else ""
    return (
        f'<form id="pane-{index}" class="{form_class}" method="post" action="{action}">'
        f'<input type="hidden" name="pane" value="{pane_id}">'
        f'<button id="row-{index}"{shortcut} type="submit" style="--state: {color}">'
        f"{content}"
        "</button>"
        "</form>"
    )


def next_attention(panes: Any) -> str | None:
    """The pane `kovan next` focuses (docs/cli.md, `next`): the next pane after the active one that is blocked,
    else the next one that is done, in list order and wrapping around; None when no other pane needs attention."""
    snapshot = list(_panes(panes))
    start = next((index for index, pane in enumerate(snapshot) if pane.active), -1)
    ring = snapshot[start + 1:] + snapshot[:start + 1]
    for wanted in ("blocked", "done"):
        found = next((pane.id for pane in ring if pane.state == wanted and not pane.active), None)
        if found is not None:
            return found
    return None


def render_sidebar(
    panes: Any,
    *,
    focus_url: str,
    attention_only: bool = False,
    query: str = "",
    navigation: dict[str, str] | None = None,
    native_url: str | None = None,
    unsaved: Iterable[tuple[str, str]] = (),
) -> str:
    """Render filtered panes in snapshot order. `unsaved`: sessions whose layout is not saved, and why."""
    action = _focus_action(focus_url)

    if type(attention_only) is not bool:
        raise ValueError("attention_only must be a boolean")
    if not isinstance(query, str):
        raise ValueError("query must be a string")  # noqa: TRY004 - public renderer contract uses ValueError

    filters = {"q": query, "attention": "1" if attention_only else "0"}
    matches = [pane for pane in _panes(panes) if _matches(pane, filters)]
    rows = []
    buttons = {}
    selected = _position(navigation or {}, len(matches))
    for index, pane in enumerate(matches):
        buttons.setdefault(pane.window, index)
        rows.append(_focus_form(pane, action, index=index, selected=index == selected))

    if not rows:
        message = (
            "No matching panes."
            if attention_only or query
            else "No panes."
        )
        rows.append(_empty(message))

    controls = ""
    if navigation is not None:
        attention_rows = tuple(i for i, pane in enumerate(matches) if needs_you(pane))
        controls = _navigation(navigation, len(matches), search=True, attention_rows=attention_rows)
        controls += "".join(f'<button type="submit" form="pane-{i}">{_html(window)}</button>'
                            for window, i in buttons.items())
        target = next_attention(panes)
        row = next((index for index, pane in enumerate(matches) if pane.id == target), None)
        if row is not None:             # `kovan next`: submits that pane's own row form (native focus POST)
            controls += (f'<button id="next" type="submit" form="pane-{row}">'
                         f'Next needing attention: {_html(target)}</button>')
    # One line for one reason: ten plain sessions beside KOVAN's own have no sidebar, and ten lines would push the panes away.
    reasons: dict[str, list[str]] = {}
    for session, why in unsaved:
        reasons.setdefault(why, []).append(session)
    notes = "".join(f'<p class="stale">Layout not saved · {_html(names[0] if len(names) == 1 else f"{len(names)} sessions")} · {_html(why)}</p>'
                    for why, names in reasons.items())
    return _document("PANES", controls + notes + "".join(rows) + _native_controls(native_url))


_AUTOMATIC_LANE = {"working": "doing", "blocked": "review", "down": "review", "done": "done"}


def board_lane(pane: Pane) -> str:
    """KOVAN's card lane (src/mux/tasks.rs:7-33): a manual lane when the pane option holds one of the four exact
    names, otherwise the lane that follows the combined state (working -> doing, blocked/down -> review,
    done -> done, anything else -> todo)."""
    return pane.lane if pane.lane in _LANES else _AUTOMATIC_LANE.get(pane.state, "todo")


def render_board(panes: Any, *, focus_url: str, navigation: dict[str, str] | None = None,
                 native_url: str | None = None) -> str:
    """Render the four task lanes as `kovan board` does: a manual lane, else the lane of the state."""
    action = _focus_action(focus_url)
    snapshot = _panes(panes)
    columns: dict[str, list[Pane]] = {lane: [] for lane in _LANES}

    for pane in snapshot:
        columns[board_lane(pane)].append(pane)

    sections = []
    controls = ""
    current = (navigation or {}).get("lane", "todo")
    if current not in _LANES:
        current = "todo"
    if navigation is not None:
        column = _LANES.index(current)
        controls = _navigation({"lane": current, "at": navigation.get("at", "0")}, len(columns[current]))
        controls += f'<p>Lane: {_html(current)} · '
        controls += _link("Previous lane", "h", {"lane": _LANES[max(0, column - 1)]}) + " · "
        controls += _link("Next lane", "l", {"lane": _LANES[min(len(_LANES) - 1, column + 1)]}) + "</p>"
    offset = len(columns[current])
    for lane in _LANES:
        cards = columns[lane]
        heading = f"{lane.upper()} ({len(cards)})"
        color = _html(_LANE_COLORS[lane])
        start = 0 if lane == current else offset
        selected = _position(navigation or {}, len(cards)) if lane == current else -1
        contents = "".join(
            _focus_form(pane, action, card=True, index=start + i, selected=i == selected)
            for i, pane in enumerate(cards)
        )
        if lane != current:
            offset += len(cards)

        sections.append(
            f'<section class="lane" data-lane="{_html(lane)}" '
            f'style="--lane: {color}">'
            f"<h2>{_html(heading)}</h2>"
            f"{contents}"
            "</section>"
        )

    body = controls + '<div class="board">' + "".join(sections) + "</div>"
    if not snapshot:
        body += _empty("No panes.")

    return _document("TASK BOARD", body + _native_controls(native_url))


def home_selection(groups: Any, navigation: dict[str, str] | None) -> tuple[str, str] | None:
    """(session, pane id) of the selected Home row, with exactly the filters and order render_home uses."""
    params = navigation or {}
    records = _array(_decode(groups, "home"), "home")
    workspaces: dict[str, str] = {}
    rows: list[tuple[str, str]] = []
    for index, value in enumerate(records):
        where = f"home[{index}]"
        row = _object(value, where)
        group = _text(row, "group", where)
        session = _text(row, "session", where)
        number = workspaces.setdefault(group, str(len(workspaces) + 1))
        if params.get("workspace", "0") not in ("0", number) or _field(row, "unavailable", bool, where) \
                or "stale_ms" in row:      # a stale row is never selectable (no preview of a remembered %N)
            continue
        snapshot = _panes(_field(row, "panes", list, where), f"{where}.panes")
        rows.extend((session, pane.id) for pane in snapshot if _matches(pane, params, session, group))
    if not rows:
        return None
    return rows[_position(params, len(rows))]


def _preview(value: Any, selected: str | None, at: int, params: dict[str, str]) -> str:
    """KOVAN `preview --json` (version 1) as a passive, escaped block. Ordinary keys never reach the pane."""
    close = _link("Close preview", "p", {k: v for k, v in params.items() if k != "preview"}, f"#row-{at}")
    if not isinstance(value, dict):
        return f'<section class="preview" data-state="unavailable"><p>Preview unavailable.</p>{close}</section>'
    where = "preview"
    if type(value.get("version")) is not int or value["version"] != 1:     # True == 1 in Python: check the type
        raise ValueError("preview.version: expected 1")
    pane = _text(value, "pane", where)
    lines = _field(value, "lines", list, where)
    if not all(isinstance(line, str) for line in lines):
        raise ValueError("preview.lines: expected strings")
    truncated = _field(value, "truncated", bool, where)
    if selected is not None and pane != selected:
        raise ValueError("preview.pane: not the selected pane")
    note = '<p class="truncated">Earlier lines are not shown.</p>' if truncated else ""
    text = "\n".join(_html(_clean(line)) for line in lines)
    return (
        f'<section class="preview" data-pane="{_html(pane)}">'
        f"<h2>Preview {_html(pane)}</h2>{note}<pre>{text}</pre>"
        f'<button type="submit" form="pane-{at}">[ Open ]</button> · {close}'
        "</section>"
    )


def render_home(groups: Any, *, focus_url: str, navigation: dict[str, str] | None = None,
                preview: Any = None, native_url: str | None = None) -> str:
    """Group flat home records by group, preserving encounter order. With navigation preview=1 the selected pane's
    KOVAN preview (passed in as `preview`; None = unavailable) is shown above the list."""
    action = _focus_action(focus_url)
    records = _array(_decode(groups, "home"), "home")
    grouped: dict[str, list[str]] = {}
    params = navigation or {}
    workspaces = {}
    count = 0

    for index, value in enumerate(records):
        where = f"home[{index}]"
        row = _object(value, where)
        group = _text(row, "group", where)
        session = _text(row, "session", where)
        unavailable = _field(row, "unavailable", bool, where)

        number = workspaces.setdefault(group, str(len(workspaces) + 1))
        if params.get("workspace", "0") not in ("0", number):
            continue
        if unavailable:
            content = '<p class="unavailable">unavailable</p>'
        else:
            raw_panes = _field(row, "panes", list, where)
            snapshot = _panes(raw_panes, f"{where}.panes")
            visible = [pane for pane in snapshot if _matches(pane, params, session, group)]
            if not visible and (params.get("q") or params.get("attention") == "1"):
                continue
            if "stale_ms" in row:
                # The view server's last good read (KOVAN desk STALE): text only, never a focus form and never a
                # selectable row, because a remembered %N is not known to be that pane now.
                content = _stale(row["stale_ms"], where) + "".join(
                    f'<p class="stale-row">{_html(pane.id)} · {_html(_title(pane))} · {_html(style_of(pane).badge)}</p>'
                    for pane in visible)
            else:
                content = "".join(
                    _focus_form(pane, action, index=i, selected=str(i) == params.get("at", "0"))
                    for i, pane in enumerate(visible, start=count)
                )
                count += len(visible)
            if not content:
                content = _empty("No panes.")

        grouped.setdefault(group, []).append(
            '<section class="session">'
            f"<h3>{_html(session)}</h3>"
            f"{content}"
            "</section>"
        )

    sections = [
        '<section class="group">'
        f"<h2>{_html(group)}</h2>"
        + "".join(sessions)
        + "</section>"
        for group, sessions in grouped.items()
    ]

    controls = _navigation(params, count, search=True, groups=workspaces) if navigation is not None else ""
    if navigation is not None and count:
        at = _position(params, count)
        if params.get("preview") == "1":
            selected = home_selection(groups, params)
            controls += _preview(preview, selected[1] if selected else None, at, params)
        else:
            controls += " " + _link("Preview", "p", dict(params, preview="1"), f"#row-{at}")
    title = "DESK RAIL" if params.get("rail") == "1" else "HOME"
    # In the desk rail q already returns to Home (KOVAN's rail key), so the close control has no shortcut there.
    close_key = "" if (navigation or {}).get("rail") == "1" else "q"
    return _document(title, controls + ("".join(sections) if sections else _empty("No sessions."))
                     + _native_controls(native_url, close_key=close_key))


def render_desk(snapshot: Any) -> str:
    """KOVAN's desk rail from `machines FILE --json` (docs/desk.md "Which desk do I want?", "Machine desk").

    Read only by construction: no form, no link that posts, nothing that reaches a pane. Rows are grouped as
    `machine · session`; a monitor-only machine is marked RO and each of its rows ends with %, so a row you can only
    watch never looks like one you could type into; an unreachable machine stays listed as OFFLINE. With a start
    session (-t), that session's rows come first and are marked."""
    from .machines import parse_inventory

    desk = _object(snapshot, "desk")
    inventory = parse_inventory(json.dumps(_object(desk.get("inventory"), "desk.inventory")))
    inputs = _object(desk.get("inputs", {}), "desk.inputs")
    kinds = _object(desk.get("kinds", {}), "desk.kinds")
    start = desk.get("start")
    sections = [_refresh()]
    for status in inventory.machines:
        writable = inputs.get(status.machine) is True
        kind = "External" if kinds.get(status.machine) == "ssh" else "Host"
        heading = f"{status.machine} · {kind}" + ("" if writable else " · RO")
        if not status.online:
            sections.append(f'<section class="group"><h2>{_html(heading)}</h2><p class="unavailable">OFFLINE</p></section>')
            continue
        rows = sorted(status.panes, key=lambda r: r.session != start) if start else list(status.panes)
        sessions: dict[str, list[str]] = {}
        for row in rows:
            mark = "" if writable else " %"
            sessions.setdefault(row.session, []).append(
                f'<p class="pane"><span>{_html(row.name)}</span> '
                f'<span class="state" style="color:{_state_color(row.state)}">'
                f"{_html(display_state(row.state).upper() + mark)}</span></p>")
        body = "".join(
            f'<section class="session"><h3>{_html(status.machine + " · " + session)}'
            f'{" ▶" if session == start else ""}</h3>{"".join(items)}</section>'
            for session, items in sessions.items())
        sections.append(f'<section class="group"><h2>{_html(heading)}</h2>{body or _empty("No panes.")}</section>')
    return _document("DESK", "".join(sections) + '<p class="empty">Read only</p>')


def _age(milliseconds: int) -> str:
    """Format an age using only the supplied snapshot value."""
    if milliseconds < 1000:
        return f"{milliseconds} ms"

    seconds = milliseconds // 1000
    if seconds < 60:
        return f"{seconds} s"

    minutes, seconds = divmod(seconds, 60)
    if minutes < 60:
        return f"{minutes} m {seconds} s"

    hours, minutes = divmod(minutes, 60)
    if hours < 24:
        return f"{hours} h {minutes} m"

    days, hours = divmod(hours, 24)
    return f"{days} d {hours} h"


def _route(row: dict[str, Any], where: str) -> str:
    source = _text(row, "from", where)
    destination = _text(row, "to", where)
    return f"{_html(source)} &rarr; {_html(destination)}"


def _inbox_item(value: Any, index: int) -> str:
    where = f"inbox.items[{index}]"
    row = _object(value, where)
    kind = _text(row, "kind", where)

    if kind not in ("pane", "handoff"):
        raise ValueError(f"{where}.kind: expected 'pane' or 'handoff'")

    item_id = _text(row, "id", where)
    state = _text(row, "state", where)
    session = _text(row, "session", where)
    # docs/json-api.md: only a handoff carries age_ms; a pane item may omit it (a real `kovan inbox --json` does).
    age_ms = _number(row, "age_ms", where) if kind == "handoff" or "age_ms" in row else None
    task = _optional_text(row, "task", where)
    name = _optional_text(row, "name", where)

    if "needs_review" in row:
        _field(row, "needs_review", bool, where)

    title = task if task.strip() else name or item_id
    color = _html(_state_color(state))

    metadata = [
        _html(kind),
        _html(item_id),
        _html(session),
    ]
    if age_ms is not None:
        metadata.append(_html(_age(age_ms)))

    if kind == "handoff":
        metadata.append(_html(_text(row, "stage", where)))
        metadata.append(_route(row, where))
    else:
        window = _optional_text(row, "window", where)
        if window:
            metadata.append(_html(window))

    if row.get("needs_review"):
        metadata.append("needs review")

    return (
        f'<article class="record" data-kind="{_html(kind)}" '
        f'style="--state: {color}">'
        '<div class="row">'
        f'<span class="title">{_html(title)}</span>'
        f'<span class="badge">{_html(display_state(state) if kind == "pane" else state)}</span>'
        "</div>"
        f'<div class="meta">{" · ".join(metadata)}</div>'
        "</article>"
    )


def _inbox_error(value: Any, index: int) -> str:
    where = f"inbox.errors[{index}]"

    if isinstance(value, str):
        return _html(value)

    if isinstance(value, dict):
        # The supplied complete snapshot contains no example error objects.
        # Preserve structured error details without interpreting them as HTML.
        try:
            text = json.dumps(value, ensure_ascii=False, allow_nan=False)
        except (TypeError, ValueError, RecursionError) as exc:
            raise ValueError(f"{where}: invalid error object: {exc}") from exc
        return _html(text)

    raise ValueError(f"{where}: expected an error string or object")


def render_inbox(inbox: Any) -> str:
    """Render the server's inbox order without ranking or sorting items."""
    row = _object(_decode(inbox, "inbox"), "inbox")
    complete = _field(row, "complete", bool, "inbox")
    items = _field(row, "items", list, "inbox")
    errors = _field(row, "errors", list, "inbox")

    counts = [
        (key, _number(row, key, "inbox"))
        for key in ("working", "idle", "unknown")
    ]

    fragments = [
        _refresh(),
        '<div class="counts">',
        *(
            f"<span>{_html(key)}: {_html(count)}</span>"
            for key, count in counts
        ),
        "</div>",
    ]

    error_lines = [
        f"<li>{_inbox_error(value, index)}</li>"
        for index, value in enumerate(errors)
    ]

    if not complete or error_lines:
        message = (
            "Incomplete inbox. Some results may be missing."
            if not complete
            else "Inbox errors."
        )
        fragments.append(
            '<aside class="warning" role="alert">'
            f"<strong>{_html(message)}</strong>"
        )
        if error_lines:
            fragments.append("<ul>" + "".join(error_lines) + "</ul>")
        fragments.append("</aside>")

    if items:
        fragments.extend(
            _inbox_item(value, index)
            for index, value in enumerate(items)
        )
    else:
        fragments.append(_empty("No inbox items."))

    return _document("INBOX", "".join(fragments))


def _utc_time(milliseconds: int, where: str) -> str:
    """Convert Unix milliseconds to UTC without using local time or floats."""
    try:
        instant = datetime(1970, 1, 1, tzinfo=UTC) + timedelta(
            milliseconds=milliseconds
        )
    except (OverflowError, ValueError) as exc:
        raise ValueError(f"{where}: timestamp is out of range") from exc

    return instant.isoformat(timespec="milliseconds").replace("+00:00", "Z")


def _flow_record(value: Any, index: int) -> str:
    where = f"history[{index}]"
    row = _object(value, where)
    record_id = _text(row, "id", where)
    state = _text(row, "state", where)
    stage = _text(row, "stage", where)
    session = _text(row, "session", where)
    created = _number(row, "created", where)
    timestamp = _utc_time(created, f"{where}.created")
    task = _optional_text(row, "task", where)
    route = _route(row, where)
    color = _html(_state_color(state))

    # Use an explicit display allowlist. Never serialize the handoff object:
    # it can contain private notes and internal target metadata.
    task_line = (
        f'<div class="title">{_html(task)}</div>'
        if task.strip()
        else ""
    )

    return (
        f'<article class="record" style="--state: {color}">'
        '<div class="row">'
        f'<span class="record-id">{_html(record_id)}</span>'
        f'<span class="badge">{_html(state)}</span>'
        "</div>"
        f"{task_line}"
        f'<div class="meta">{_html(stage)} · {_html(session)} · {route}</div>'
        f'<time class="meta" datetime="{_html(timestamp)}">'
        f"{_html(timestamp)}</time>"
        "</article>"
    )


def render_flow(history: Any, *, native_url: str | None = None) -> str:
    """Render handoff history in input order, excluding notes entirely."""
    records = _array(_decode(history, "history"), "history")
    content = "".join(
        _flow_record(value, index)
        for index, value in enumerate(records)
    )

    return _document("FLOW", _refresh() + (content or _empty("No handoffs.")) + _native_controls(native_url))


def render_project(snapshot: dict[str, Any], at: str = "", *, native_url: str | None = None) -> str:
    """Show only public display fields from status, show and mail. Never issue a Flow mutation."""
    report = _field(snapshot, "report", dict, "flow")
    project = _text(report, "project", "report")
    workers = _field(report, "workers", list, "report")
    jobs = _field(report, "jobs", list, "report")
    thread = snapshot.get("thread")
    query = {"thread": _text(thread, "id", "thread")} if thread else {}
    if at:
        query["at"] = at
    sections = [_navigation(query, len(jobs)),
                '<a href="#workers">Workers</a> · <a href="#tasks">Tasks</a>',
                f'<h2 id="workers" tabindex="-1">Workers · {_html(project)}</h2>']
    for worker in workers:
        enabled = "Enabled" if _field(worker, "enabled", bool, "worker") else "Paused"
        sections.append(
            f'<article>{_html(worker["name"])} · {_html(worker["skill"])} · {_html(worker["pane"])}'
            f' · {enabled} · {_html(worker["state"])} · Unread {_number(worker, "unread", "worker")}</article>'
        )
    sections.append('<h2 id="tasks" tabindex="-1">Tasks</h2>')
    for i, job in enumerate(jobs):
        task_id = _text(job, "id", "job")
        url = _html("?" + urlencode({"thread": task_id}))
        link = f'<a id="row-{i}" href="{url}">{_html(task_id)}</a>'
        overdue = " · Overdue" if _field(job, "overdue", bool, "job") else ""
        sections.append(
            f'<article class="record">{link} · {_html(job["title"])}'
            f' · {_html(job["state"])}{overdue} · Attempt {_number(job, "attempt", "job")}'
            f' · {_html(job["origin"])} → {_html(job["worker"] or "Unassigned")} · {_html(job["outcome"])}</article>'
        )
    if thread:
        sections.append('<h2>Thread · ' + _html(thread["id"]) + '</h2><a href="?">Back to tasks</a>')
        if thread.get("previous"):
            sections.append(f'<p>Previous: {_html(thread["previous"])}</p>')
        if "subject" in thread or "review" in thread:   # result --subject; absent from an older KOVAN
            sections.append(_subject_line(thread))
        for name, seq in _field(thread, "read", dict, "thread").items():
            sections.append(f'<p>{_html(name)} read through {_html(seq)}</p>')
        for event in _field(thread, "events", list, "thread"):
            sections.append(_event(event))
        if thread.get("evidence"):
            sections.append(f'<p>Evidence: {_html(thread["evidence"])}</p>')
    if "mail" in snapshot:
        mail = snapshot["mail"]
        quiet = "yes" if _field(mail, "quiet", bool, "mail") else "no"
        sections.append(f'<h2>Unread {_number(mail, "unread", "mail")} · Quiet now: {quiet}</h2>')
        if "quiet_window" in mail:                      # KOVAN J5; absent from an older KOVAN
            sections.append(f"<p>Quiet hours: {_quiet_window(mail['quiet_window'])}</p>")
        for item in _field(mail, "items", list, "mail"):
            sections.append(f'<p>{_html(item["id"])}</p>' + _event(item["event"]))
    return _document("FLOW", "".join(sections) + _native_controls(native_url))


_REVIEW = {"none": "not reviewed yet", "subject": "names this version", "no version given": "no version given"}


def _subject_line(thread: dict[str, Any]) -> str:
    """`subject`: the version of the work the result is about (null: nobody said, or the thread contradicts
    itself); `review`: `none` until verified, then `subject` or `no version given` (docs/json-api.md, Job).
    Display only: a review is a person's word about a version, never a dispatch or merge signal."""
    subject = thread.get("subject")
    if subject is not None and not isinstance(subject, str):
        raise ValueError("thread.subject: expected a string or null")
    review = thread.get("review", "none")
    if not isinstance(review, str):
        raise ValueError("thread.review: expected a string")
    version = _html(subject) if subject else "not named"
    said = _html(_REVIEW.get(review, review))
    return f"<p>Version: {version} · Review: {said}</p>"


def _quiet_window(value: Any) -> str:
    """`quiet_window`: configured UTC hours [FROM, TO], start inclusive, end exclusive; FROM > TO spans midnight;
    null when unset or cleared (docs/json-api.md, Mail)."""
    if value is None:
        return "none"
    if (not isinstance(value, list) or len(value) != 2
            or any(type(hour) is not int or not 0 <= hour <= 23 for hour in value)):
        raise ValueError("mail.quiet_window: expected [FROM, TO] UTC hours or null")
    start, end = value
    overnight = " (overnight)" if start > end else ""
    return f"{start:02d}:00–{end:02d}:00 UTC{overnight}"


def _event(event: dict[str, Any]) -> str:
    return (f'<article>Sequence {_number(event, "seq", "event")} · {_html(event["kind"])} '
            f'· {_html(event["actor"])} → {_html(event["to"])}<pre>{_html(event["body"])}</pre></article>')

_REVIEW_PAGE = 20
_REVIEW_STATUS = ("modified", "added", "deleted", "renamed")
_REVIEW_KINDS = {"context": " ", "add": "+", "del": "-"}


def _review_files(document: Any) -> list[dict[str, Any]]:
    value = _object(_decode(document, "review"), "review")
    if type(value.get("version")) is not int or value["version"] != 1:     # True == 1 in Python: check the type
        raise ValueError("review.version: expected 1")
    source = _object(value.get("source"), "review.source")
    if source.get("kind") not in ("unstaged", "staged", "pr"):
        raise ValueError("review.source.kind: expected unstaged, staged or pr")
    files = _field(value, "files", list, "review")
    checked = []
    for index, raw in enumerate(files):
        where = f"review.files[{index}]"
        row = _object(raw, where)
        path = _text(row, "path", where)
        old = row.get("old_path")
        if old is not None and not isinstance(old, str):
            raise ValueError(f"{where}.old_path: expected a string or null")
        status = row.get("status")
        if status not in _REVIEW_STATUS:
            raise ValueError(f"{where}.status: unknown")
        binary = _field(row, "binary", bool, where)
        lines = []
        for h, rawhunk in enumerate(_field(row, "hunks", list, where)):
            hunk = _object(rawhunk, f"{where}.hunks[{h}]")
            lines.append(("hunk", _text(hunk, "header", f"{where}.hunks[{h}]")))
            for n, rawline in enumerate(_field(hunk, "lines", list, f"{where}.hunks[{h}]")):
                line = _object(rawline, f"{where}.hunks[{h}].lines[{n}]")
                kind = line.get("kind")
                if kind not in _REVIEW_KINDS:
                    raise ValueError(f"{where}.hunks[{h}].lines[{n}].kind: unknown")
                lines.append((kind, _text(line, "text", f"{where}.hunks[{h}].lines[{n}]")))
        checked.append({"path": path, "old_path": old, "status": status, "binary": binary, "lines": lines})
    return checked


def render_review(document: Any, navigation: dict[str, str] | None = None, native_url: str | None = None) -> str:
    """`kovan review --json` as a read-only Toolbelt viewer: one file at a time, j/k one line, page links,
    n/p next or previous file, g first line, ? the key list. The viewer never changes the repository."""
    files = _review_files(document)
    params = navigation or {}
    if not files:
        return _document("REVIEW", _link("Refresh", "r", {}) + _empty("No changes.") + _native_controls(native_url))
    raw = params.get("file", "")
    current = min(int(raw), len(files) - 1) if re.fullmatch(r"[0-9]{1,6}", raw) else 0
    chosen = files[current]
    lines = chosen["lines"]
    at = _position(params, len(lines)) if lines else 0

    def move(target: int) -> dict[str, str]:
        return {"file": str(current), "at": str(min(max(0, target), max(0, len(lines) - 1)))}

    links = [_link("Refresh", "r", move(at), f"#line-{at}")]
    links.append(_link("Previous file", "p", {"file": str(max(0, current - 1))}))
    links.append(_link("Next file", "n", {"file": str(min(len(files) - 1, current + 1))}))
    if lines:
        for label, key, target in (("First line", "g", 0), ("Previous page", "", at - _REVIEW_PAGE),
                                   ("Previous line", "k", at - 1), ("Next line", "j", at + 1),
                                   ("Next page", "", at + _REVIEW_PAGE), ("Last line", "", len(lines) - 1)):
            target_at = move(target)["at"]
            links.append(_link(label, key, move(target), f"#line-{target_at}"))
    links.append('<details><summary accesskey="?">Keys</summary>'
                 "Access keys: j/k one line, n/p next or previous file, g first line, r refresh. "
                 "Previous page, Next page and Last line are links.</details>")
    mark = ' aria-current="true"'
    listing = "".join(
        f"<li{mark if i == current else ''}>"
        + _link(f'{f["status"]} {f["old_path"] + " → " if f["old_path"] else ""}{f["path"]}', "", {"file": str(i)})
        + "</li>"
        for i, f in enumerate(files)
    )
    if chosen["binary"]:
        body = _empty("Binary file.")
    elif not lines:
        body = _empty("No hunks (a pure rename).")
    else:
        rows = []
        for i, (kind, text) in enumerate(lines):
            marker = "" if kind == "hunk" else _REVIEW_KINDS[kind]
            selected = ' aria-current="true"' if i == at else ""
            rows.append(f'<span id="line-{i}" class="diff {kind}"{selected}>{_html(marker + _clean(text))}</span>')
        body = '<pre class="review">' + "\n".join(rows) + "</pre>"
    heading = f'<h2 data-file="{current}">{_html(chosen["path"])} ({_html(chosen["status"])})</h2>'
    return _document("REVIEW", '<nav aria-label="Navigation">' + " · ".join(links) + "</nav>"
                     + f'<ol class="files">{listing}</ol>' + heading + body + _native_controls(native_url))
