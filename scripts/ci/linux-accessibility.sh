#!/usr/bin/env bash
set -euo pipefail

# These are test-only dependencies. Run the keyboard driver on an isolated
# display and bus. Do not start Orca or send keystrokes to a user's desktop.
exec xvfb-run -a -s '-screen 0 1600x1080x24' dbus-run-session -- bash -euc '
  orca --disable speech --disable braille &
  reader=$!
  "$1" &
  app=$!
  cleanup() {
    kill "$reader" "$app" 2>/dev/null || true
    for _ in {1..50}; do
      if ! kill -0 "$reader" 2>/dev/null; then break; fi
      sleep .1
    done
    kill -KILL "$reader" 2>/dev/null || true
    wait "$reader" 2>/dev/null || true
  }
  trap cleanup EXIT
  window=$(timeout 45 xdotool search --sync --onlyvisible --name "^Routesmith$" | head -1)
  xdotool windowfocus "$window"
  /usr/bin/python3 "$2" "$window"
  kill -0 "$reader"
' bash "$1" "$(dirname "$0")/linux-accessibility.py"
