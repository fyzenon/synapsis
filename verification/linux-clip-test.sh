#!/bin/bash
# Linux clips test under Xvfb (run as root in WSL Ubuntu).
# Starts Xvfb with an animated root window (so x11grab sees real motion), then runs the real
# headless clip proof (`synapsis --clip-test`): replay buffer from ffmpeg x11grab -> MPEG-TS
# in RAM -> Save clip -> MP4, plus a manual recording. It also checks the PulseAudio/PipeWire
# game-sound loopback when a dedicated PulseAudio server is running on /tmp/syn-pulse.sock.
set -u
BIN=${1:-/root/syn-src/target/release/synapsis}
T=/tmp/syn-clip-test
rm -rf $T; mkdir -p $T/clips
DISP=:95
Xvfb $DISP -screen 0 1280x720x24 -nolisten tcp > $T/xvfb.log 2>&1 &
XPID=$!
ANIM=""
cleanup() {
  [ -n "$ANIM" ] && kill $ANIM 2>/dev/null
  kill $XPID 2>/dev/null
}
trap cleanup EXIT
sleep 1
cat > $T/anim.py <<'PY'
# Animated root window: draws random colour bars every 80 ms so x11grab sees motion.
import random, time
from Xlib import display, X
d = display.Display()
s = d.screen()
root = s.root
gc = root.create_gc(foreground=s.white_pixel)
w, h = s.width_in_pixels, s.height_in_pixels
random.seed(7)
try:
    while True:
        for _ in range(40):
            x = random.randrange(w); y = random.randrange(h)
            bw = random.randrange(40, 260); bh = random.randrange(20, 160)
            r = random.randrange(256); g = random.randrange(256); b = random.randrange(256)
            gc.change(foreground=(r << 16) | (g << 8) | b)
            root.fill_rectangle(gc, x, y, bw, bh)
        d.sync()
        time.sleep(0.08)
except Exception:
    pass
PY
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET DISPLAY=$DISP python3 $T/anim.py > $T/anim.log 2>&1 &
ANIM=$!
sleep 0.6
PASS=0; FAIL=0
ok() { echo "PASS: $1"; PASS=$((PASS+1)); }
bad() { echo "FAIL: $1"; FAIL=$((FAIL+1)); }
PULSE=""
if [ -S /tmp/syn-pulse.sock ]; then PULSE="PULSE_SERVER=unix:/tmp/syn-pulse.sock"; fi
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET DISPLAY=$DISP $PULSE timeout 110 "$BIN" --clip-test --seconds 7 --record 3 --out $T/clips --no-mic > $T/clip.log 2>&1
RC=$?
echo "clip-test exit code: $RC"
cat $T/clip.log
echo "--- files"
ls -l $T/clips
[ $RC -eq 0 ] && ok "clip-test exits 0" || bad "clip-test exit code $RC"
grep -q "capture backend probed: X11 screen capture" $T/clip.log && ok "capture backend is real X11 screen capture (ffmpeg x11grab + libx264)" || bad "capture backend line"
grep -q "^CLIP: .*\.mp4" $T/clip.log && ok "replay buffer saved a clip from the RAM ring" || bad "no saved clip line"
grep -q "RECORDING: .*\.mp4" $T/clip.log && ok "manual recording produced an MP4" || bad "no recording line"
if [ -n "$PULSE" ]; then
  grep -q "game sound loopback: .*PulseAudio/PipeWire monitor" $T/clip.log && ok "game sound loopback captured through PulseAudio/PipeWire monitor (ffmpeg -f pulse)" || bad "game sound loopback line"
else
  echo "NOTE: no PulseAudio server on /tmp/syn-pulse.sock; game sound loopback not tested"
fi
python3 - $T/clips <<'PY'
import glob, json, os, subprocess, sys
d = sys.argv[1]
clips = sorted(glob.glob(os.path.join(d, "Clip_*.mp4")))
recs = sorted(glob.glob(os.path.join(d, "REC_*.mp4")))
ok = True
def c(msg, cond):
    global ok
    print(("PASS: " if cond else "FAIL: ") + msg)
    if not cond: ok = False
def probe(p):
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration,size:stream=codec_name,width,height", "-of", "json", p], capture_output=True, text=True)
    try:
        j = json.loads(out.stdout)
    except Exception:
        return None
    st = j.get("streams", [{}])[0]
    fm = j.get("format", {})
    return dict(codec=st.get("codec_name"), w=int(st.get("width", 0)), h=int(st.get("height", 0)), dur=float(fm.get("duration", 0)), size=int(fm.get("size", 0)))
c("replay buffer clip file exists (Clip_*.mp4)", len(clips) >= 1)
if clips:
    p = probe(clips[0])
    print("clip probe:", p)
    c("clip decodes as H.264 1920x1080 with a real duration (3..10 s)", bool(p) and p["codec"] == "h264" and p["w"] == 1920 and p["h"] == 1080 and 3.0 <= p["dur"] <= 10.0 and p["size"] > 20000)
c("manual recording file exists (REC_*.mp4)", len(recs) >= 1)
if recs:
    p = probe(recs[0])
    print("recording probe:", p)
    c("recording decodes as H.264 1920x1080 about 3 s", bool(p) and p["codec"] == "h264" and p["w"] == 1920 and p["h"] == 1080 and 2.0 <= p["dur"] <= 6.0 and p["size"] > 10000)
sys.exit(0 if ok else 1)
PY
if [ $? -eq 0 ]; then PASS=$((PASS+4)); else FAIL=$((FAIL+1)); fi
cleanup; trap - EXIT
echo "RESULT: $PASS passed, $FAIL failed"
exit $FAIL
