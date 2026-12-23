#!/usr/bin/env bash
# Sourced by the scripts in which a bash under another name plays an agent.
# It also holds what the systems have under different names.
# stand_in FILE...: macOS kills a copy of a system program at its start, because the signature in it is Apple's own.
# Signed anew, the copy runs.
stand_in() {
    local file
    for file; do
        cp /bin/bash "$file"
        if [[ $(uname) == Darwin ]]; then codesign -s - -f "$file" 2>/dev/null; fi
    done
}
# The calendar in milliseconds. The date of macOS knows no %N.
now_ms='python3 -c "import time; print(time.time_ns() // 1000000)"'
# Seconds since the computer was started, sleep included: the clock of the hooks.
up_s() {
    python3 -c 'import sys, time
print(int(time.clock_gettime(time.CLOCK_MONOTONIC_RAW if sys.platform == "darwin" else time.CLOCK_BOOTTIME)))'
}
# apart PROGRAM ARGUMENT...: in a session of its own, without a terminal, and wait for it. macOS has no setsid.
apart='python3 -c "import subprocess, sys; sys.exit(subprocess.run(sys.argv[1:], start_new_session=True, stdin=subprocess.DEVNULL).returncode)"'
