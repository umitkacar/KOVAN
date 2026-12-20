#!/bin/sh
# Install the KOVAN iTerm2 front end for this user.
#
#   integrations/iterm2/install.sh [--prefix DIR] [--kovan PATH] [--no-deps] [--dry-run]
#   integrations/iterm2/install.sh --uninstall [--prefix DIR] [--dry-run]
#
# 1. A virtual environment at PREFIX/venv (default ~/.local/share/kovan-iterm2) with iterm2 and its dependencies at
#    the exact versions and hashes of requirements.lock (pip --require-hashes); this package
#    is copied from the checkout into it (a real copy, no link), and PREFIX/bin/kovan-iterm2 runs it.
# 2. An iTerm2 AutoLaunch entry, ~/Library/Application Support/iTerm2/Scripts/AutoLaunch/kovan_iterm2.py, that hands
#    over to that environment's Python. iTerm2 passes its own connection settings in the environment, so the hand-over
#    keeps the connection.
# 3. PREFIX/kovan.path: the kovan this front end uses (--kovan, else the kovan on PATH now). iTerm2 started from the
#    Dock runs AutoLaunch with launchd's PATH, which lacks ~/.local/bin; the record lets the Toolbelt start there.
# 4. `kovan-iterm2 doctor` at the end (its findings are printed; they do not undo the install).
# --no-deps skips the network install of iterm2: the environment then sees the system Python's packages, for offline
#   machines where iterm2 is already installed. Those packages are NOT pinned by requirements.lock: the hash lock covers
#   only the default (network) install.
# Files are written only under PREFIX and as the AutoLaunch file (pip runs without a cache). PREFIX may hold only
# letters, digits, space and / . _ -; a PREFIX, wrapper or launcher that is a symbolic link is refused, and an existing
# AutoLaunch file whose first line is not this script's mark is left alone.
# --uninstall moves this script's AutoLaunch entry and PREFIX to the Trash (~/.Trash on macOS, the XDG Trash on Linux);
#   nothing is deleted, a foreign AutoLaunch file is left alone, and a PREFIX without bin/kovan-iterm2 is refused. The
#   whole PREFIX moves only when install created it (PREFIX/.kovan-iterm2-prefix) and it holds nothing else;
#   otherwise only venv/, bin/kovan-iterm2, kovan.path and the marker move.
set -eu
# Everything this script creates is closed to group and others, whatever the caller's umask (with umask 002 a venv
# would come out group-writable and the next run would refuse its own environment).
umask 077

case "$0" in
  /*) HERE=$(dirname "$0") ;;
  *) HERE="$PWD/$(dirname "$0")" ;;
esac
PREFIX="${HOME}/.local/share/kovan-iterm2"
DEPS=1
KOVAN=""
DRY=0
UNINSTALL=0
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) [ $# -ge 2 ] || { echo "install.sh: --prefix needs a value" >&2; exit 64; }; PREFIX=$2; shift 2;;
    --no-deps) DEPS=0; shift;;
    --dry-run) DRY=1; shift;;
    --uninstall) UNINSTALL=1; shift;;
    --kovan) [ $# -ge 2 ] || { echo "install.sh: --kovan needs a value" >&2; exit 64; }; KOVAN=$2; shift 2;;
    -h|--help) sed -n '2,25p' "$0"; exit 0;;
    *) echo "install.sh: unknown option $1" >&2; exit 64;;
  esac
done
case "$PREFIX" in /*) ;; *) echo "install.sh: --prefix must be absolute" >&2; exit 64;; esac
# The prefix is written into generated shell and Python text: only characters that need no quoting in either.
case "$PREFIX" in *[!A-Za-z0-9/._\ -]*) echo "install.sh: --prefix may hold only letters, digits, space and / . _ -" >&2; exit 64;; esac

if [ "$UNINSTALL" = 1 ]; then
  [ -z "$KOVAN" ] && [ "$DEPS" = 1 ] || { echo "install.sh: --uninstall takes only --prefix and --dry-run" >&2; exit 64; }
  LAUNCHER="${HOME}/Library/Application Support/iTerm2/Scripts/AutoLaunch/kovan_iterm2.py"
  MARK="# kovan-iterm2 AutoLaunch entry (written by integrations/iterm2/install.sh)"
  if [ "$(uname -s)" = Darwin ]; then TRASH="${HOME}/.Trash"; else TRASH="${XDG_DATA_HOME:-$HOME/.local/share}/Trash/files"; fi
  STAMP=$(date -u +%Y%m%dT%H%M%SZ)
  for path in "$PREFIX" "$LAUNCHER" "$TRASH"; do
    if [ -L "$path" ]; then echo "install.sh: $path is a symbolic link; refused" >&2; exit 73; fi
  done
  if [ -e "$PREFIX" ]; then
    if [ ! -O "$PREFIX" ] || [ ! -f "$PREFIX/bin/kovan-iterm2" ]; then
      echo "install.sh: $PREFIX is not a kovan-iterm2 prefix of yours (no bin/kovan-iterm2); refused" >&2; exit 73
    fi
  fi
  moves=""
  if [ -e "$LAUNCHER" ]; then
    if [ "$(head -n 1 "$LAUNCHER" 2>/dev/null)" = "$MARK" ]; then moves=launcher
    else echo "install.sh: $LAUNCHER was not written by this script; left unchanged" >&2; fi
  fi
  # The whole PREFIX only when install created it (marker); in a shared prefix (e.g. ~/.local) only what install wrote.
  PARTS=""
  if [ -e "$PREFIX" ]; then
    # Everything in PREFIX must be install's own for the whole move: a generic prefix install created (~/.local)
    # can later receive other programs' files.
    own=1
    for entry in "$PREFIX"/* "$PREFIX"/.[!.]*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      case "${entry##*/}" in
        venv|kovan.path|.kovan-iterm2-prefix|.kovan-*) ;;
        bin) for b in "$entry"/* "$entry"/.[!.]*; do
               [ -e "$b" ] || [ -L "$b" ] || continue
               [ "${b##*/}" = kovan-iterm2 ] || own=0
             done ;;
        *) own=0 ;;
      esac
    done
    if [ -f "$PREFIX/.kovan-iterm2-prefix" ] && [ "$own" = 1 ]; then moves="$moves prefix"
    else
      moves="$moves parts"
      for part in venv bin/kovan-iterm2 kovan.path .kovan-iterm2-prefix; do
        if [ -L "$PREFIX/$part" ]; then echo "install.sh: $PREFIX/$part is a symbolic link; refused" >&2; exit 73; fi
        [ -e "$PREFIX/$part" ] && PARTS="$PARTS $part"
      done
    fi
  fi
  if [ -z "$moves" ]; then echo "install.sh: nothing to uninstall"; exit 0; fi
  if [ "$DRY" = 1 ]; then
    case "$moves" in *launcher*) echo "would move to the Trash: $LAUNCHER";; esac
    case "$moves" in *prefix*) echo "would move to the Trash: $PREFIX";; esac
    for part in $PARTS; do echo "would move to the Trash: $PREFIX/$part"; done
    exit 0
  fi
  mkdir -p "$TRASH"
  case "$moves" in *launcher*) mv "$LAUNCHER" "$TRASH/kovan_iterm2.py.$STAMP"; echo "moved to the Trash: $LAUNCHER";; esac
  case "$moves" in *prefix*) mv "$PREFIX" "$TRASH/kovan-iterm2.$STAMP"; echo "moved to the Trash: $PREFIX";; esac
  if [ -n "$PARTS" ]; then
    mkdir -p "$TRASH/kovan-iterm2.$STAMP/bin"
    for part in $PARTS; do mv "$PREFIX/$part" "$TRASH/kovan-iterm2.$STAMP/$part"; echo "moved to the Trash: $PREFIX/$part"; done
    rmdir "$PREFIX/bin" 2>/dev/null || true       # only if it is now empty; anything else in PREFIX stays
  fi
  echo "Restart iTerm2 to stop a Toolbelt that is still running."
  exit 0
fi

PYTHON=""
for candidate in python3.14 python3.13 python3.12 python3.11 python3; do
  if command -v "$candidate" >/dev/null 2>&1 &&
     "$candidate" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null; then
    PYTHON=$(command -v "$candidate"); break
  fi
done
[ -n "$PYTHON" ] || { echo "install.sh: Python 3.11 or newer is required" >&2; exit 69; }

# The kovan to record: the one given, else the one on PATH now (absent is allowed: doctor then says so).
if [ -z "$KOVAN" ]; then KOVAN=$(command -v kovan 2>/dev/null || true); fi
if [ -n "$KOVAN" ]; then
  case "$KOVAN" in /*) ;; *) echo "install.sh: --kovan must be absolute" >&2; exit 64;; esac
  case "$KOVAN" in *[!A-Za-z0-9/._\ -]*) echo "install.sh: --kovan may hold only letters, digits, space and / . _ -" >&2; exit 64;; esac
  if [ ! -f "$KOVAN" ] || [ ! -x "$KOVAN" ]; then echo "install.sh: $KOVAN is not an executable file" >&2; exit 66; fi
fi

LAUNCH_DIR="${HOME}/Library/Application Support/iTerm2/Scripts/AutoLaunch"
LAUNCHER="${LAUNCH_DIR}/kovan_iterm2.py"
MARK="# kovan-iterm2 AutoLaunch entry (written by integrations/iterm2/install.sh)"
VENV="${PREFIX}/venv"
WRAPPER="${PREFIX}/bin/kovan-iterm2"

PIN="${PREFIX}/kovan.path"

for path in "$PREFIX" "$PREFIX/bin" "$WRAPPER" "$LAUNCHER" "$PIN" "$VENV" "$VENV/lib64"; do
  if [ -L "$path" ]; then echo "install.sh: $path is a symbolic link; refused" >&2; exit 73; fi
done
# The prefix and the folders the launcher runs code from: each must be yours and closed to group and others, or another
# user could put code where the AutoLaunch entry runs it.
for path in "$PREFIX" "$PREFIX/bin" "$VENV" "$VENV/bin"; do
  [ -e "$path" ] || continue
  if [ ! -O "$path" ]; then echo "install.sh: $path is not owned by you; refused" >&2; exit 73; fi
  if [ -n "$(find "$path" -maxdepth 0 \( -perm -020 -o -perm -002 \) -print)" ]; then
    echo "install.sh: $path can be written by group or others; refused" >&2; exit 73
  fi
done
# The whole environment, not only its top folders: the launcher imports from venv/lib/.../site-packages, so any folder
# or file in it that is not yours, or that group or others can write, is refused (links are not followed).
if [ -d "$VENV" ]; then
  open_entry=$(find "$VENV" \( -type d -o -type f \) \( ! -user "$(id -u)" -o -perm -020 -o -perm -002 \) -print -quit)
  if [ -n "$open_entry" ]; then
    echo "install.sh: $open_entry is not yours or can be written by group or others; refused" >&2; exit 73
  fi
fi

run() { if [ "$DRY" = 1 ]; then echo "would run: $*"; else "$@"; fi; }

if [ ! -e "$PREFIX" ]; then
  run mkdir -p "$PREFIX"
  if [ "$DRY" != 1 ]; then
    chmod 700 "$PREFIX"                            # only a directory this script created
    : > "$PREFIX/.kovan-iterm2-prefix"             # ownership marker: --uninstall may move the whole PREFIX
  fi
fi
# Linux venv creates a lib64 link even with --copies unless a directory exists.
if [ "$(uname -s)" = Linux ]; then run mkdir -p "$VENV/lib64"; fi
if [ "$DEPS" = 1 ]; then
  run "$PYTHON" -m venv --copies "$VENV"
  run "$VENV/bin/python" -m pip install --quiet --no-cache-dir --require-hashes -r "$HERE/requirements.lock"
else
  run "$PYTHON" -m venv --copies --system-site-packages "$VENV"
fi
if [ "$DRY" = 1 ]; then
  echo "would copy: $HERE/kovan_iterm2 into the environment"
  echo "would write: $WRAPPER"
  [ -z "$KOVAN" ] || echo "would write: $PIN ($KOVAN)"
  echo "would write: $LAUNCHER"
  echo "would run: $VENV/bin/python -P -m kovan_iterm2.doctor"
  exit 0
fi

# Stage regular files in their destination directories, also for paths with spaces.
"$VENV/bin/python" -I "$HERE/install_files.py" "$PREFIX" "$LAUNCHER" "$MARK" "$KOVAN"
if ! "$VENV/bin/python" -I -m kovan_iterm2.doctor; then
  echo "install.sh: installed; doctor reported the items above to fix" >&2
fi
