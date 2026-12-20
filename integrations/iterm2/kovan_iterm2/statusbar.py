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


REPORT_LIFE_MS = 30_000  # KOVAN: a report's effect on the state ends after 30 seconds (docs/json-api.md "report")


def report_line(report: str | None, now_ms: int) -> str | None:
    """KOVAN's @kovan-report (J1, TIMESTAMP_MS/AGENT/STATE) as "report AGENT STATE at HH:MM:SSZ", marked expired after
    30 seconds (the text can outlive its effect). An unparsable report is shown as plain text, never dropped."""
    if not report:
        return None
    stamp, _, rest = report.partition("/")
    agent, _, state = rest.partition("/")
    if not (stamp.isascii() and stamp.isdigit() and agent and state):
        return f"report {_plain(report)}"
    try:
        at = datetime.fromtimestamp(int(stamp) / 1000, UTC).strftime("%H:%M:%SZ")
    except (OverflowError, OSError, ValueError):
        at = f"t={stamp}"
    expired = " (expired)" if now_ms - int(stamp) > REPORT_LIFE_MS else ""
    return f"report {_plain(agent)} {_plain(state)} at {at}{expired}"


def explain(pane: Pane, now_ms: int | None = None) -> str:
    parts = []
    if pane.pane_state != pane.state:
        parts.append(f"screen {pane.pane_state}")
    if pane.state_source:
        parts.append(f"source {_plain(pane.state_source)}")
    if pane.state_reason:
        parts.append(f"reason {_plain(pane.state_reason)}")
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
    if now_ms is None:
        now_ms = int(datetime.now(UTC).timestamp() * 1000)
    line = report_line(pane.report, now_ms)
    if line is not None:
        parts.append(line)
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
