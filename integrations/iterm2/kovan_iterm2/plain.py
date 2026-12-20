"""One rule for text that leaves KOVAN's JSON and is shown natively (badge, status bar, notification).

UNSAFE matches C0, DEL and C1 controls (ESC, BEL and ST among them), the Unicode line and paragraph separators, and the
invisible format characters a terminal UI must not pass on: direction marks, embeddings, overrides and isolates (they
can reverse the visible order of a line), zero-width space, word joiner, variation selectors, tag characters and the
byte order mark. The Toolbelt views use the same INVISIBLE set. Joiners U+200C and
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
# The views' set (formerly views._INVISIBLE): keep combining marks and joiners, including U+200C and U+200D.
INVISIBLE = re.compile(
    "["
    "\u061c"
    "\u180b-\u180f"
    "\u200b"
    "\u200e\u200f"
    "\u202a-\u202e"
    "\u2060-\u2069"
    "\ufe00-\ufe0f"
    "\ufeff"
    "\U000e0000-\U000e007f"
    "\U000e0100-\U000e01ef"
    "]"
)
UNSAFE = re.compile(f"{CONTROL.pattern}|{INVISIBLE.pattern}")


def drop(text: str) -> str:
    """Remove every UNSAFE character (one-line labels: badge name, status bar)."""
    return UNSAFE.sub("", text)


def spaced(text: str) -> str:
    """Notification text: invisible characters go, controls and separators become a space."""
    return CONTROL.sub(" ", INVISIBLE.sub("", text))
