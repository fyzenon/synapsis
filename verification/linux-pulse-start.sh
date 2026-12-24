#!/bin/bash
# Starts a small dedicated PulseAudio server for the Linux audio endpoint test (WSL).
# It runs as a normal user (synpa) with a null sink and a null source whose descriptions
# look like the Kraken V4 wireless endpoints. Run as root:
#   bash verification/linux-pulse-start.sh
# Then: PULSE_SERVER=unix:/tmp/syn-pulse.sock cargo test --lib pulse_endpoints -- --ignored --nocapture
id synpa > /dev/null 2>&1 || useradd -m synpa
mkdir -p /home/synpa/.config/pulse /tmp/syn-xdg /tmp/syn-pulse-run
chown -R synpa:synpa /tmp/syn-xdg /tmp/syn-pulse-run
cat > /home/synpa/.config/pulse/default.pa <<'EOF'
load-module module-native-protocol-unix auth-anonymous=1 socket=/tmp/syn-pulse.sock
load-module module-null-sink sink_name=KrakenV4Game sink_properties='device.description="Razer Kraken V4 Game"'
load-module module-null-source source_name=KrakenV4Chat source_properties='device.description="Razer Kraken V4 Chat"'
EOF
chown -R synpa:synpa /home/synpa/.config
rm -f /tmp/syn-pulse.sock /tmp/syn-pa.log
su - synpa -c 'env -u PULSE_SERVER -u PULSE_CLIENTCONFIG XDG_RUNTIME_DIR=/tmp/syn-xdg PULSE_RUNTIME_PATH=/tmp/syn-pulse-run pulseaudio --daemonize=no --exit-idle-time=-1 --disallow-exit --log-target=file:/tmp/syn-pa.log > /dev/null 2>&1 &' 2>&1 || true
sleep 2
grep -iE "E:|fail|denied|error|refus" /tmp/syn-pa.log 2>/dev/null | tail -5
PULSE_SERVER=unix:/tmp/syn-pulse.sock pactl info 2>&1 | head -3
PULSE_SERVER=unix:/tmp/syn-pulse.sock pactl list short sinks 2>&1
PULSE_SERVER=unix:/tmp/syn-pulse.sock pactl list short sources 2>&1
