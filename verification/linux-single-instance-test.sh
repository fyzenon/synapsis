#!/bin/bash
# Linux single-instance test (run as root in WSL Ubuntu).
# Without a D-Bus session bus and without a StatusNotifier tray host, a second launch must
# connect to the running instance's lock socket, ask it to open its window, and exit 0.
# Closing the window without a tray host exits the app and releases the lock, so the next
# launch starts normally.
set -u
BIN=${1:-/root/syn-src/target/release/synapsis}
T=/tmp/syn-si-test
rm -rf $T; mkdir -p $T/data $T/run
Xvfb :93 -screen 0 1440x900x24 -nolisten tcp > $T/xvfb.log 2>&1 &
XPID=$!
trap 'kill $XPID 2>/dev/null; pkill -9 -x synapsis 2>/dev/null' EXIT
sleep 1
export DISPLAY=:93
export XDG_SESSION_TYPE=x11
unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS
export XDG_RUNTIME_DIR=$T/run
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

"$BIN" --data-dir $T/data > $T/first.log 2>&1 &
FIRST=$!
SEEN=0
for i in $(seq 1 25); do
  sleep 0.6
  if ! kill -0 $FIRST 2>/dev/null; then break; fi
  if xdotool search --name "Synapsis" >/dev/null 2>&1; then SEEN=1; break; fi
done
[ $SEEN -eq 1 ] && ok "first launch: window opens without a tray host" || bad "first launch: no window"
kill -0 $FIRST 2>/dev/null && ok "first launch: process is running" || bad "first launch: exited early"

# Second launch: must exit 0 at once and report that it opened the running window.
OUT=$(timeout 15 "$BIN" --data-dir $T/data 2>&1); RC=$?
echo "$OUT" > $T/second.log
[ $RC -eq 0 ] && ok "second launch: exits with code 0" || bad "second launch: exit code $RC ($OUT)"
echo "$OUT" | grep -q "already running" && ok "second launch: reports the running instance" || bad "second launch: no 'already running' message ($OUT)"
echo "$OUT" | grep -q "window was opened" && ok "second launch: reports that the window was opened" || bad "second launch: did not report the open request ($OUT)"
kill -0 $FIRST 2>/dev/null && ok "first launch: still running after the second launch" || bad "first launch: died after the second launch"
xdotool search --name "Synapsis" >/dev/null 2>&1 && ok "first launch: window is present after the open request" || bad "first launch: window missing after the open request"

# Close the window through WM_DELETE_WINDOW: without a tray host the owner exits.
WID=$(xdotool search --name "Synapsis" 2>/dev/null | head -1)
if [ -n "$WID" ]; then close_window "$WID"; sleep 1.5; fi
if kill -0 $FIRST 2>/dev/null; then bad "close: window close without tray host did not exit"; kill -9 $FIRST 2>/dev/null; else wait $FIRST; ok "close: window close exits the app and releases the lock"; fi

# After the owner exited, a new launch must become primary again (lock is free).
"$BIN" --data-dir $T/data > $T/third.log 2>&1 &
THIRD=$!
SEEN=0
for i in $(seq 1 25); do
  sleep 0.6
  if ! kill -0 $THIRD 2>/dev/null; then break; fi
  if xdotool search --name "Synapsis" >/dev/null 2>&1; then SEEN=1; break; fi
done
[ $SEEN -eq 1 ] && ok "relaunch after exit: window opens (lock was released)" || bad "relaunch after exit: no window"
kill -9 $THIRD 2>/dev/null

grep -iE "panicked|thread .* panic" $T/first.log $T/second.log $T/third.log && bad "panic in a log" || ok "no panic in logs"
kill $XPID 2>/dev/null; trap - EXIT
echo "RESULT: $PASS passed, $FAIL failed"
exit $FAIL
