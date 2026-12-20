# Synapsis status

Current build: `dist/synapsis.exe`, 11,506,176 bytes, SHA-256
`0f7113c652e4c4182a4e5a1900b6866341e9bb6f21c4f71ab2c1c10a09e7a6c7`
(release build, 2026-12-19).

## What works on the wired Razer Kraken V4 (0x056B)

- Lighting: all 12 Chroma Effects. Static and Off send one frame after the
  first push of a new session; all 11 animated effects stream at 25 fps
  (about 40 ms) from the app over one held HID session. Wave has a
  travelling brightness peak in wire order; Breathing, Reactive and Sweep
  move on every frame.
- Audio and microphone: HID EQ, game/chat, mic EQ, headset mute, sidetone;
  THX V3 Spatial Audio, Bass Boost, normalization, voice clarity, mic voice
  clarity, high-pass, mic preview, noise cancellation, sensitivity and
  normalization; Windows playback/microphone volume and mute. Apply reads
  every written value back.
- Profiles: load writes lighting, HID audio, THX V3, 0x9E/0x1E sync and
  Windows endpoints with read-back. Round-trip checked across app restart
  and simulated detach/attach (snapshot hotplug hook, headset stayed
  plugged). Evidence: `verification/round10-profile-roundtrip.txt`.
- GUI: all 10 pages and the wired/dongle device tabs were checked at
  1280x720 and 1920x1080 with the final build; Apply/read/restore actions
  were pressed and baselines were read back after each close.

## Current checks (final build)

- Unit tests: 107 passed, 0 failed (`cargo test --offline --lib`).
- `--self-check`: 30 passed, 0 failed (exit 0) on the final binary.
- `--watch-check`: 3 passed, 0 failed (exit 0) on the final binary.

## Known limits

- Lighting read-back is the sent frame plus the HID ack; there is no
  lighting GET getter. The LEDs were not watched by a person in Round 10.
- The dongle 0x056C had no linked headset: dongle lighting and audio
  profile paths were not live-tested; they log a failure/skip and change
  nothing.
- Replug was simulated through the documented snapshot hook, not a
  physical unplug. No keyboards, mice, keypads or other Razer models were
  connected for hardware tests.
- No confirmed command for Kraken V4 performance (DPI/polling), idle
  lighting, haptics, power saving, Not Disturb, Quick Effects or
  `customSpatialOutput`; those stay in profiles and load reports SKIPPED.
- Chroma Connect, Razer cloud sync, on-board profile memory and firmware
  update are not implemented.

## Evidence

- Lighting capture: `verification/round10-lighting-capture.txt` plus raw
  logs.
- Profile round-trip: `verification/round10-profile-roundtrip.txt`,
  `verification/round10-profile-run{A,B,C}-*.log`.
- GUI actions: `verification/round10-gui-{1280,1920}-*.log` and
  `screenshots/` (10 page screenshots per resolution plus 21 round10
  action/tab screenshots).
