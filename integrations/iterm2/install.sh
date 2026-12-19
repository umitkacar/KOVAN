#!/bin/sh
# Install the KOVAN iTerm2 front end for this user.
#
#   integrations/iterm2/install.sh [--prefix DIR] [--no-deps] [--dry-run]
#
# 1. A virtual environment at PREFIX/venv (default ~/.local/share/kovan-iterm2) with the iterm2 package; this package
#    is copied from the checkout into it (a real copy, no link), and PREFIX/bin/kovan-iterm2 runs it.
# 2. An iTerm2 AutoLaunch entry, ~/Library/Application Support/iTerm2/Scripts/AutoLaunch/kovan_iterm2.py, that hands
#    over to that environment's Python. iTerm2 passes its own connection settings in the environment, so the hand-over
#    keeps the connection.
# 3. `kovan-iterm2 doctor` at the end.
# --no-deps skips the network install of iterm2: the environment then sees the system Python's packages, for offline
#   machines where iterm2 is already installed.
# Nothing outside PREFIX and the AutoLaunch file is written; an existing AutoLaunch file that this script did not write
# is left alone.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd -P)
PREFIX="${HOME}/.local/share/kovan-iterm2"
DEPS=1
DRY=0
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) [ $# -ge 2 ] || { echo "install.sh: --prefix needs a value" >&2; exit 64; }; PREFIX=$2; shift 2;;
    --no-deps) DEPS=0; shift;;
    --dry-run) DRY=1; shift;;
    -h|--help) sed -n '2,15p' "$0"; exit 0;;
    *) echo "install.sh: unknown option $1" >&2; exit 64;;
  esac
done
case "$PREFIX" in /*) ;; *) echo "install.sh: --prefix must be absolute" >&2; exit 64;; esac

PYTHON=""
for candidate in python3.14 python3.13 python3.12 python3.11 python3; do
  if command -v "$candidate" >/dev/null 2>&1 &&
     "$candidate" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null; then
    PYTHON=$(command -v "$candidate"); break
  fi
done
[ -n "$PYTHON" ] || { echo "install.sh: Python 3.11 or newer is required" >&2; exit 69; }

LAUNCH_DIR="${HOME}/Library/Application Support/iTerm2/Scripts/AutoLaunch"
LAUNCHER="${LAUNCH_DIR}/kovan_iterm2.py"
MARK="# kovan-iterm2 AutoLaunch entry (written by integrations/iterm2/install.sh)"
VENV="${PREFIX}/venv"

run() { if [ "$DRY" = 1 ]; then echo "would run: $*"; else "$@"; fi; }

run mkdir -p "$PREFIX"
[ "$DRY" = 1 ] || chmod 700 "$PREFIX"
if [ "$DEPS" = 1 ]; then
  run "$PYTHON" -m venv "$VENV"
  run "$VENV/bin/python" -m pip install --quiet "iterm2>=2.13"
else
  run "$PYTHON" -m venv --system-site-packages "$VENV"
fi
if [ "$DRY" = 1 ]; then
  echo "would copy: $HERE/kovan_iterm2 into the environment"
  echo "would write: $PREFIX/bin/kovan-iterm2"
else
  SITE=$("$VENV/bin/python" -c 'import sysconfig; print(sysconfig.get_paths()["purelib"])')
  if [ -d "$SITE/kovan_iterm2" ]; then mv "$SITE/kovan_iterm2" "$SITE/.kovan_iterm2.old.$$"; fi
  cp -R "$HERE/kovan_iterm2" "$SITE/kovan_iterm2"
  mkdir -p "$PREFIX/bin"
  printf '#!/bin/sh\nexec "%s" -m kovan_iterm2.cli "$@"\n' "$VENV/bin/python" > "$PREFIX/bin/kovan-iterm2"
  chmod 755 "$PREFIX/bin/kovan-iterm2"
fi

if [ -e "$LAUNCHER" ] && ! grep -qF "$MARK" "$LAUNCHER" 2>/dev/null; then
  echo "install.sh: $LAUNCHER exists and was not written by this script; left unchanged" >&2
elif [ "$DRY" = 1 ]; then
  echo "would write: $LAUNCHER"
else
  mkdir -p "$LAUNCH_DIR"
  tmp=$(mktemp "${LAUNCH_DIR}/.kovan_iterm2.XXXXXX")
  cat > "$tmp" <<EOF
$MARK
import os
import sys

python = "$VENV/bin/python"
if os.access(python, os.X_OK):
    os.execv(python, [python, "-m", "kovan_iterm2.autolaunch"])
sys.exit("kovan-iterm2: $VENV is missing; run integrations/iterm2/install.sh")
EOF
  chmod 600 "$tmp"
  mv -f "$tmp" "$LAUNCHER"
fi

if [ "$DRY" = 1 ]; then
  echo "would run: $VENV/bin/python -m kovan_iterm2.doctor"
else
  "$VENV/bin/python" -m kovan_iterm2.doctor || true
fi
