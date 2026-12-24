#!/bin/bash
# Linux fake HID test (run as root in WSL Ubuntu).
# Uses the test-only socket hook SYNAPSIS_HID_TEST_SOCKET (never a user feature) so the real
# hidraw code paths run against verification/linux-fake-hid.py:
#   - Kraken V4 wired (1532:056B) and wireless dongle (1532:056C), 64-byte frame-0x02 exchanges
#   - Logitech G502 HERO (046D:C08B) with 6 HID paths, HID++ 2.0 feature/DPI/lighting reads
#   - RedDragon K582RGB V2 (320F:5000), EVision 64-byte vendor reports
#   - one unrelated device that the app must ignore
# Checks: --hid-snapshot-capture, --scan, --probe-devices, and the request counters of the
# fake server. Then runs the GUI under Xvfb (if xvfb-run, scrot and xdotool are installed).
set -u
BIN=${1:-/root/syn-src/target/release/synapsis}
DIR=$(cd "$(dirname "$0")" && pwd)
T=/tmp/syn-fake-hid-test
rm -rf $T; mkdir -p $T
python3 "$DIR/linux-fake-hid.py" $T/hid.sock > $T/server.log 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 0.8
export SYNAPSIS_HID_TEST_SOCKET=$T/hid.sock
PASS=0; FAIL=0
ok() { echo "PASS: $1"; PASS=$((PASS+1)); }
bad() { echo "FAIL: $1"; FAIL=$((FAIL+1)); }

echo "== 1. hid snapshot capture: enumeration + report caps of all interfaces"
OUT=$($BIN --hid-snapshot-capture $T/snap.json 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "12 interfaces, 3 Razer" && ok "snapshot lists 12 interfaces, 3 Razer" || bad "snapshot counts"
cat > $T/check_snap.py <<'EOF'
import json, sys
d = {i["device_path"]: i for i in json.load(open(sys.argv[1]))}
ok = True
def c(name, cond):
    global ok
    print(("PASS: " if cond else "FAIL: ") + name)
    if not cond: ok = False
w = d["/dev/hidraw0"]
c("hidraw0 Kraken V4 wired 1532:056B caps FF14/0001 feature 90",
  w["vendor_id"] == 0x1532 and w["product_id"] == 0x056B and w["usage_page"] == 0xFF14 and w["usage"] == 1 and w["feature_report_len"] == 90)
c("hidraw2 Kraken V4 dongle 1532:056C caps FF14/0001 feature 90",
  d["/dev/hidraw2"]["product_id"] == 0x056C and d["/dev/hidraw2"]["usage_page"] == 0xFF14 and d["/dev/hidraw2"]["feature_report_len"] == 90)
logi = [p for p, i in d.items() if i["vendor_id"] == 0x046D and i["product_id"] == 0xC08B]
c("Logitech G502 HERO 046D:C08B has 6 HID paths", len(logi) == 6)
c("Logitech vendor HID++ path has 20-byte reports",
  any(d[p]["usage_page"] == 0xFF00 and d[p]["input_report_len"] == 20 and d[p]["output_report_len"] == 20 for p in logi))
c("RedDragon K582RGB 320F:5000 EVision path FF1C/0092 64-byte",
  d["/dev/hidraw10"]["vendor_id"] == 0x320F and d["/dev/hidraw10"]["usage_page"] == 0xFF1C and d["/dev/hidraw10"]["usage"] == 0x0092 and d["/dev/hidraw10"]["input_report_len"] == 64)
c("unrelated 1234:5678 stays in the raw scan only", "/dev/hidraw11" in d and d["/dev/hidraw11"]["manufacturer"] == "Other")
sys.exit(0 if ok else 1)
EOF
python3 $T/check_snap.py $T/snap.json
if [ $? -eq 0 ]; then PASS=$((PASS+6)); else FAIL=$((FAIL+1)); fi

echo "== 2. --scan (read-only Razer summary)"
OUT=$($BIN --scan 2>&1); echo "$OUT" | grep -E "HID interfaces total|PID 0x" 
echo "$OUT" | grep -q "HID interfaces total: 12 (Razer: 3)" && echo "$OUT" | grep -q "PID 0x056B" && echo "$OUT" | grep -q "\[2 HID path" && echo "$OUT" | grep -q "PID 0x056C" && echo "$OUT" | grep -q "\[1 HID path" \
  && ok "scan shows Kraken V4 wired (2 paths) and dongle (1 path)" || bad "scan summary"

echo "== 3. --probe-devices (GET commands through the hidraw transport hook)"
if $BIN --probe-devices > $T/probe.log 2>&1; then :; fi
cat $T/probe.log
grep -q "=== Device: .*0x056B ===" $T/probe.log && grep -q "=== Device: .*0x056C ===" $T/probe.log \
  && ok "probe finds wired 056B and wireless 056C" || bad "probe device blocks"
grep -q "\[ANSWER\] link state (cmd 0x20)" $T/probe.log && grep -q "\[ANSWER\] chroma (cmd 0x40)" $T/probe.log && grep -q "\[ANSWER\] brightness (cmd 0x41)" $T/probe.log \
  && ok "Kraken V4 GET answers: link 0x20, chroma 0x40, brightness 0x41" || bad "kraken GET answers"
grep -q "Audio answers: 5 | Mic answers: 4" $T/probe.log && ok "audio (5) and mic (4) GET commands answered" || bad "audio/mic answer counts"
grep -q "Lighting, Audio, Mic, Info" $T/probe.log && ok "probe-driven tabs: Lighting, Audio, Mic, Info" || bad "probe tabs"
grep -q "THX container: unavailable" $T/probe.log && ok "THX container reported unavailable on Linux (Windows-only THX library)" || echo "NOTE: THX line not found in probe output"

echo "== 4. fake server request counters"
sleep 0.3
grep -c "^op7 " $T/server.log | tr -d '\n'; echo " Kraken exchange requests"
grep -q "^op7 " $T/server.log && ok "Kraken 64-byte frames crossed the socket (op 7 exchange)" || bad "no op7 requests"
tail -12 $T/server.log

echo "== 5. GUI under Xvfb with the fake devices (discovery, Logitech HID++, RedDragon EVision, tray fallback)"
if command -v xvfb-run > /dev/null 2>&1 && command -v scrot > /dev/null 2>&1; then
  rm -rf $T/gui-data; mkdir -p $T/gui-data
  cat > $T/gui-run.sh <<EOF
#!/bin/bash
export SYNAPSIS_HID_TEST_SOCKET=$T/hid.sock
$BIN --data-dir $T/gui-data --page devices > $T/gui.log 2>&1 &
APP=\$!
sleep 12
scrot $T/gui-devices.png 2>/dev/null
kill \$APP 2>/dev/null
sleep 1
kill -9 \$APP 2>/dev/null
EOF
  chmod +x $T/gui-run.sh
  xvfb-run -a -s "-screen 0 1440x900x24" $T/gui-run.sh
  ls -l $T/gui-devices.png 2>/dev/null
  grep -iE "panic|error|thread .* panicked" $T/gui.log | head -5
  grep -q "^op3 " $T/server.log && ok "GUI probed the Logitech G502 HERO with real HID++ 2.0 requests (op 3)" || bad "no Logitech HID++ requests from GUI"
  grep -q "^op4 " $T/server.log && ok "GUI read the RedDragon K582RGB V2 through EVision reports (op 4)" || bad "no RedDragon EVision requests from GUI"
  if [ -f $T/gui.log ]; then
    grep -iE "Device found|Logitech|RedDragon|Kraken" $T/gui.log | head -8
  fi
else
  echo "SKIP: xvfb-run or scrot not installed; GUI test not run"
fi

kill $SRV 2>/dev/null; trap - EXIT
sleep 0.2
echo "RESULT: $PASS passed, $FAIL failed"
exit $FAIL
