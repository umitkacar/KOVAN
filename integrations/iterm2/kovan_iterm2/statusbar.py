"""Status bar text for one pane, from the fields KOVAN list prints (docs/cli.md:591-616).

text() is the short line in the session's status bar, using the rail's markers:
"N JOB"/"N JOBS" (narrow "N◆") for background work, "◇" before the label for a
recognized agent whose window is missing from a valid feed, "?" before it for an
unavailable feed, "?" after it for an idle title without a confirmed empty composer.
explain() is the longer line that says why (the rail's bottom line).
Nothing here reads the screen or sends input to a pane.
"""

from datetime import UTC, datetime

from .badges import style_of
from .plain import UNSAFE
from .state import Pane

_CONTROL = UNSAFE  # controls, separators and invisible direction characters (plain.py)
_FEED = {
    "disabled": "feed off",
    "fresh": "feed fresh",
    "unmapped": "window missing from the feed",
    "unavailable": "feed unavailable",
}


def _plain(value: str) -> str:
    return _CONTROL.sub("", value)


def text(pane: Pane, narrow: bool = False) -> str:
    label = style_of(pane).badge
    if pane.agent is not None:
        if pane.activity_status == "unmapped":
            label = "◇ " + label
        elif pane.activity_status == "unavailable":
            label = "? " + label
    if pane.state_reason == "idle_title_without_empty_composer":
        label += "?"
    jobs = pane.job_count or 0
    if jobs > 0:
        if narrow:
            return f"{label} {jobs}◆"
        return f"{label} · {jobs} {'JOB' if jobs == 1 else 'JOBS'}"
    return label


REPORT_EFFECT_MS = 30_000      # docs/cli.md `report`: a fresh report decides the state for 30 seconds


def _report(text: str, now_ms: int | None = None) -> str:
    """KOVAN's `@kovan-report` text (TIMESTAMP_MS/AGENT/STATE, docs/json-api.md `report`) as "last report HH:MM:SSZ
    AGENT STATE". A stored report can outlive its 30-second effect, so it is shown as the last report, not the state.
    Anything that does not have that shape is shown as plain text."""
    stamp, sep1, rest = text.partition("/")
    agent, sep2, state = rest.partition("/")
    if sep1 and sep2 and stamp.isascii() and stamp.isdigit() and agent and state:
        try:
            stamp_ms = int(stamp)
        except ValueError:
            return f"last report {_plain(text)}"
        try:
            when = datetime.fromtimestamp(stamp_ms / 1000, UTC).strftime("%H:%M:%SZ")
        except (OverflowError, OSError, ValueError):
            when = f"t={stamp}"
        if now_ms is None:
            import time
            now_ms = int(time.time() * 1000)
        expired = " (expired)" if now_ms - stamp_ms > REPORT_EFFECT_MS else ""
        return f"last report {when} {_plain(agent)} {_plain(state)}{expired}"
    return f"last report {_plain(text)}"


def explain(pane: Pane) -> str:
    parts = []
    if pane.pane_state != pane.state:
        parts.append(f"screen {pane.pane_state}")
    if pane.state_source:
        parts.append(f"source {_plain(pane.state_source)}")
    if pane.state_reason:
        parts.append(f"reason {_plain(pane.state_reason)}")
    if pane.report:
        parts.append(_report(pane.report))
    feed = _FEED.get(pane.activity_status, _plain(pane.activity_status))
    if pane.activity_status in ("fresh", "unmapped"):
        count = "no count" if pane.job_count is None else f"{pane.job_count} jobs"
        feed = f"{feed}, {count}"
        if pane.activity_observed_at is not None:
            try:
                seen = datetime.fromtimestamp(pane.activity_observed_at, UTC).strftime("%H:%M:%SZ")
            except (OverflowError, OSError, ValueError):  # a time the platform cannot represent
                seen = f"t={pane.activity_observed_at}"
            feed += f" at {seen}"
    parts.append(feed)
    return " · ".join(parts)


def register(connection, panes_for_session):  # pragma: no cover - needs a running iTerm2
    """Register the KOVAN status bar component.

    panes_for_session(session_id) returns the session's current Pane or None; it reads
    the snapshot the poller keeps (state.parse_list of plain `kovan list`), never the screen.
    """
    import iterm2

    component = iterm2.StatusBarComponent(
        short_description="KOVAN state",
        detailed_description="State of the KOVAN pane shown in this session",
        knobs=[],
        exemplar="Working · 2 JOBS",
        update_cadence=2,
        identifier="dev.kovan.iterm2.state",
    )

    @iterm2.StatusBarRPC
    async def kovan_state(knobs, session_id=iterm2.Reference("id")):  # noqa: B008 (iTerm2 RPC signature)
        pane = panes_for_session(session_id)
        return [text(pane), text(pane, narrow=True)] if pane is not None else ""

    @iterm2.RPC
    async def kovan_state_why(session_id=iterm2.Reference("id")):  # noqa: B008 (iTerm2 RPC signature)
        pane = panes_for_session(session_id)
        return explain(pane) if pane is not None else ""

    return component, kovan_state, kovan_state_why
