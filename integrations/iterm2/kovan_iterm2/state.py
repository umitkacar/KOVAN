"""Decode the JSON array printed by KOVAN list and compare successive reads.

Check the process exit code before parsing. Keep the previous snapshot on error.
Compare snapshots from one server lifetime only, since pane IDs can be reused
after a restart. Metadata is data, not markup. Escape it for the target display.
Only the fixed badge strings below are intended for direct display.
"""

from dataclasses import dataclass
import json
import os
import re
from types import MappingProxyType
from typing import Iterable, Literal, NamedTuple, NoReturn

State = Literal["working", "blocked", "idle", "done", "down", "unknown"]
RGB = tuple[int, int, int]


class Style(NamedTuple):
    badge: str
    color: RGB


def _turkish() -> bool:
    choice = os.environ.get("KOVAN_LANGUAGE")
    if choice in ("en", "tr"):
        return choice == "tr"
    locale = os.environ.get("LC_ALL") or os.environ.get("LC_MESSAGES") or os.environ.get("LANG", "")
    return re.match(r"tr(?![a-zA-Z])", locale) is not None


# Tab colors are sRGB (red, green, blue), each channel in 0..255.
# Keep the text visible so state never depends on color alone.
STYLES = MappingProxyType({
    "working": Style("Working", (37, 99, 235)),
    "blocked": Style("ONAY BEKLİYOR" if _turkish() else "APPROVAL", (217, 119, 6)),
    "idle": Style("BEKLEMEDE" if _turkish() else "STANDBY", (13, 148, 136)),
    "done": Style("Done", (22, 163, 74)),
    "down": Style("Down", (220, 38, 38)),
    "unknown": Style("Unknown", (100, 116, 139)),
})


def display_state(state: str) -> str:
    """Translate only pane badges. Keep machine-readable states intact."""
    return STYLES[state].badge if state in ("blocked", "idle") else state


@dataclass(frozen=True, slots=True)
class Pane:
    id: str
    name: str
    window: str
    agent: str | None
    state: State
    detail: str
    active: bool
    task: str
    lane: str
    pane_state: State
    codename: str | None
    job_count: int | None
    activity_status: str
    state_source: str
    state_reason: str
    activity_observed_at: int | None = None
    attention: bool | None = None   # list --json "attention" (KOVAN J2); None from an older KOVAN
    report: str | None = None       # list --json "report" (KOVAN J1): sanitized @kovan-report text, or None

    @property
    def badge(self) -> str:
        return STYLES[self.state].badge

    @property
    def color(self) -> RGB:
        return STYLES[self.state].color


class SnapshotError(ValueError):
    """No part of this list can be used as a snapshot."""


def _object(pairs: list[tuple[str, object]]) -> dict[str, object]:
    row = {}
    for key, value in pairs:
        if key in row:
            raise SnapshotError(f"duplicate JSON field {key!r}")
        row[key] = value
    return row


def _invalid_number(token: str) -> NoReturn:
    raise SnapshotError(f"invalid JSON number {token}")


def _pane(row: object, index: int) -> Pane:
    where = f"list[{index}]"
    if not isinstance(row, dict):
        raise SnapshotError(f"{where}: expected a pane object")

    def field(key, expected, *, nullable=False):
        if key not in row:
            raise SnapshotError(f"{where}: missing {key}")
        value = row[key]
        if nullable and value is None:
            return None
        # A JSON boolean is never a job count, even though bool subclasses int.
        if type(value) is not expected:
            raise SnapshotError(f"{where}.{key}: expected {expected.__name__}")
        if expected is int and value < 0:
            raise SnapshotError(f"{where}.{key}: expected a non-negative integer")
        return value

    def state(key: str) -> State:
        value = field(key, str)
        if value not in STYLES:
            raise SnapshotError(f"{where}.{key}: unrecognized pane state")
        return value

    pane_id = field("id", str)
    if not re.fullmatch(r"%[0-9]+", pane_id):
        raise SnapshotError(f"{where}.id: expected % followed by ASCII digits")
    return Pane(
        id=pane_id, state=state("state"), name=field("name", str),
        window=field("window", str), agent=field("agent", str, nullable=True),
        detail=field("detail", str), active=field("active", bool),
        task=field("task", str), lane=field("lane", str),
        pane_state=state("pane_state"), codename=field("codename", str, nullable=True),
        job_count=field("job_count", int, nullable=True),
        activity_status=field("activity_status", str),
        state_source=field("state_source", str), state_reason=field("state_reason", str),
        activity_observed_at=field("activity_observed_at", int, nullable=True)
        if "activity_observed_at" in row else None,
        attention=field("attention", bool, nullable=True) if "attention" in row else None,
        report=field("report", str, nullable=True) if "report" in row else None,
    )


def _index(panes: Iterable[Pane]) -> dict[str, Pane]:
    result = {}
    for pane in panes:
        if pane.id in result:
            raise SnapshotError(f"duplicate pane id {pane.id}")
        result[pane.id] = pane
    return result


def parse_list(document: str | bytes) -> tuple[Pane, ...]:
    """Parse one complete list, keeping wire order and ignoring additive fields."""
    try:
        if isinstance(document, bytes):
            document = document.decode("utf-8")
        rows = json.loads(document, object_pairs_hook=_object, parse_constant=_invalid_number)
    except SnapshotError:
        raise
    except (ValueError, TypeError, RecursionError) as exc:
        raise SnapshotError(f"invalid KOVAN list JSON: {exc}") from exc
    if not isinstance(rows, list):
        raise SnapshotError("KOVAN list: expected a JSON array")
    return tuple(_index(_pane(row, i) for i, row in enumerate(rows)).values())


EventKind = Literal["appeared", "vanished", "state_changed", "became_blocked", "became_done", "went_down"]


@dataclass(frozen=True, slots=True)
class Event:
    kind: EventKind
    pane_id: str
    old: State | None
    new: State | None


_TRANSITIONS: dict[State, EventKind] = {
    "blocked": "became_blocked", "done": "became_done", "down": "went_down",
}


def diff(before: Iterable[Pane], after: Iterable[Pane]) -> tuple[Event, ...]:
    """Emit removals in prior order, then arrivals and changes in current order.

    Only transitions of an existing pane's combined state generate alerts.
    A transition alert immediately follows its state_changed event.
    """
    previous = _index(before)
    current = _index(after)
    events = [Event("vanished", p.id, p.state, None)
              for p in previous.values() if p.id not in current]
    for pane in current.values():
        old = previous.get(pane.id)
        if old is None:
            events.append(Event("appeared", pane.id, None, pane.state))
        elif old.state != pane.state:
            events.append(Event("state_changed", pane.id, old.state, pane.state))
            if alert := _TRANSITIONS.get(pane.state):
                events.append(Event(alert, pane.id, old.state, pane.state))
    return tuple(events)
