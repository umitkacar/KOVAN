"""Zoom and Fit for KOVAN's desk in iTerm2, by geometry instead of stepping.

GNOME Terminal keeps the window's pixels and changes the grid when the font changes, so KOVAN sees a new column
count and refits its divider. iTerm2 (AdjustWindowForFontSizeChange) keeps the grid and resizes the window, so the
desk never sees the change. Here the font is set once and the window frame is pinned, which gives iTerm2 the GNOME
behaviour for the desk window only.

Model: a monospace font of size f has cells (a*f, b*f) pixels. In a frame of W x H pixels with chrome (tab list,
margins) c_w, c_h:   cols = floor((W - c_w) / (a*f)),   rows = floor((H - c_h) / (b*f)).
Readings (f, W, cols) at DIFFERENT frames give the linear system  c_w + a*(cols*f) = W,  solved by least squares
(2x2 normal equations). At ONE pinned frame (the desk's case) a and c_w cannot be separated: only
K = (W - c_w)/a is defined, each reading bounds it (cols*f <= K < (cols+1)*f), and the bounds are intersected.
The same for rows, b and c_h. The Fit target is then closed form:
    f* = min((W - c_w) / (a * need_cols), (H - c_h) / (b * need_rows))
where need_cols is the smallest desk width whose right side (total - rail - 1) holds the remote window.
"""
from __future__ import annotations

import math
from dataclasses import dataclass

MIN_FONT = 6
MAX_FONT = 72


@dataclass(frozen=True, slots=True)
class Reading:
    font: float          # points
    width: float         # frame pixels
    height: float
    cols: int
    rows: int


@dataclass(frozen=True, slots=True)
class Axis:
    cell: float          # pixels per cell per font point (a or b)
    chrome: float        # pixels that are not cells (c_w or c_h)

    def cells(self, pixels: float, font: float) -> int:
        return max(0, math.floor((pixels - self.chrome) / (self.cell * font)))

    def font_for(self, pixels: float, cells: int) -> float:
        return (pixels - self.chrome) / (self.cell * cells)


@dataclass(frozen=True, slots=True)
class Model:
    x: Axis
    y: Axis


def _pinned(pixels: float, readings: list[tuple[int, float]]) -> Axis:
    """All readings at one frame: only K = (pixels - chrome) / cell is defined, and each reading bounds it,
    cells*font <= K < (cells+1)*font. Intersect the bounds; the Axis returned is exact for THIS frame (chrome 0)."""
    lo = max(cells * font for cells, font in readings)
    hi = min((cells + 1) * font for cells, font in readings)
    if lo >= hi:
        raise ValueError("readings at one frame disagree (the font or the frame changed between them)")
    k = (lo + hi) / 2
    return Axis(pixels / k, 0.0)


def _solve(points: list[tuple[float, float]]) -> Axis:
    """Least squares for pixels = chrome + cell * u, with u = cells * font (frames that differ)."""
    n = len(points)
    su = sum(u for u, _ in points)
    sp = sum(p for _, p in points)
    suu = sum(u * u for u, _ in points)
    sup = sum(u * p for u, p in points)
    det = n * suu - su * su
    if n < 2 or abs(det) < 1e-9:
        raise ValueError("need two readings with different font sizes or frames")
    cell = (n * sup - su * sp) / det
    chrome = (sp - cell * su) / n
    if cell <= 0:
        raise ValueError("readings give a non-positive cell size")
    return Axis(cell, chrome)


def fit_model(readings: list[Reading]) -> Model:
    if len(readings) < 2 or len({r.font for r in readings}) < 2:
        raise ValueError("need two readings with different font sizes")
    if len({(r.width, r.height) for r in readings}) == 1:
        r0 = readings[0]
        return Model(_pinned(r0.width, [(r.cols, r.font) for r in readings]),
                     _pinned(r0.height, [(r.rows, r.font) for r in readings]))
    x = _solve([(r.cols * r.font, r.width) for r in readings])
    y = _solve([(r.rows * r.font, r.height) for r in readings])
    return Model(x, y)


def rail_width(cols: int) -> int:
    """KOVAN's desk divider as of b071cf6 (src/mux/machines/desk.rs rail_width): cols/3 clamped to 25..44, leaving 3 columns."""
    return min(max(cols // 3, 25), 44, max(cols - 3, 1))


def adaptive_width(cols: int, remote: int | None) -> int:
    """KOVAN's rail when the remote window size is known (src/mux/machines/desk.rs adaptive_width): the usual rail,
    narrowed down to 25 so the right side keeps the remote width plus one separator column."""
    usual = rail_width(cols)
    if remote is None:
        return usual
    return min(usual, max(cols - remote - 1, 25))


def desk_cols_for(remote_cols: int) -> int:
    """Smallest desk width whose right pane (total - adaptive rail - 1) holds remote_cols."""
    total = remote_cols + 1
    while total - adaptive_width(total, remote_cols) - 1 < remote_cols:
        total += 1
    return total


def fit_font(model: Model, width: float, height: float, need_cols: int, need_rows: int) -> int:
    """Largest whole font size whose grid in this frame has at least need_cols x need_rows cells."""
    if need_cols < 1 or need_rows < 1:
        raise ValueError("need a positive grid")
    f = math.floor(min(model.x.font_for(width, need_cols), model.y.font_for(height, need_rows)))
    while f > MIN_FONT and (model.x.cells(width, f) < need_cols or model.y.cells(height, f) < need_rows):
        f -= 1
    if f < MIN_FONT:
        raise ValueError("Widen window or zoom out")
    return min(f, MAX_FONT)


def step(font: float, change: str, default: float) -> float:
    """Cmd+ / Cmd- / Cmd-0 as whole points, inside MIN_FONT..MAX_FONT."""
    if change == "larger":
        return min(math.floor(font) + 1, MAX_FONT)
    if change == "smaller":
        return max(math.ceil(font) - 1, MIN_FONT)
    if change == "reset":
        return default
    raise ValueError(f"unknown change: {change!r}")


def pinned_fit(font: float, cols: int, rows: int, need_cols: int, need_rows: int) -> int:
    """Fit from ONE reading at a pinned frame: K >= cols*font, so any f <= cols*font/need_cols keeps need_cols cells
    (conservative by less than one cell; no second reading, no stepping)."""
    if need_cols < 1 or need_rows < 1 or cols < 1 or rows < 1:
        raise ValueError("need a positive grid")
    f = math.floor(min(cols * font / need_cols, rows * font / need_rows))
    if f < MIN_FONT:
        raise ValueError("Widen window or zoom out")
    return min(f, MAX_FONT)


def reset_size(profile_font: str | None, fallback: float) -> float:
    """Cmd-0 returns to the size of the session's own profile (the font before any session-local override); the
    fallback is used only when that profile cannot be read."""
    if profile_font:
        try:
            return split_font(profile_font)[1]
        except ValueError:
            pass
    return fallback


async def settle(read, changed, timeout: float = 2.0, every: float = 0.05):
    """Poll read() until changed(value) or the timeout; returns the last value. Replaces a fixed sleep: iTerm2 applies a
    font change and its own window resize asynchronously, and a slow machine needs longer than a fast one."""
    import asyncio

    loop = asyncio.get_running_loop()
    end = loop.time() + timeout
    value = await read()
    while not changed(value) and loop.time() < end:
        await asyncio.sleep(every)
        value = await read()
    return value


def split_font(name: str) -> tuple[str, float]:
    """iTerm2 font strings are 'PostScriptName SIZE'."""
    family, _, size = name.rpartition(" ")
    if not family:
        raise ValueError(f"not an iTerm2 font: {name!r}")
    return family, float(size)


async def apply(connection, change: str, default: float | None, need: tuple[int, int] | None = None) -> str:
    """Change the font of the focused session ONLY (a session-local override, never the profile) and pin its window's
    frame, so the grid changes the way it does in GNOME Terminal and KOVAN's desk refits. Never types into a session."""
    import asyncio

    import iterm2

    app = await iterm2.async_get_app(connection)
    window = app.current_terminal_window
    session = window.current_tab.current_session if window and window.current_tab else None
    if session is None:
        raise RuntimeError("no focused iTerm2 session")
    frame = await window.async_get_frame()
    profile = await session.async_get_profile()
    family, font = split_font(profile.normal_font)
    cols, rows = session.grid_size.width, session.grid_size.height
    if change == "fit":
        if need is None:
            raise ValueError("fit needs the grid to hold: --cols N --rows N")
        target = pinned_fit(font, cols, rows, desk_cols_for(need[0]), need[1])
    else:
        if change == "reset" and default is None:
            default = reset_size(await _profile_font(connection, profile), 16.0)
        target = step(font, change, default if default is not None else 16.0)
    custom = iterm2.LocalWriteOnlyProfile()
    custom.set_normal_font(f"{family} {target:g}")
    await session.async_set_profile_properties(custom)
    if target != font:                            # iTerm2 resizes the window to keep the grid: wait for it, not 0.3 s
        await settle(window.async_get_frame, lambda f: (f.size.width, f.size.height) != (frame.size.width, frame.size.height))
    await window.async_set_frame(frame)           # put the frame back, so the grid changes instead of the window
    sid = session.session_id

    async def grid():
        s = (await iterm2.async_get_app(connection)).get_session_by_id(sid)
        return s, (s.grid_size.width, s.grid_size.height) if s else None

    session, _ = await settle(grid, lambda v: v[1] is not None and v[1] != (cols, rows) or target == font)
    return (f"font {font:g} -> {target:g}; grid {cols}x{rows} -> "
            f"{session.grid_size.width}x{session.grid_size.height}; frame kept {frame.size.width:.0f}x{frame.size.height:.0f}")


async def _profile_font(connection, profile) -> str | None:  # pragma: no cover - needs a running iTerm2
    """The Normal Font of the profile the session was started with, without the session-local override."""
    import iterm2

    guid = getattr(profile, "original_guid", None) or getattr(profile, "guid", None)
    if not guid:
        return None
    for partial in await iterm2.PartialProfile.async_query(connection, guids=[guid], properties=["Normal Font"]):
        return partial.normal_font
    return None


def parser():
    import argparse

    p = argparse.ArgumentParser(prog="kovan-iterm2 zoom",
                                description="Zoom the focused iTerm2 session with a fixed window (GNOME behaviour).")
    p.add_argument("change", choices=("larger", "smaller", "reset", "fit"))
    p.add_argument("--default", type=float, default=None,
                   help="font size for reset (default: the size in the session's own profile)")
    p.add_argument("--cols", type=int, help="fit: remote window columns the desk's right side must hold")
    p.add_argument("--rows", type=int, help="fit: remote window rows")
    return p


def main(argv: list[str] | None = None) -> int:
    import sys

    a = parser().parse_args(argv)
    need = (a.cols, a.rows) if a.cols and a.rows else None
    try:
        import iterm2
    except ImportError:
        print("kovan-iterm2: the iterm2 package is missing; run integrations/iterm2/install.sh", file=sys.stderr)
        return 2
    out: list[str] = []

    async def run(connection):
        out.append(await apply(connection, a.change, a.default, need))

    try:
        iterm2.run_until_complete(run)
    except (ValueError, RuntimeError) as exc:
        print(f"kovan-iterm2: {exc}", file=sys.stderr)
        return 2
    print(f"kovan-iterm2: {out[0] if out else 'no answer from iTerm2'}")
    return 0 if out else 1
