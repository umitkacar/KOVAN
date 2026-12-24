"""Read KOVAN inbox snapshots and decide which transitions to announce."""

import itertools
import json
import math
import re
import time
from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Session:
    id: str
    name: str


@dataclass(frozen=True, slots=True)
class Item:
    kind: str
    state: str
    session: str
    id: str
    task: str
    window: str | None = None
    name: str | None = None
    active: bool | None = None
    age_ms: int | None = None
    needs_review: bool | None = None
    stage: str | None = None
    source: str | None = None
    target: str | None = None
    reason: str | None = None

    @property
    def key(self) -> tuple[str, str, str]:
        return self.kind, self.session, self.id


@dataclass(frozen=True, slots=True)
class Inbox:
    captured_ms: int
    scope: str
    sessions: tuple[Session, ...]
    items: tuple[Item, ...]
    errors: tuple[str, ...]
    complete: bool
    working: int
    idle: int
    unknown: int


def _field(row, key, expected=str):
    if not isinstance(row, dict) or type(row.get(key)) is not expected:
        raise ValueError(f"expected {expected.__name__} for {key}")
    value = row[key]
    if expected is int and value < 0:
        raise ValueError(f"negative {key}")
    return value


def _item(row):
    """One item, or None for a kind or a state that a newer KOVAN writes: it is left out, and the rest is still announced."""
    kind = _field(row, "kind")
    state = _field(row, "state")
    identifier = _field(row, "id")
    common = kind, state, _field(row, "session"), identifier, _field(row, "task")
    if kind not in ("pane", "handoff") or state not in _RANK:
        return None
    if kind == "pane" and state in ("blocked", "down", "done", "turn failed", "unsent input"):
        if not re.fullmatch(r"%[0-9]+", identifier):
            raise ValueError("invalid pane ID")
        return Item(
            *common,
            window=_field(row, "window"),
            name=_field(row, "name"),
            active=_field(row, "active", bool),
        )
    if kind == "handoff" and state in ("pending", "assigning", "expired", "orphaned"):
        if not re.fullmatch(r"h[0-9]+", identifier):
            raise ValueError("invalid handoff ID")
        return Item(
            *common,
            age_ms=_field(row, "age_ms", int),
            needs_review=_field(row, "needs_review", bool),
            stage=_field(row, "stage"),
            source=_field(row, "from"),
            target=_field(row, "to"),
            reason=_field(row, "reason") if "reason" in row else None,
        )
    raise ValueError("invalid inbox kind or state")


# Match Report::finish in src/mux/inbox.rs, including journal IDs.
_RANK = {"blocked": 0, "down": 1, "pending": 2, "assigning": 2, "expired": 2, "orphaned": 2,
         "done": 3, "turn failed": 3, "unsent input": 3}
# A draft in the composer is the person's own typing. It stands in the Inbox view; a notification would interrupt them.
_QUIET = frozenset({"unsent input"})


def parse_inbox(data: str | bytes | dict) -> Inbox:
    """Validate one report in wire order. Ignore additional JSON members."""
    row = json.loads(data) if isinstance(data, (str, bytes)) else data
    scope = _field(row, "scope")
    if scope not in ("session", "all"):
        raise ValueError("invalid inbox scope")
    sessions = tuple(
        Session(_field(s, "id"), _field(s, "name")) for s in _field(row, "sessions", list)
    )
    for left, right in itertools.pairwise(sessions):
        if (left.name, left.id) >= (right.name, right.id):
            raise ValueError("invalid session order")
    errors = tuple(_field(row, "errors", list))
    complete = _field(row, "complete", bool)
    if any(not isinstance(e, str) for e in errors) or (complete and errors):
        raise ValueError("invalid inbox errors")
    items = tuple(item for r in _field(row, "items", list) if (item := _item(r)) is not None)
    seen = set()
    previous = None
    for item in items:
        order = (_RANK[item.state], item.session, len(item.id), item.id)
        if previous is not None and order < previous:
            raise ValueError("invalid inbox item order")
        if item.key in seen:
            raise ValueError("duplicate inbox item")
        seen.add(item.key)
        previous = order
    return Inbox(
        _field(row, "captured_ms", int),
        scope,
        sessions,
        items,
        errors,
        complete,
        _field(row, "working", int),
        _field(row, "idle", int),
        _field(row, "unknown", int),
    )


@dataclass(frozen=True, slots=True)
class Decision:
    notifications: tuple[Item, ...]
    error: bool


class NotificationPolicy:
    """Use one instance per server and query. Poll with monotonic seconds."""

    def __init__(self, quiet_seconds: float = 0):
        if not math.isfinite(quiet_seconds) or quiet_seconds < 0:
            raise ValueError("quiet_seconds must be finite and nonnegative")
        self.quiet_seconds = quiet_seconds
        self._sent = set()
        self._next = -math.inf

    def update(self, inbox: Inbox, *, now: float | None = None) -> Decision:
        """Defer quiet-period items while present. Partial reports never change history."""
        if not inbox.complete:
            return Decision((), True)
        if now is None:
            now = time.monotonic()
        if not math.isfinite(now):
            raise ValueError("expected finite monotonic seconds")
        self._sent.intersection_update((item.key, item.state) for item in inbox.items)
        notifications = []
        for item in inbox.items:
            if item.state in _QUIET:
                continue
            if now < self._next:
                break
            transition = (item.key, item.state)
            if transition not in self._sent:
                notifications.append(item)
                self._sent.add(transition)
                self._next = now + self.quiet_seconds
        return Decision(tuple(notifications), False)
