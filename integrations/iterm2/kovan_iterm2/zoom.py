"""Zoom and Fit for KOVAN's desk in iTerm2, by geometry instead of stepping.

GNOME Terminal keeps the window's pixels and changes the grid when the font changes, so KOVAN sees a new column
count and refits its divider. iTerm2 (AdjustWindowForFontSizeChange) keeps the grid and resizes the window, so the
desk never sees the change. Here the font is set once and the window frame is pinned, which gives iTerm2 the GNOME
behaviour for the desk window only.

Model: a monospace font of size f has cells (a*f, b*f) pixels. In a frame of W x H pixels with chrome (tab list,
margins) c_w, c_h:   cols = floor((W - c_w) / (a*f)),   rows = floor((H - c_h) / (b*f)).
Readings (f, W, cols) at DIFFERENT frames give the linear system  c_w + a*(cols*f) = W,  solved by least squares
(2x2 normal equations); the floors make each reading an under-estimate by less than one cell, so the cell width is
fitted on (cols + 0.5). At ONE pinned frame (the desk's case) a and c_w cannot be separated: only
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
    """Least squares for pixels = chrome + cell * u, with u = (cells + 0.5) * font (frames that differ)."""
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
    x = _solve([((r.cols + 0.5) * r.font, r.width) for r in readings])
    y = _solve([((r.rows + 0.5) * r.font, r.height) for r in readings])
    return Model(x, y)


def rail_width(cols: int) -> int:
    """KOVAN's desk divider (src/mux/machines/desk.rs rail_width): cols/3 clamped to 25..44, leaving 3 columns."""
    return min(max(cols // 3, 25), 44, max(cols - 3, 1))


def desk_cols_for(remote_cols: int) -> int:
    """Smallest desk width whose right pane (total - rail - 1) holds remote_cols."""
    total = remote_cols + 26
    while total - rail_width(total) - 1 < remote_cols:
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


def split_font(name: str) -> tuple[str, float]:
    """iTerm2 font strings are 'PostScriptName SIZE'."""
    family, _, size = name.rpartition(" ")
    if not family:
        raise ValueError(f"not an iTerm2 font: {name!r}")
    return family, float(size)


async def apply(connection, change: str, default: float, need: tuple[int, int] | None = None) -> str:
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
    family, font = split_font((await session.async_get_profile()).normal_font)
    cols, rows = session.grid_size.width, session.grid_size.height
    if change == "fit":
        if need is None:
            raise ValueError("fit needs the grid to hold: --cols N --rows N")
        target = pinned_fit(font, cols, rows, desk_cols_for(need[0]), need[1])
    else:
        target = step(font, change, default)
    custom = iterm2.LocalWriteOnlyProfile()
    custom.set_normal_font(f"{family} {target:g}")
    await session.async_set_profile_properties(custom)
    await asyncio.sleep(0.3)
    await window.async_set_frame(frame)           # iTerm2 resized the window to keep the grid; put the frame back
    await asyncio.sleep(0.3)
    session = (await iterm2.async_get_app(connection)).get_session_by_id(session.session_id)
    return (f"font {font:g} -> {target:g}; grid {cols}x{rows} -> "
            f"{session.grid_size.width}x{session.grid_size.height}; frame kept {frame.size.width:.0f}x{frame.size.height:.0f}")


def parser():
    import argparse

    p = argparse.ArgumentParser(prog="kovan-iterm2 zoom",
                                description="Zoom the focused iTerm2 session with a fixed window (GNOME behaviour).")
    p.add_argument("change", choices=("larger", "smaller", "reset", "fit"))
    p.add_argument("--default", type=float, default=16.0, help="font size for reset (default 16)")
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
