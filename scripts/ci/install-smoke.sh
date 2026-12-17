#!/usr/bin/env bash
# Linux installation is limited to disposable hosted jobs. The Mac check
# installs only under a temporary profile, including in the portable kit.
set -euo pipefail

portable=false
if [[ $# -eq 1 && $1 == --portable-mac && $(uname -s) == Darwin && $EUID -ne 0 ]]; then
  portable=true
  RUNNER_OS=macOS
  RUNNER_TEMP=$(cd "$(dirname "$0")/../.." && pwd -P)
  [[ -f "$RUNNER_TEMP/bin/visible-window" && -x "$RUNNER_TEMP/bin/visible-window" ]]
elif [[ $# -ne 0 || ${GITHUB_ACTIONS:-} != true ||
      ( ${GITHUB_EVENT_NAME:-} != workflow_dispatch &&
        ( ${GITHUB_EVENT_NAME:-} != push || ${GITHUB_REF:-} != refs/heads/codex-desktop-verification ) ) ||
      ${ROUTESMITH_SMOKE_HOST:-} != github-hosted || ! -d ${RUNNER_TEMP:-}/installer ||
      ${RUNNER_TEMP:-} != /* || $EUID -eq 0 ]]; then
  echo 'Installation checks require a disposable hosted runner.' >&2
  exit 1
fi

scratch=$RUNNER_TEMP
if $portable; then scratch=$(cd "${TMPDIR:-/tmp}" && pwd -P); fi
if [[ $RUNNER_OS == Linux ]]; then scratch=/tmp; fi
work=$(mktemp -d "$scratch/routesmith-smoke.XXXXXXXX")
profile="$work/Fresh user"
mkdir -p "$profile/Applications" "$profile/tmp"
pid=''
mounted=''
installed=''
stop_desktop() {
  if [[ -n $pid ]]; then
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    pid=''
  fi
}
uninstall() {
  if [[ $installed == macOS ]]; then
    # Only the copy installed beneath the new temporary user directory.
    rm -rf "$profile/Applications/Routesmith.app"
  elif [[ $installed == Linux ]]; then
    sudo apt-get -y purge routesmith
  fi
  installed=''
}
cleanup() {
  stop_desktop
  if [[ -n $mounted ]]; then hdiutil detach "$mounted"; fi
  uninstall
  if $portable; then rm -rf "$work"; fi
}
trap cleanup EXIT

# Keep all user files and the webview isolated. No Actions tokens or user
# configuration are inherited by the application.
launch=(env -i "HOME=$profile" "TMPDIR=$profile/tmp/" "PATH=/usr/bin:/bin:/usr/sbin:/sbin"
        "LANG=en_US.UTF-8" "HTTP_PROXY=http://127.0.0.1:9" "HTTPS_PROXY=http://127.0.0.1:9"
        "NO_PROXY=localhost,127.0.0.1")
shopt -s nullglob
case "$RUNNER_OS" in
  macOS)
    files=("$RUNNER_TEMP"/installer/Routesmith_*_universal.dmg)
    [[ ${#files[@]} -eq 1 && -f ${files[0]} ]]
    hdiutil verify "${files[0]}"
    mkdir "$work/volume"
    hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$work/volume" "${files[0]}"
    mounted="$work/volume"
    app="$profile/Applications/Routesmith.app"
    ditto "$mounted/Routesmith.app" "$app"
    installed=macOS
    hdiutil detach "$mounted"
    mounted=''
    desktop="$app/Contents/MacOS/routesmith-desktop"
    worker="$app/Contents/MacOS/routesmith-worker"
    for binary in "$desktop" "$worker"; do
      [[ -x $binary ]]
      if ! $portable; then
        for arch in arm64 x86_64; do lipo "$binary" -verify_arch "$arch"; done
      fi
    done
    [[ $(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist") == org.routesmith.desktop ]]
    [[ $(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist") == 14.0 ]]
    if $portable; then
      probe="$RUNNER_TEMP/bin/visible-window"
    else
      probe="$work/visible-window"
      xcrun swiftc scripts/ci/visible-window.swift -o "$probe"
    fi
    "${launch[@]}" "CFFIXED_USER_HOME=$profile" "$desktop" &
    pid=$!
    "$probe" "$pid"
    kill -0 "$pid"
    stop_desktop
    data="$profile/Library/Application Support/Routesmith Desktop"
    cache="$profile/Library/Caches/Routesmith Desktop"
    registration="$profile/Library/LaunchAgents/org.routesmith.desktop.daily.plist"
    [[ ! -e $registration && ! -e "$data/device.sqlite" ]]
    "${launch[@]}" "CFFIXED_USER_HOME=$profile" "$worker" --unregister
    echo 'Worker verified absence of a daily registration.'
    ;;
  Linux)
    files=("$RUNNER_TEMP"/installer/Routesmith_*_amd64.deb)
    [[ ${#files[@]} -eq 1 && -f ${files[0]} ]]
    [[ $(dpkg-deb --field "${files[0]}" Package) == routesmith ]]
    [[ $(dpkg-deb --field "${files[0]}" Architecture) == amd64 ]]
    desktop=/usr/bin/routesmith-desktop
    worker=/usr/bin/routesmith-worker
    entry=/usr/share/applications/Routesmith.desktop
    [[ ! -e $desktop && ! -e $worker && ! -e $entry ]]
    if dpkg-query -W routesmith 2>/dev/null; then exit 1; fi
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends xvfb xauth xdotool dbus-x11 desktop-file-utils "${files[0]}"
    installed=Linux
    [[ -x $desktop && -x $worker && -f $entry ]]
    desktop-file-validate "$entry"
    grep -qx 'Exec=routesmith-desktop' "$entry"
    # Ubuntu 24.04's xvfb-run passes the temporary -auth path to Xvfb
    # unquoted. Keep the profile with a space, but use the private parent
    # for X11 and verify the display before starting the installed app.
    "${launch[@]}" TMPDIR="$work" LANG=C.UTF-8 XDG_STATE_HOME="$profile/state" XDG_CACHE_HOME="$profile/cache" \
      XDG_CONFIG_HOME="$profile/config" XDG_RUNTIME_DIR="$work" LIBGL_ALWAYS_SOFTWARE=1 \
      xvfb-run -a -e /dev/stderr -s '-screen 0 1600x1080x24' dbus-run-session -- bash -euc '
        xdotool getdisplaygeometry
        "$1" &
        pid=$!
        stop_desktop() {
          kill -TERM "$pid" 2>/dev/null || true
          wait "$pid" 2>/dev/null || true
        }
        trap stop_desktop EXIT
        for _ in {1..120}; do
          kill -0 "$pid"
          if xdotool search --onlyvisible --all --pid "$pid" --name "^Routesmith$" >/dev/null; then
            sleep 2
            kill -0 "$pid"
            exit 0
          fi
          sleep .25
        done
        echo "No visible Routesmith window appeared" >&2
        exit 1
      ' bash "$desktop"
    data="$profile/state/routesmith-desktop"
    cache="$profile/cache/routesmith-desktop"
    registration="$profile/config/systemd/user/routesmith-desktop.timer"
    ;;
  *) exit 1 ;;
esac
[[ ! -e "$data/device.sqlite" && ! -e $registration ]]

# Harmless fixture files in the private locations. Never create an account.
mkdir -p "$data" "$cache"
for path in "$data/retained.fixture" "$cache/retained.fixture"; do
  (umask 077; set -C; printf 'preserve\n' > "$path")
done
uninstall
[[ ! -e $desktop && ! -e $worker && ! -e $registration ]]
if [[ $RUNNER_OS == Linux ]]; then [[ ! -e $entry ]]; else [[ ! -e $app ]]; fi
grep -qx preserve "$data/retained.fixture"
grep -qx preserve "$cache/retained.fixture"
echo 'Verified installation, visible window, removal and retained private files.'
