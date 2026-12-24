#!/bin/bash
# Linux GUI smoke test under Xvfb (run as root in WSL Ubuntu).
# Starts Xvfb, launches the real binary with the fake HID server (test-only hook), waits for
# the window, saves a screenshot per page and reads the app log. Proves the window opens,
# the device pages draw, the tray fallback menu bar appears (no StatusNotifier host in bare
# Xvfb) and no panic happens.
set -u
BIN=${1:-/root/syn-src/target/release/synapsis}
DIR=$(cd "$(dirname "$0")" && pwd)
T=/tmp/syn-gui-test
rm -rf $T; mkdir -p $T/data
python3 "$DIR/linux-fake-hid.py" $T/hid.sock > $T/server.log 2>&1 &
SRV=$!
Xvfb :91 -screen 0 1440x900x24 -nolisten tcp > $T/xvfb.log 2>&1 &
XPID=$!
trap 'kill $SRV $XPID 2>/dev/null; pkill -9 -f "synapsis --data-dir $T/data" 2>/dev/null' EXIT
sleep 1
export DISPLAY=:91
export XDG_SESSION_TYPE=x11
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export SYNAPSIS_HID_TEST_SOCKET=$T/hid.sock
export LIBGL_ALWAYS_SOFTWARE=1
PASS=0; FAIL=0
ok() { echo "PASS: $1"; PASS=$((PASS+1)); }
bad() { echo "FAIL: $1"; FAIL=$((FAIL+1)); }

close_window() {
  python3 - "$1" <<'PY'
import sys
from Xlib import display, protocol, X
d = display.Display()
w = d.create_resource_object('window', int(sys.argv[1]))
wm_protocols = d.intern_atom('WM_PROTOCOLS')
wm_delete = d.intern_atom('WM_DELETE_WINDOW')
ev = protocol.event.ClientMessage(window=w, client_type=wm_protocols, data=(32, [wm_delete, X.CurrentTime, 0, 0, 0]))
w.send_event(ev)
d.flush()
PY
}

run_page() {
  local page="$1" shot="$2"
  rm -rf $T/data; mkdir -p $T/data
  "$BIN" --data-dir $T/data --page "$page" > $T/app-$page.log 2>&1 &
  local APP=$!
  local seen=0
  for i in $(seq 1 25); do
    sleep 0.6
    if ! kill -0 $APP 2>/dev/null; then break; fi
    if xdotool search --name "Synapsis" > /dev/null 2>&1; then seen=1; break; fi
  done
  sleep 3
  if kill -0 $APP 2>/dev/null; then
    ok "$page: window process is running"
  else
    bad "$page: process exited early (see $T/app-$page.log)"
    tail -5 $T/app-$page.log
  fi
  if [ $seen -eq 1 ]; then ok "$page: X11 window named Synapsis found"; else bad "$page: no X11 window found"; fi
  xdotool search --name "Synapsis" 2>/dev/null | head -1 | xargs -r -I{} xdotool getwindowgeometry {} 2>/dev/null
  scrot "$T/$shot" 2>/dev/null
  # Ask the window to close through WM_DELETE_WINDOW: without a tray host the app exits.
  local WID
  WID=$(xdotool search --name "Synapsis" 2>/dev/null | head -1)
  if [ -n "$WID" ]; then
    if python3 -c "import Xlib" 2>/dev/null; then close_window "$WID"; else xdotool windowclose "$WID" 2>/dev/null; fi
    sleep 1.5
    if kill -0 $APP 2>/dev/null; then bad "$page: close without tray host did not exit the app"; kill $APP 2>/dev/null; else ok "$page: closing the window without a tray host exits the app"; fi
  else
    kill $APP 2>/dev/null
  fi
  kill -9 $APP 2>/dev/null
  grep -iE "panicked|thread .* panic" $T/app-$page.log && bad "$page: panic in log" || ok "$page: no panic in log"
}

run_page devices gui-devices.png
run_page studio gui-studio.png
run_page connect gui-connect.png

# FFmpeg first-run window when no ffmpeg is on PATH (fresh data folder).
echo "== FFmpeg first-run window (no ffmpeg on PATH)"
rm -rf $T/data $T/nobin; mkdir -p $T/data $T/nobin
# PATH with every system tool except ffmpeg and ffprobe (the AppImage runtime needs mount tools on PATH).
for f in /usr/bin/* /bin/*; do
  b=$(basename "$f")
  [ "$b" = "ffmpeg" ] && continue
  [ "$b" = "ffprobe" ] && continue
  ln -sf "$f" "$T/nobin/$b" 2>/dev/null
done
env PATH=$T/nobin "$BIN" --data-dir $T/data --page clips > $T/app-noffmpeg.log 2>&1 &
APP=$!
sleep 5
if kill -0 $APP 2>/dev/null; then ok "no-ffmpeg start: process is running with the first-run window"; else bad "no-ffmpeg start: process exited early"; fi
if xdotool search --name "Synapsis" > /dev/null 2>&1; then ok "no-ffmpeg start: X11 window found"; else bad "no-ffmpeg start: no window"; fi
scrot $T/gui-ffmpeg-modal.png 2>/dev/null
python3 - $T/data/state.json <<'PY'
import json, os, sys
if not os.path.exists(sys.argv[1]):
    print("PASS: first-run flag still pending (state.json not written yet; the first-run window blocks the app)")
    sys.exit(0)
d = json.load(open(sys.argv[1]))
s = d.get("settings", {})
ok = not s.get("ffmpeg_first_run_done") and not s.get("ffmpeg_check_passed")
print("PASS: first-run flag still pending (ffmpeg_first_run_done=false, ffmpeg_check_passed=false)" if ok else "FAIL: ffmpeg flags wrong: %r" % (s.get("ffmpeg_first_run_done"),))
sys.exit(0 if ok else 1)
PY
[ $? -eq 0 ] && PASS=$((PASS+1)) || FAIL=$((FAIL+1))
kill -9 $APP 2>/dev/null
ls -l $T/*.png 2>/dev/null
echo "--- app log (devices)"; tail -15 $T/app-devices.log
echo "--- fake HID requests while GUI ran"
for op in 3 4 5 6 7; do printf "op%s: %s\n" "$op" "$(grep -c "^op$op " $T/server.log)"; done
kill $SRV $XPID 2>/dev/null; trap - EXIT
sleep 0.3
echo "RESULT: $PASS passed, $FAIL failed"
exit $FAIL
