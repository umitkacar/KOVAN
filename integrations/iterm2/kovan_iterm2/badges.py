"""Badge text and tab color for each iTerm2 session, planned from KOVAN list output.

The plan is pure: it maps KOVAN panes to iTerm2 sessions by tmux pane number and
returns only the changes since the last plan. `apply` is the thin iTerm2 side.
Nothing here reads the screen or sends input to a pane.
"""

import re
from collections.abc import Iterable, Mapping
from dataclasses import dataclass

from .plain import UNSAFE
from .state import RGB, STYLES, Pane, Style

MAX_NAME = 40
# KOVAN's desk shows SHELL for a pane with no known agent; list reports such a pane as "unknown".
SHELL = Style("Shell", (148, 163, 184))
UNREAD = " \u25cf"  # appended to the label while the pane has unread flow events


def style_of(pane: Pane) -> Style:
    """The desk's label: SHELL when no agent is known and the state is unknown, else STYLES[state]."""
    if pane.agent is None and pane.state == "unknown":
        return SHELL
    return STYLES[pane.state]
_PANE_ID = re.compile(r"%(0|[1-9][0-9]*)", re.ASCII)
_CONTROL = UNSAFE  # controls, separators and invisible direction characters (plain.py)


def pane_number(pane_id: str) -> int:
    """Return N for a KOVAN pane id "%N"; iTerm2's tmuxWindowPane carries the same N."""
    match = _PANE_ID.fullmatch(pane_id)
    if match is None:
        raise ValueError(f"not a tmux pane id: {pane_id!r}")
    return int(match.group(1))


def badge_text(name: str, label: str) -> str:
    """Two lines: the pane name as plain text, then the fixed state label.

    iTerm2 evaluates \\( ... ) inside badge text, so every backslash in the name is
    doubled; control characters are dropped and the name is cut to MAX_NAME.
    """
    plain = _CONTROL.sub("", name)[:MAX_NAME].replace("\\", "\\\\")
    return f"{plain}\n{label}" if plain else label


@dataclass(frozen=True, slots=True)
class Action:
    session: str
    badge: str
    color: RGB | None  # None = back to the profile's own tab color


class Tracker:
    """Remembers what iTerm2 accepted per session so a poll sends only changes.

    plan() only computes; commit() records the actions that apply() really wrote, so
    a failed write is planned again on the next poll. One Tracker per tmux server:
    the sessions map is keyed by pane number, and two servers can both have %3.
    """

    def __init__(self) -> None:
        self._applied: dict[str, tuple[str, RGB | None]] = {}
        self.unmapped: tuple[str, ...] = ()
        self.lifetime: tuple[int, int] | None = None

    def reset(self) -> None:
        """Forget everything, e.g. after the KOVAN server or iTerm2 restarted."""
        self._applied.clear()
        self.unmapped = ()

    def plan(self, panes: Iterable[Pane], sessions: Mapping[int, str],
             unread: frozenset[str] = frozenset(), lifetime: tuple[int, int] | None = None) -> tuple[Action, ...]:
        """With `lifetime` (core_link.server_lifetime), a change of server marks every tab badged in the old lifetime as
        stale and plans nothing from the old state: the same %N on the new server is another pane (KOVAN's Pin).
        The caller must build `sessions` from the live tmux connection of that same lifetime."""
        if lifetime is not None and self.lifetime is not None and lifetime != self.lifetime:
            old = list(self._applied)
            self.reset()
            self.lifetime = lifetime
            return tuple(Action(s, STALE_BADGE, STALE_COLOR) for s in old)
        if lifetime is not None:
            self.lifetime = lifetime
        wanted: dict[str, tuple[str, RGB | None]] = {}
        unmapped = []
        for pane in panes:
            session = sessions.get(pane_number(pane.id))
            if session is None:
                unmapped.append(pane.id)
                continue
            style = style_of(pane)
            label = style.badge + (UNREAD if pane.id in unread else "")
            wanted[session] = (badge_text(pane.name, label), style.color)
        actions = [Action(s, *want) for s, want in wanted.items() if self._applied.get(s) != want]
        actions += [Action(s, *_CLEARED) for s in self._applied if s not in wanted]
        self.unmapped = tuple(unmapped)
        return tuple(actions)

    def commit(self, written: Iterable[Action]) -> None:
        """Record the actions iTerm2 accepted (apply() returned without raising, session not gone)."""
        for action in written:
            if action.badge == STALE_BADGE:
                continue        # a stale tab belongs to no pane of this lifetime: it is never planned again
            if (action.badge, action.color) == _CLEARED:
                self._applied.pop(action.session, None)
            else:
                self._applied[action.session] = (action.badge, action.color)


_CLEARED: tuple[str, RGB | None] = ("", None)
STALE_BADGE = "Stale: server restarted"
STALE_COLOR: RGB = (100, 116, 139)


async def apply(app, actions: Iterable[Action]) -> list[str]:  # pragma: no cover - needs a running iTerm2
    """Write each action to its session; return the session ids that are gone.

    Caller: actions = tracker.plan(...); gone = await apply(app, actions);
    tracker.commit(a for a in actions if a.session not in gone). If apply raises,
    commit nothing: the next plan sends the same actions again.
    """
    import iterm2

    missing = []
    for action in actions:
        session = app.get_session_by_id(action.session)
        if session is None:
            missing.append(action.session)
            continue
        change = iterm2.LocalWriteOnlyProfile()
        change.set_badge_text(action.badge)
        if action.color is None:
            change.set_use_tab_color(False)
        else:
            change.set_tab_color(iterm2.Color(*action.color))
            change.set_use_tab_color(True)
        await session.async_set_profile_properties(change)
    return missing
