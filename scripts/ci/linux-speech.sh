#!/usr/bin/env bash
# Ubuntu 24.04, disposable non-root user. In addition to linux-accessibility.sh
# install speech-dispatcher-espeak-ng, pulseaudio and pulseaudio-utils.
# Pass the binary built with --features synthetic,custom-protocol.
set -euo pipefail

app=$(realpath "${1:?Pass the synthetic Routesmith executable}")
driver=$(realpath "$(dirname "$0")/linux-accessibility.py")
if [[ ! -x "$app" || $EUID -eq 0 ]] || pgrep -u "$UID" -x orca >/dev/null; then
  echo 'Use a fresh non-root test user with no running Orca session.' >&2
  exit 1
fi

work=$(mktemp -d /tmp/routesmith-speech.XXXXXXXX)
echo "Private test logs and audio in $work"
# A private HOME, runtime directory, display and D-Bus prevent interaction
# with the user's screen reader, desktop and audio server.
exec env -i HOME="$work" XDG_RUNTIME_DIR="$work" PATH=/usr/bin:/bin LANG=C.UTF-8 \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 JSC_useJIT=false \
  xvfb-run -a -s '-screen 0 1600x1080x24' dbus-run-session -- \
  bash -seu -o pipefail -- "$app" "$driver" <<'SESSION'
cd "$HOME"
export PULSE_SERVER="unix:$HOME/pulse.sock" PULSE_SINK=routesmith
export SPEECHD_ADDRESS="unix_socket:$HOME/speech.sock"
cleanup() {
  kill ${app:-} ${reader:-} ${recorder:-} ${speech:-} "$pulse" 2>/dev/null || true
  wait || true
}
ready() {
  for _ in {1..100}; do
    if [[ -S "$1" ]]; then return; fi
    sleep .1
  done
  echo "Missing private socket $1" >&2
  exit 1
}

# -n skips the default PulseAudio config. No microphone or speakers are loaded.
pulseaudio --daemonize=no --use-pid-file=no --exit-idle-time=-1 -n \
  -L "module-native-protocol-unix socket=$HOME/pulse.sock" \
  -L 'module-null-sink sink_name=routesmith rate=22050 channels=1' >pulse.log 2>&1 &
pulse=$!
trap cleanup EXIT
ready "$HOME/pulse.sock"
pactl list short sinks

cp -R /etc/speech-dispatcher config
printf '\nAudioOutputMethod "pulse"\nDefaultModule espeak-ng\nCustomLogFile "protocol" "%s/protocol.log"\n' \
  "$HOME" >> config/speechd.conf
speech-dispatcher -s -t 0 -C "$HOME/config" -l 4 -L "$HOME" -S "$HOME/speech.sock" >speech.log 2>&1 &
speech=$!
ready "$HOME/speech.sock"
orca --enable speech --disable braille --debug-file "$HOME/orca.log" >orca-console.log 2>&1 &
reader=$!
sleep 2
kill -0 "$reader" "$speech"
# Only the disposable preview honors this hook. The ordinary AT-SPI pass
# keeps standard text. Require the preview's computed-style confirmation.
ROUTESMITH_READER_TEXT=150 "$1" 2> "$HOME/preview.log" &
app=$!
window=$(timeout 45 xdotool search --sync --onlyvisible --name '^Routesmith$' | head -1)
xdotool windowfocus "$window"
marker='Verified enlarged preview text and reduced motion'
for _ in {1..150}; do
  if grep -Fq "$marker" "$HOME/preview.log"; then break; fi
  kill -0 "$app"
  sleep .1
done
if ! grep -Fx "$marker" "$HOME/preview.log"; then
  echo 'The offline WebView did not confirm 150% text and reduced motion.' >&2
  tail -n 10 "$HOME/preview.log" >&2
  exit 1
fi
parec --device=routesmith.monitor --raw --format=s16le --rate=22050 --channels=1 > speech.pcm &
recorder=$!
ROUTESMITH_TEST_DISPLAY="$DISPLAY" /usr/bin/python3 "$2" "$window" "$HOME/protocol.log" | tee controls.log
kill -0 "$reader" "$speech" "$app"
kill "$recorder"
wait "$recorder" || true
unset recorder
/usr/bin/python3 - <<'PY'
from array import array
from pathlib import Path

audio = array("h", Path("speech.pcm").read_bytes())
active = sum(abs(sample) > 256 for sample in audio)
if active < 22050:
    raise SystemExit("Less than one second of non-silent PCM")
print(f"Verified {active / 22050:.2f} seconds of non-silent samples, mono 22050 Hz signed 16-bit PCM.")
PY
SESSION
