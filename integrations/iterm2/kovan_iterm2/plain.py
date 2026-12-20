"""One rule for text that leaves KOVAN's JSON and is shown natively (badge, status bar, notification).

UNSAFE matches C0, DEL and C1 controls (ESC, BEL and ST among them), the Unicode line and paragraph separators, and the
invisible format characters a terminal UI must not pass on: direction marks, embeddings, overrides and isolates (they
can reverse the visible order of a line), zero-width space, word joiner and the byte order mark. Joiners U+200C and
U+200D stay, as in views.py, so scripts that need them still read correctly.
"""

from __future__ import annotations

import re

CONTROL = re.compile(
    "["
    "\x00-\x1f\x7f-\x9f"
    "\u2028\u2029"
    "]"
)
INVISIBLE = re.compile(
    "["
    "\u061c"
    "\u200b"
    "\u200e\u200f"
    "\u202a-\u202e"
    "\u2060-\u2069"
    "\ufeff"
    "]"
)
UNSAFE = re.compile(
    "["
    "\x00-\x1f\x7f-\x9f"
    "\u2028\u2029"
    "\u061c"
    "\u200b"
    "\u200e\u200f"
    "\u202a-\u202e"
    "\u2060-\u2069"
    "\ufeff"
    "]"
)


def drop(text: str) -> str:
    """Remove every UNSAFE character (one-line labels: badge name, status bar)."""
    return UNSAFE.sub("", text)


def spaced(text: str) -> str:
    """Notification text: invisible characters go, controls and separators become a space."""
    return CONTROL.sub(" ", INVISIBLE.sub("", text))
