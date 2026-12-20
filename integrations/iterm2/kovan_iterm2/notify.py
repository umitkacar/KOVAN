"""Attention items (attention.NotificationPolicy decisions) as iTerm2 notifications.

message() builds a plain title and body; osc9() frames them as OSC 9, which iTerm2 shows as a
notification; post() writes the frames to the front end's OWN session with async_inject (screen output
of that session, never input to an agent pane). Order is the decision's order (KOVAN's inbox order).
"""

import re
from collections.abc import Iterable

from .attention import Item

MAX_TITLE = 60
MAX_BODY = 200
# C0, DEL and C1 controls (ESC, BEL and ST among them) and the Unicode line/paragraph separators.
_CONTROL = re.compile(r"[\x00-\x1f\x7f-\x9f\u2028\u2029]")


def _plain(text: str, limit: int) -> str:
    return _CONTROL.sub(" ", text).strip()[:limit]


def message(item: Item) -> tuple[str, str]:
    if item.kind == "pane":
        title = f"KOVAN {item.state.upper()}"  # blocked, down or done (attention.py admits only these)
        where = f"{item.session} / {item.window or item.name or item.id}"
    else:
        title = f"KOVAN handoff {item.state}"
        where = f"{item.session}: {item.source or '?'} -> {item.target or '?'}"
    body = f"{where} · {item.task}" if item.task else where
    return _plain(title, MAX_TITLE), _plain(body, MAX_BODY)


def osc9(title: str, body: str) -> bytes:
    text = _plain(f"{title}: {body}" if body else title, MAX_TITLE + MAX_BODY + 2)
    return b"\x1b]9;" + text.encode("utf-8") + b"\x07"


def sequences(items: Iterable[Item]) -> tuple[bytes, ...]:
    return tuple(osc9(*message(item)) for item in items)


async def post(app, own_session_id: str, items: Iterable[Item]) -> bool:  # pragma: no cover - needs iTerm2
    """Write the notifications into the front end's own session; False when that session is gone."""
    session = app.get_session_by_id(own_session_id)
    if session is None:
        return False
    for frame in sequences(items):
        await session.async_inject(frame)
    return True
