#!/usr/bin/env bash
set -euo pipefail

# Keep Orca, its settings and the keyboard driver on a disposable display,
# runtime directory and AT-SPI bus. In particular, never inherit AT_SPI_BUS_ADDRESS.
app=$(realpath "${1:?Pass the synthetic Routesmith executable}")
driver=$(realpath "$(dirname "$0")/linux-accessibility.py")
capture_dir=
if [[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_OS:-} == Linux &&
      ${ROUTESMITH_SMOKE_HOST:-} == github-hosted && ${RUNNER_TEMP:-} == /* ]]; then
  capture_dir=$RUNNER_TEMP
fi
work=$(mktemp -d /tmp/routesmith-atspi.XXXXXXXX)
exec env -i HOME="$work" XDG_RUNTIME_DIR="$work" PATH=/usr/bin:/bin LANG=C.UTF-8 \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 JSC_useJIT=false \
  xvfb-run -a -s '-screen 0 1600x1080x24' dbus-run-session -- bash -euc '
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
  ROUTESMITH_TEST_DISPLAY="$DISPLAY" ROUTESMITH_CAPTURE_DIR="$3" /usr/bin/python3 "$2" "$window"
  kill -0 "$reader"
' bash "$app" "$driver" "$capture_dir"
