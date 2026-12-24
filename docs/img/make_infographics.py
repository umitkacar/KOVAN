#!/usr/bin/env python3
"""Draw the KOVAN documentation infographics.

Run from the repository root:  python3 docs/img/make_infographics.py
Outputs PNG files next to this script. Facts are read from the source tree
(agent manifests, handoff states) or from docs/comparison-data.json, so the
pictures stay in step with the code.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.patches import FancyArrowPatch, FancyBboxPatch  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
OUT = Path(__file__).resolve().parent

# Palette: one honey accent, ink text, warm-grey structure; status colours are
# reserved for states and always carry a text label.
INK = "#1f1d1a"
MUTED = "#6b6560"
LINE = "#c9c2b8"
PAPER = "#fbf8f3"
PANEL = "#f1ebe1"
HONEY = "#c9800f"
HONEY_SOFT = "#f6e3c0"
STATUS = {
    "working": "#2f6fb0",
    "idle": "#7a8a99",
    "done": "#2e8b57",
    "blocked": "#c0392b",
    "unknown": "#9b8f80",
}

plt.rcParams.update({
    "font.family": "DejaVu Sans",
    "font.size": 11,
    "text.color": INK,
    "axes.edgecolor": LINE,
    "figure.facecolor": PAPER,
    "savefig.facecolor": PAPER,
})


def box(ax, x, y, w, h, title, body="", fill=PANEL, edge=LINE, title_color=INK, lw=1.2):
    ax.add_patch(FancyBboxPatch((x, y), w, h, boxstyle="round,pad=0.012,rounding_size=0.018",
                                fc=fill, ec=edge, lw=lw))
    ax.text(x + 0.015, y + h - 0.03, title, ha="left", va="top", fontsize=12.5,
            fontweight="bold", color=title_color)
    if body:
        ax.text(x + 0.015, y + h - 0.075, body, ha="left", va="top", fontsize=10,
                color=MUTED, linespacing=1.45)


def arrow(ax, a, b, label="", color=INK, rad=0.0, label_xy=None):
    ax.add_patch(FancyArrowPatch(a, b, arrowstyle="-|>", mutation_scale=13, lw=1.4,
                                 color=color, connectionstyle=f"arc3,rad={rad}"))
    if label:
        lx, ly = label_xy or ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2 + 0.02)
        ax.text(lx, ly, label, ha="center", va="bottom", fontsize=9.5, color=MUTED)


def canvas(title, subtitle, w=13, h=7.2):
    fig = plt.figure(figsize=(w, h), dpi=150)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(0, 1)
    ax.set_ylim(0, 1)
    ax.axis("off")
    ax.text(0.035, 0.955, title, fontsize=21, fontweight="bold", va="top")
    ax.text(0.035, 0.895, subtitle, fontsize=11.5, color=MUTED, va="top")
    ax.add_patch(plt.Rectangle((0.035, 0.975), 0.06, 0.007, color=HONEY, lw=0))
    return fig, ax


def agents() -> list[str]:
    return sorted(p.stem for p in (ROOT / "src/detect/manifests").glob("*.toml"))


def handoff_states() -> list[str]:
    text = (ROOT / "src/mux/journal.rs").read_text()
    m = re.search(r"enum State \{(.*?)\}", text, re.S)
    return [s.strip().rstrip(",").lower() for s in m.group(1).split("\n") if s.strip()] if m else []


def architecture():
    fig, ax = canvas("How KOVAN works",
                     "Monitor without attaching, or open an interactive terminal on your own server.")
    # Terminal window frame
    ax.add_patch(FancyBboxPatch((0.035, 0.08), 0.56, 0.74, boxstyle="round,pad=0.01,rounding_size=0.02",
                                fc="white", ec=INK, lw=1.6))
    ax.text(0.05, 0.80, "Your terminal window  ·  kovan desk --interactive", fontsize=11, color=MUTED, va="top")
    box(ax, 0.05, 0.11, 0.16, 0.64, "Rail",
        "Groups and agents\nlive state per pane\n\n/  search\nEnter  switch\nF9  rail\nF10  terminal", fill=HONEY_SOFT,
        edge=HONEY)
    box(ax, 0.245, 0.11, 0.33, 0.64, "Attached tmux client",
        "The selected pane, live.\nType here on your own server.\n\nFor a shared workspace,\nrun kovan desk to show\nthe rail on its own.\nNo client attaches.")
    # Right side: sources
    box(ax, 0.66, 0.56, 0.30, 0.25, "Your tmux server",
        "Existing sessions and panes\n(agents, shells, logs).\nKOVAN reads them; it does\nnot move or rename them.")
    box(ax, 0.66, 0.29, 0.30, 0.22, "Detector",
        f"{len(agents())} agent CLIs recognised from\nlocal manifests; pane reports\noverride the screen for 30 s.")
    box(ax, 0.66, 0.08, 0.30, 0.17, "Journal",
        "Handoffs, receipts and history\non local disk; survive restarts.")
    arrow(ax, (0.655, 0.66), (0.585, 0.60), "", rad=0.0)
    ax.text(0.626, 0.665, "attach", ha="center", fontsize=9.5, color=MUTED)
    arrow(ax, (0.655, 0.40), (0.215, 0.40), "state per pane", rad=0.0, label_xy=(0.44, 0.405))
    arrow(ax, (0.575, 0.18), (0.655, 0.16), "", rad=0.0)
    ax.text(0.41, 0.14, "CLI: kovan handoff · accept · history", ha="center", fontsize=9.5, color=MUTED)
    fig.savefig(OUT / "architecture.png")
    plt.close(fig)


def lifecycle():
    states = handoff_states()
    fig, ax = canvas("A handoff has a receipt",
                     "Work moves between panes only by an explicit, journaled step. Nothing is typed into a busy agent.",
                     h=6.4)
    w, h = 0.16, 0.19
    pos = {"pending": (0.13, 0.52), "assigning": (0.40, 0.52), "accepted": (0.67, 0.62),
           "restored": (0.67, 0.30), "cancelled": (0.13, 0.20)}
    desc = {"pending": "proposed by the\nsender; waits", "assigning": "intent saved before\nthe pane changes",
            "accepted": "receiver took it,\nexactly once", "restored": "recorded task copied\ninto an empty pane",
            "cancelled": "withdrawn;\nnever delivered"}
    for s_ in states:
        x, y = pos.get(s_, (0.5, 0.7))
        good = s_ in ("accepted", "restored")
        fill = HONEY_SOFT if s_ in ("pending", "assigning") else ("#e3f1e8" if good else "#f6e1de")
        edge = HONEY if s_ in ("pending", "assigning") else (STATUS["done"] if good else STATUS["blocked"])
        box(ax, x - w / 2, y - h / 2, w, h, s_, desc.get(s_, ""), fill=fill, edge=edge)
    arrow(ax, (0.215, 0.52), (0.315, 0.52), "kovan accept", label_xy=(0.265, 0.53))
    arrow(ax, (0.485, 0.55), (0.585, 0.62), "tmux applied", label_xy=(0.53, 0.61))
    arrow(ax, (0.485, 0.49), (0.585, 0.32), "child of a restore", label_xy=(0.565, 0.43))
    arrow(ax, (0.13, 0.42), (0.13, 0.30), "kovan cancel", label_xy=(0.19, 0.355))
    ax.text(0.13, 0.63, "kovan handoff %FROM %TO", ha="center", fontsize=9.5, color=MUTED)
    ax.text(0.80, 0.48, "kovan restore ID %TO\nstarts a new record\nfrom an earlier one", ha="left", fontsize=9.5, color=MUTED)
    ax.text(0.035, 0.035, "Read the journal: kovan inbox (open items) · kovan history (all, even after shutdown) · "
            "kovan wait %ID --until STATE --timeout-ms N", fontsize=10, color=MUTED)
    fig.savefig(OUT / "handoff-lifecycle.png")
    plt.close(fig)


def glance():
    names = agents()
    fig, ax = canvas("KOVAN at a glance",
                     "A local agent sidebar and task desk for tmux. Open source, local-first, no account or cloud service.",
                     h=7.6)
    # states row
    ax.text(0.035, 0.82, "Every pane gets a state", fontsize=13.5, fontweight="bold", va="top")
    labels = [("WORKING", "working", "agent is busy"), ("IDLE", "idle", "ready for input"),
              ("DONE", "done", "finished, unread"), ("BLOCKED", "blocked", "needs a person"),
              ("UNKNOWN", "unknown", "cannot tell yet")]
    for i, (lab, key, d) in enumerate(labels):
        x = 0.035 + i * 0.19
        ax.add_patch(FancyBboxPatch((x, 0.66), 0.165, 0.1, boxstyle="round,pad=0.008,rounding_size=0.02",
                                    fc="white", ec=STATUS[key], lw=1.8))
        ax.add_patch(plt.Circle((x + 0.022, 0.71), 0.011, color=STATUS[key]))
        ax.text(x + 0.042, 0.725, lab, fontsize=11.5, fontweight="bold", va="center")
        ax.text(x + 0.042, 0.69, d, fontsize=9.5, color=MUTED, va="center")
    # agents
    ax.text(0.035, 0.6, f"{len(names)} agent CLIs recognised out of the box", fontsize=13.5, fontweight="bold", va="top")
    cols = 6
    for i, n in enumerate(names):
        r, c = divmod(i, cols)
        x, y = 0.035 + c * 0.158, 0.535 - r * 0.052
        ax.add_patch(FancyBboxPatch((x, y - 0.018), 0.145, 0.04, boxstyle="round,pad=0.004,rounding_size=0.012",
                                    fc=PANEL, ec=LINE, lw=0.8))
        ax.text(x + 0.0725, y + 0.002, n, ha="center", va="center", fontsize=10)
    # verbs
    y0 = 0.535 - ((len(names) - 1) // cols + 1) * 0.052 - 0.04
    ax.text(0.035, y0, "Work with agents from the keyboard or a script", fontsize=13.5, fontweight="bold", va="top")
    groups = [("See", "desk · list · board · inbox"), ("Coordinate", "handoff · accept · cancel · wait"),
              ("Review", "review --pr · review --staged"), ("Remember", "history · restore · task · lane"),
              ("Reach", "remote HOST · machines · fleet")]
    for i, (g, v) in enumerate(groups):
        x = 0.035 + i * 0.19
        box(ax, x, y0 - 0.17, 0.165, 0.12, g, v.replace(" · ", "\n", 1) if len(v) > 26 else v, fill="white", edge=HONEY)
    fig.savefig(OUT / "kovan-at-a-glance.png")
    plt.close(fig)


def scorecard():
    data_file = ROOT / "docs/comparison-data.json"
    if not data_file.exists():
        return
    data = json.loads(data_file.read_text())
    tools = data.get("tools") or [k for k in data if isinstance(data[k], dict)]
    matrix = data.get("matrix") or {t: data[t] for t in tools}
    cats = data.get("categories") or list(next(iter(matrix.values())).keys())
    pts = {"AB": 2, "A": 1, "B": 1}
    fig, ax = canvas("How KOVAN compares",
                     f"Two checks per category. Desktop excludes mobile interaction. Documented features as of {data.get('date', '')}. KOVAN on a phone: seen 2026-12-24.",
                     w=13, h=7.6)
    n, m = len(cats), len(tools)
    x0, y0, cw, ch = 0.19, 0.76, 0.77 / m, 0.058
    for j, t in enumerate(tools):
        ax.text(x0 + j * cw + cw / 2, y0 + 0.035, t, ha="center", fontsize=11.5, fontweight="bold",
                color=HONEY if t.lower().startswith("kovan") else INK)
    for i, c in enumerate(cats):
        y = y0 - i * ch
        ax.text(x0 - 0.012, y - ch / 2, c, ha="right", va="center", fontsize=11)
        for j, t in enumerate(tools):
            v = matrix[t].get(c, "—")
            p = pts.get(v, 0)
            fill = {2: "#e9c58a", 1: "#f6e3c0", 0: "white"}[p]
            ax.add_patch(plt.Rectangle((x0 + j * cw + 0.004, y - ch + 0.004), cw - 0.008, ch - 0.008,
                                       fc=fill, ec=LINE, lw=0.8))
            ax.text(x0 + j * cw + cw / 2, y - ch / 2, v, ha="center", va="center", fontsize=11,
                    fontweight="bold" if p == 2 else "normal")
    yt = y0 - n * ch - 0.03
    ax.text(x0 - 0.012, yt, "Total (of 20)", ha="right", va="center", fontsize=11.5, fontweight="bold")
    yd = yt - 0.05
    ax.text(x0 - 0.012, yd, "Desktop (of 19)", ha="right", va="center", fontsize=11.5, fontweight="bold")
    for j, t in enumerate(tools):
        tot = sum(pts.get(matrix[t].get(c, "—"), 0) for c in cats)
        # The desktop view drops Interfaces B (mobile client) for every tool.
        desk = tot - (1 if "B" in matrix[t].get("Interfaces", "") else 0)
        for y_, v_, size in ((yt, tot, 14), (yd, desk, 12.5)):
            ax.text(x0 + j * cw + cw / 2, y_, str(v_), ha="center", va="center", fontsize=size, fontweight="bold",
                    color=HONEY if t.lower().startswith("kovan") else INK)
    ax.text(0.035, 0.035, "AB = both checks met (2)   A or B = one check (1)   — = not established from public evidence (0)",
            fontsize=10, color=MUTED)
    fig.savefig(OUT / "comparison-scorecard.png")
    plt.close(fig)


if __name__ == "__main__":
    architecture()
    lifecycle()
    glance()
    scorecard()
    print("written:", sorted(p.name for p in OUT.glob("*.png")))
