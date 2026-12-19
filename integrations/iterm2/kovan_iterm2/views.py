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

This implementation and its tests have not been executed.
"""

from __future__ import annotations

from dataclasses import asdict
from datetime import UTC, datetime, timedelta
from html import escape
import json
import re
from typing import Any

from .state import Pane, parse_list


__all__ = [
    "render_sidebar",
    "render_board",
    "render_home",
    "render_inbox",
    "render_flow",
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

# Keep combining marks and joiners, including U+200C and U+200D.
_INVISIBLE = re.compile(
    "["
    "\u061c"
    "\u180b-\u180f"
    "\u200b"
    "\u200e\u200f"
    "\u202a-\u202e"
    "\u2060-\u2069"
    "\ufe00-\ufe0f"
    "\ufeff"
    "\U000e0000-\U000e007f"
    "\U000e0100-\U000e01ef"
    "]"
)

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
        raise ValueError(f"{where}: expected a JSON array")
    return value


def _object(value: Any, where: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ValueError(f"{where}: expected a JSON object")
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
        raise ValueError(f"{where}: expected a pane array")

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


def _focus_form(pane: Pane, action: str, *, card: bool = False) -> str:
    """Render one native POST focus control without JavaScript."""
    pane_id = _html(pane.id)
    title = _html(_title(pane))
    window = _html(pane.window)
    color = _html(_state_color(pane.state))

    if card:
        content = (
            '<span class="row">'
            f'<span class="pane-id">{pane_id}</span>'
            f'<span class="badge">[{_html(pane.state)}]</span>'
            "</span>"
            f'<span class="title">{title}</span>'
            f'<span class="meta">· {window} / {_html(pane.name)}</span>'
        )
        form_class = "card"
    else:
        content = (
            '<span class="row">'
            f'<span class="title">{title}</span>'
            f'<span class="badge">{_html(pane.badge)}</span>'
            "</span>"
            f'<span class="meta">{window}</span>'
        )
        form_class = "pane"

    return (
        f'<form class="{form_class}" method="post" action="{action}">'
        f'<input type="hidden" name="pane" value="{pane_id}">'
        f'<button type="submit" style="--state: {color}">'
        f"{content}"
        "</button>"
        "</form>"
    )


def render_sidebar(
    panes: Any,
    *,
    focus_url: str,
    attention_only: bool = False,
    query: str = "",
) -> str:
    """Render filtered panes in snapshot order."""
    action = _focus_action(focus_url)

    if type(attention_only) is not bool:
        raise ValueError("attention_only must be a boolean")
    if not isinstance(query, str):
        raise ValueError("query must be a string")

    needle = _clean(query).casefold()
    rows = []

    for pane in _panes(panes):
        if attention_only and pane.state not in _ATTENTION:
            continue

        if needle and not any(
            needle in _clean(value).casefold()
            for value in (pane.name, pane.task, pane.window)
        ):
            continue

        rows.append(_focus_form(pane, action))

    if not rows:
        message = (
            "No matching panes."
            if attention_only or needle
            else "No panes."
        )
        rows.append(_empty(message))

    return _document("PANES", "".join(rows))


_AUTOMATIC_LANE = {"working": "doing", "blocked": "review", "down": "review", "done": "done"}


def board_lane(pane: Pane) -> str:
    """KOVAN's card lane (src/mux/tasks.rs:7-33): a manual lane when the pane option holds one of the four exact
    names, otherwise the lane that follows the combined state (working -> doing, blocked/down -> review,
    done -> done, anything else -> todo)."""
    return pane.lane if pane.lane in _LANES else _AUTOMATIC_LANE.get(pane.state, "todo")


def render_board(panes: Any, *, focus_url: str) -> str:
    """Render the four task lanes as `kovan board` does: a manual lane, else the lane of the state."""
    action = _focus_action(focus_url)
    snapshot = _panes(panes)
    columns: dict[str, list[Pane]] = {lane: [] for lane in _LANES}

    for pane in snapshot:
        columns[board_lane(pane)].append(pane)

    sections = []

    for lane in _LANES:
        cards = columns[lane]
        heading = f"{lane.upper()} ({len(cards)})"
        color = _html(_LANE_COLORS[lane])
        contents = "".join(
            _focus_form(pane, action, card=True) for pane in cards
        )

        sections.append(
            f'<section class="lane" data-lane="{_html(lane)}" '
            f'style="--lane: {color}">'
            f"<h2>{_html(heading)}</h2>"
            f"{contents}"
            "</section>"
        )

    body = '<div class="board">' + "".join(sections) + "</div>"
    if not snapshot:
        body += _empty("No panes.")

    return _document("TASK BOARD", body)


def render_home(groups: Any, *, focus_url: str) -> str:
    """Group flat home records by group, preserving encounter order."""
    action = _focus_action(focus_url)
    records = _array(_decode(groups, "home"), "home")
    grouped: dict[str, list[str]] = {}

    for index, value in enumerate(records):
        where = f"home[{index}]"
        row = _object(value, where)
        group = _text(row, "group", where)
        session = _text(row, "session", where)
        unavailable = _field(row, "unavailable", bool, where)

        if unavailable:
            content = '<p class="unavailable">unavailable</p>'
        else:
            raw_panes = _field(row, "panes", list, where)
            snapshot = _panes(raw_panes, f"{where}.panes")
            content = "".join(
                _focus_form(pane, action) for pane in snapshot
            )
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

    return _document(
        "HOME",
        "".join(sections) if sections else _empty("No sessions."),
    )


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
    age_ms = _number(row, "age_ms", where)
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
        _html(_age(age_ms)),
    ]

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
        f'<span class="badge">{_html(state)}</span>'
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


def render_flow(history: Any) -> str:
    """Render handoff history in input order, excluding notes entirely."""
    records = _array(_decode(history, "history"), "history")
    content = "".join(
        _flow_record(value, index)
        for index, value in enumerate(records)
    )

    return _document("FLOW", content or _empty("No handoffs."))
