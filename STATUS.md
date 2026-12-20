# Synapsis status

Current build: `dist/synapsis.exe`, 11,588,608 bytes, SHA-256
`fd1dabf17dbb790a00bc55002397165cfd2cc360b8f6b820d3571c11c1f3f3f5`
(release build, 2026-12-20, Round 11).

## What works on the wired Razer Kraken V4 (0x056B)

- Lighting: all 12 Chroma Effects. Static sends one frame after the first
  push of a new session; animated effects stream at 25 fps from the app over
  one held HID session. Round 11 capture: Static one frame `#44F08A` x 9,
  Spectrum Cycling 82 frames at 25.00 fps, LED0 `#FF0000`, 280-degree hue span.
- Audio and microphone: HID EQ, game/chat, mic EQ, headset mute, sidetone;
  THX V3 Spatial Audio, Bass Boost, normalization, voice clarity, mic voice
  clarity, high-pass, mic preview, noise cancellation, sensitivity and
  normalization; Windows playback/microphone volume and mute.
- Profiles: load writes lighting, HID audio, THX V3, 0x9E/0x1E sync and
  Windows endpoints with read-back.
- Hotplug: the hidden top-level watcher window registers for HID device
  interface notifications and receives WM_DEVICECHANGE. Detach closes the
  held session and stops the stream; arrival re-reads the device (firmware
  1.6.0.0, serial 862615D33600016) and restores the active profile lighting,
  HID audio and Windows endpoints with no user action.
- Device probe: read-only GET probe per connected Razer device decides the
  visible tabs. Wired 0x056B answered lighting/chroma/brightness, 4 audio and
  4 mic GETs and the THX container -> Lighting, Audio, Mic, Info. Unlinked
  dongle 0x056C got no reply to GET 0x20 -> early stop, only Info.
- Dongle queue: with no linked headset on 0x056C, load/apply keeps every
  setting in the profile, logs and shows which settings wait (Lighting,
  Audio/Mic/THX, with the full list), and fires the queued writes when GET
  0x20 changes to linked. With no real headset the writes send a frame to
  0x056C, fail with no reply, and stay queued.

## Current checks (final build)

- Unit tests: 109 passed, 0 failed (`cargo test --offline --lib`).
- `--self-check`: 32 passed, 0 failed (exit 0).
- `--watch-check`: 3 passed, 0 failed (exit 0).
- `--handle-loop-check`: 300/300 live pushes passed; process handles
  149 before, 149 after, delta 0. GUI open during the run: 1011 before and
  after in the first run; 1010 -> 1011 (+1 transient) in the second run.
- `--probe-devices`: report in `verification/round11-device-probe.txt`.

## Known limits

- Physical unplug/replug was not done by the agent. The final binary was
  tested through its real HID watcher window with documented synthetic
  WM_DEVICECHANGE events and the snapshot enumeration hook while the headset
  stayed plugged. A person must pull the USB cable to see a real event.
- No headset was linked to the 0x056C dongle during the link test: the GET
  0x20 change was produced by the documented `--inject-dongle-link` hook.
  Queued writes fired a TX frame to 0x056C and failed with no reply.
- Lighting read-back is the sent frame plus HID ack; LEDs were not watched
  by eye. No other Razer models were connected, so the probe-driven tab rule
  on other keyboards, mice and headsets is covered by unit tests only.
- The 0x056B probe reports link state `00` (wired); the unlinked dongle gave
  no reply rather than `[00]`. Both are treated as not linked.
- No confirmed command for Kraken V4 performance (DPI/polling), idle
  lighting, haptics, power saving, Not Disturb, Quick Effects or
  `customSpatialOutput`. Chroma Connect, cloud sync, on-board memory and
  firmware update are not implemented.

## Evidence

- Probe report: `verification/round11-device-probe.txt`.
- Hotplug restore log: `verification/round11-hotplug-restore.log`.
- Handle loop: `verification/round11-hotplug-loop-check.log`.
- Dongle queue: `verification/round11-dongle-queue.log`;
  `screenshots/round11-1920x1080-profiles-waiting.png`.
- Lighting capture: `verification/round11-lighting-capture.txt` plus raw logs;
  `screenshots/round11-1280x720-effects-{static,spectrum}.png`.
- Self-check and watch-check logs: `verification/round11-self-check.log`,
  `verification/round11-watch-check.log`.
- GUI: `verification/round11-gui-1280.log`,
  `verification/round11-gui-1920.log`,
  `verification/round11-gui-1920-profiles-dongle.log`;
  `screenshots/round11-*` (10 files).
- Endpoint read-back after close: `verification/round11-endpoints-readback.txt`
  (wired 70%/75% unmuted, dongle 34%/75% unmuted).
