# Synapsis status

Current build: `dist/synapsis.exe`, 11,805,184 bytes, SHA-256
`971fcda137ee3dd90b990c521d6eed3fb3cae2ddb1b5fa4441c7673eb666a56b`
(release build, 2026-12-20, Round 14).

## Round 14 - Razer layout rebuild

- **Fresh captures and spec:** Razer Synapse, Chroma and Cortex were relaunched and
  captured at 1920x1082 on 20 Dec 2026 for the Kraken V4 (22 PNGs in
  `screenshots/razer-study-round14/`). Synapse Dashboard, Kraken V4 Sound (2),
  Enhancement, Mic, Lighting, Power, Demo, Settings, Linked Games, Gamer Room,
  Devices & Modules and Global Shortcuts; Chroma Dashboard (2), Devices &
  Modules, Chroma Apps, Studio, Visualizer, Connect and Sensa; Cortex Launcher.
  Chroma Studio showed the real Wallpaper Engine takeover modal; the Cortex
  Booster tab did not switch on clicks this round (Round 12 Booster capture stays
  the reference); no login or paid prompt appeared. `docs/razer-layout.md` is
  rewritten as the Round 14 build spec. Razer GUI apps were closed afterwards.
- **UI rebuild:** new black app bar (SYNAPSE, LINKED GAMES, detected device tab,
  CHROMA, STUDIO, PERFORMANCE, SETTINGS) over the second header (back/forward/
  refresh, centred title, app grid/gear/avatar and real LIVE/Synapse/game status),
  then the existing left sidebar and the dark `#1c1c1c` 1220 px content column.
  Palette and controls follow the spec: `#101010` cards with 6 px radius, green
  uppercase card headings, 34x16 pill toggles, thin green sliders with a value
  box above the thumb and min/max labels, green pill tabs, green outline choice
  pills. Kraken V4 detail has the device strip (profile block, battery, pill tabs
  SOUND, ENHANCEMENT, MIC, LIGHTING, POWER, DEMO, INFO) with Sound hero and
  Audio Equalizer card, Enhancement card, Mic, BRIGHTNESS/EFFECTS cards, Wireless
  Power Saving and Demo cards. Dashboard shows the device card first then the
  Modules list; Chroma Effects has the effect chooser and Chroma devices card;
  Studio is three panes; Connect has the heading, badge and steps 1-3; Performance
  has the Cortex Booster strip; Linked Games uses a card grid; Settings is a
  single-column section stack. Razer rows this build cannot drive are left out,
  not shown dead. All existing functions stay: audio endpoints, THX, EQ, mic,
  lighting, Chroma takeover notice, connection notices, Razer warning, electrical
  and HID details in INFO, profiles, macros and Driver Lab.
- **Chroma takeover fix:** the device tab strip stays clickable while Wallpaper
  Engine holds lighting; only the Lighting tab body is grayed, so Sound, Mic and
  the other tabs can be opened during takeover.
- **Checks and screenshots:** 112 unit tests, 32 self-check checks, 3 watch-check
  checks and `--probe-devices` exit 0. Fresh screenshots of every page at
  1920x1080 and 1280x720 (18 + 18 PNGs, `screenshots/round14-{1920x1080,
  1280x720}-*.png`): Dashboard, Devices, the 7 Kraken V4 tabs, Linked Games,
  Chroma Effects, Studio, Connect, Performance, Profiles, Macros, Driver Lab,
  Settings. Wallpaper Engine was stopped briefly for clean lighting shots and
  restored through Steam (`-showbrowse`) with its Chroma plugin loaded.
- **Notices proved:** wired connect and disconnect notices proved for all four
  settings with the snapshot + `--inject-device-event` hook
  (`verification/round14-wired-notices.log`): Wired only showed wired disconnect
  and connect; Wireless only showed neither wired notice; Both showed both; None
  showed none. With the real 0x056C dongle the `--inject-dongle-link` hook proved
  wireless connect, disconnect and reconnect for Wireless only and Both, and
  suppressed them for Wired only and None (`verification/round14-dongle-notices.log`).

## Round 13 - what changed

- **Volume on open:** startup, probe, hotplug, dongle queue, profile load and
  read-back never write Windows playback volume, mute, microphone volume or
  mute. Only a user value change (slider / Apply button on Devices Audio or
  Mic) calls the Windows endpoint writers. Proof on the final build:
  `verification/round13-volume-proof.log` - playback 40% unmuted and capture
  75% unmuted before launch, identical after 6.5 s with the app open, no
  Windows audio write line in the log. Baseline restored to 70% / 75%.
- **Short connection notices:** the long wireless "linked/queued" toasts are
  gone. Wired and wireless attach/detach show short in-app notices such as
  `Kraken V4 connected` / `Kraken V4 disconnected` (brand prefix stripped).
  Settings > Connection notifications has four choices: Wired only,
  Wireless only, Both (default), None. Logged as
  `Connection notice: Kraken V4 connected (wireless link, setting Both).`
  Proof: `verification/round13-notifications.log`,
  `screenshots/round13-1920x1080-settings-notifications.png`.
- **Razer app warning:** read-only scan detects Razer Synapse, Chroma and
  Cortex GUI processes. A modal lists the detected apps, says they may
  interfere with Synapsis, and offers Continue (dismiss; nothing changed),
  Close Synapsis (exits Synapsis; Razer apps untouched) and Close App(s)
  (terminates only the detected GUI apps; Razer services are not touched).
  Nothing is closed without a button press. Live proof with Razer Cortex
  started for the test: all three buttons checked, apps closed only by
  Close App(s), services stayed running. Log:
  `verification/round13-razer-warning.log`; screenshot
  `screenshots/round13-1920x1080-razer-warning.png`.
- **Chroma SDK takeover:** read-only detection finds processes that loaded
  RzChromaSDK/Chroma modules or partner `ChromaAppInfo.xml` apps (for
  example `wallpaper64.exe` = Wallpaper Engine). Lighting pages (Effects,
  Studio, Devices Lighting) show a banner `Lighting controlled by
  {app} (Razer Chroma SDK)`, gray out the controls and skip automatic
  lighting writes while the controller runs. Detection is live: controls
  return when the controller stops. Live proof against Wallpaper Engine
  (Joseph's running copy, Chroma SDK on): `screenshots/round13-{1920x1080,
  1280x720}-chroma-wpe-takeover.png`; return and own Chroma Test Client
  takeover: `screenshots/round13-1920x1080-chroma-returned.png`,
  `round13-1920x1080-chroma-test-client-takeover.png`; log:
  `verification/round13-chroma.log`. Wallpaper Engine was briefly stopped
  for the return proof and is restored through Steam (`-showbrowse`) with
  its Chroma plugin loaded.
- **Tray and startup:** close button hides to tray with process still
  running; tray left-click/Open restores the saved window state and page;
  the tray menu has one Open Synapsis and one Exit Synapsis, after which no
  process or tray icon remains; normal and maximized geometry, last page and
  saved position restore on relaunch; Start with Windows registers/removes
  HKCU Run; Start hidden in the tray starts with no visible window (fixed a
  first-frame visibility bug on the final build); a second launch keeps one
  process and brings the existing window to the front. Proof:
  `verification/round13-tray.log`, `verification/round13-start-hidden.log`,
  `screenshots/round13-tray-menu.png`.
- **UI screenshots:** all 11 pages captured fresh on the final build at
  1920x1080 and 1280x720 (`screenshots/round13-{1920x1080,1280x720}-*.png`,
  22 files), including the previously missing Macros, Driver Lab and
  Settings 1280x720 captures, plus the Chroma and Razer proof shots.

## Current checks (final build, Round 14)

- Unit tests: 112 passed, 0 failed (`cargo test --release`).
- `--self-check`: 32 passed, 0 failed (exit 0).
- `--watch-check`: 3 passed, 0 failed (exit 0).
- `--probe-devices`: exit 0; wireless dongle 0x056C linked, Lighting / Audio
  / Mic / Info tabs, THX container found.
- Logs: `verification/round14-unit-tests.log`, `round14-self-check.log`,
  `round14-watch-check.log`, `round14-probe.txt`.

## What works on the Razer Kraken V4 (wireless 0x056C linked; wired 0x056B absent)

- Lighting: all 12 Chroma Effects, Studio custom frames and 9-LED pushes;
  animated effects stream at 25 fps over one held HID session. While a
  Chroma SDK app controls lighting, Synapsis pauses its lighting controls.
- Audio and microphone: HID EQ, game/chat, mic EQ, headset mute, sidetone;
  THX V3 Spatial Audio and enhancements; Windows playback/mic volume and
  mute only on explicit user Apply/slider change.
- Profiles: load writes lighting, HID audio and THX controls (no Windows
  endpoints, no automatic microphone writes); THX speaker-EQ pre-clear fixed
  for the wireless link.
- Hotplug and dongle queue: watcher receives WM_DEVICECHANGE; detach closes
  the held session; arrival restores active profile (no Windows endpoints,
  no mic writes). Dongle queue fires when GET 0x20 becomes linked.
- Tray, single instance, saved window state, Start with Windows and Start
  hidden in the tray.

## Known limits

- Round 14 wired notice proof used the documented `SYNAPSIS_HID_SNAPSHOT`
  snapshot pair and `--inject-device-event`; no wired 0x056B cable was plugged
  in this round. The real 0x056C dongle was used for the wireless proof with
  the documented `--inject-dongle-link` hook (headset power-cycle was not done
  by the agent). Joseph can plug the USB cable in to repeat the wired case on
  live hardware.
- Round 14 screenshots were taken with Wallpaper Engine stopped briefly so the
  lighting pages show their normal controls; the takeover banner/gray-out path
  was verified live earlier in the round (Razer Central warning and WPE
  takeover both appeared). WPE was restored through Steam with Chroma on.
- Real "page returns" Chroma proof used Wallpaper Engine stopped briefly
  (its process was ended and restored through Steam, not launched directly)
  and the synthetic Chroma Test Client; while any controller process is
  running, lighting stays paused. WPE was restored with its Chroma plugin
  loaded before the end of the round.
- Wired Razer Kraken V4 0x056B was not connected this round; wired
  notification and probe paths are covered by shared code and unit tests,
  and the live matrix used the linked wireless 0x056C dongle. Wired
  notifications were not seen live.
- The wireless connect/disconnect notice filter was proven live with the
  documented `dongle-link-hook.txt` check file (Wired only suppressed the
  wireless notice; Both showed `Kraken V4 connected`) plus real startup
  notices. Physical unplug/replug was not done by the agent.
- Razer warning was tested with Razer Cortex and Razer Central GUI processes
  started for the test; services were left running. Close App(s) terminates
  GUI apps only, not services.
- Lighting read-back is the sent frame plus HID ack; LEDs were not watched
  by eye. Chroma SDK app detection is process/module based (partner XML for
  external apps), not a full Chroma Connect bridge; Chroma Connect page is
  still an honest status page. No other Razer models were connected.

## Evidence index (Round 14)

- `docs/razer-layout.md` - Round 14 layout spec from the fresh captures.
- `screenshots/razer-study-round14/` - 22 fresh Razer captures at 1920x1082.
- `screenshots/round14-1920x1080-*.png`, `round14-1280x720-*.png` - 36 fresh
  Synapsis page screenshots.
- `verification/round14-wired-notices.log` - wired notices for all four settings.
- `verification/round14-dongle-notices.log` - wireless notices on the real dongle.
- `verification/round14-unit-tests.log`, `round14-self-check.log`,
  `round14-watch-check.log`, `round14-probe.txt`.

## Evidence index (Round 13)

- `verification/round13-volume-proof.log` - Windows endpoint before/after.
- `verification/round13-notifications.log` - notices and setting filter.
- `verification/round13-razer-warning.log` - detect, Continue, Close
  Synapsis, Close App(s).
- `verification/round13-chroma.log`, `round13-chroma-test-client.out` -
  WPE takeover, test client start/stop, controls return.
- `verification/round13-tray.log`, `round13-start-hidden.log` - tray,
  single instance, state restore, autostart and hidden start.
- `verification/round13-{unit-tests.log,self-check.log,watch-check.log,probe.txt}`
  - final checks.
- `screenshots/round13-*` - 22 page shots plus Chroma, Razer and tray shots.

## Round 15 (2026-12-20): volume bug, one Kraken V4 device, text scale, sidebar

- Volume bug (fixed): every Apply wrote the Windows playback/capture endpoint from the
  saved profile values (`push_audio_key_scoped` / `push_audio_key_result_scoped` /
  `push_audio_key_render_result` called `audio_endpoints::apply_kraken_render` and
  `apply_kraken_capture`). A volume set outside the app was overwritten on the next Apply.
  Apply now writes only the HID/THX setting it is for. Only the playback slider / Mute
  playback toggle write the playback endpoint (`apply_windows_playback_levels`) and only
  the microphone slider / mute toggle write the capture endpoint
  (`apply_windows_capture_levels`). Proof: `verification/round15-volume-proof.log`
  (40% playback / 75% capture unchanged across EQ, THX, mic, lighting push and all 10
  page opens; the mic slider changed capture to 50% and left playback at 40%).
- One Kraken V4 device: wired 0x056B and wireless dongle 0x056C now map to one settings
  key (`canonical_device_key`, det-056B). One device entry and one set of EQ, THX, mic,
  lighting, power and notification settings apply to whichever link is active (the wire
  wins while it is plugged in; the dongle carries the same key when the wire is removed).
  Old det-056C settings migrate to det-056B. The INFO tab lists both links under the one
  device. Identity is the Kraken V4 product family; the headset gives no serial shared
  across both links. Settings are stored in the profile on the PC, not on the headset.
- Mic chime: Windows writes are split so playback changes never open the capture endpoint
  or re-enable the mic; full mic apply still uses the capture endpoint.
- Renames: wrong "Synapse" text changed to "Synapsis"; "Razer Synapse" kept for Razer's
  product. Top-bar and Performance "Synapse open/closed" text removed; the Razer app
  warning, detection, modal and tests stay.
- UI: larger text across the app (theme, widgets, sidebar, top bar, status bar, notices,
  tabs, sliders, cards) and a simpler sidebar (brand, module list, profile selector only).
  Screenshots: `screenshots/round15-{1920x1080,1280x720}-*.png` (38 files).
- Chroma takeover test done with the Chroma Test Client (Wallpaper Engine stayed closed):
  `verification/round15-chroma-test-client.log`.
- Checks: 112 tests pass, self-check 32 pass, watch-check 3 pass, probe exit 0
  (`verification/round15-*.log`). dist/synapsis.exe size 11,823,616 bytes, SHA-256
  b4a97eab1173cc78740095d218ed99bb68486b5edae30f6d66c783bf7eb7f112.
- Gaps that stay: quick effects list, custom mic EQ (0x17 rejected 0x05), lighting/DND
  switch-off command (none), wireless timeout 0xAC (dongle link only, dongle unlinked
  here), Chroma Connect bridge, firmware update.

## Round 16 (2026-12-20): game clipping (Cortex clips)

- New CLIPS page (sidebar item CLIPS, `--page clips`) backed by `src/clipper.rs` and
  `src/app/clips.rs`. Settings live in `UserSettings.clips` (`ClipSettings`).
- Capture: DXGI Desktop Duplication (`ddagrab`) was tried first but on this PC it opens
  output 0 (2560x1440) and delivers no frame, so the engine uses the GDI capture fallback
  (`gdigrab`, 60 fps target, scaled to 1920x1080). Encode: AMD AMF H.264 (`h264_amf`,
  GPU) at 20 Mbps CBR by default, AMF quality preset selectable (speed/balanced/quality),
  CPU fallback x264 optional. The capture engine is a bundled ffmpeg 9.1 essentials
  build in `dist/ffmpeg/` (not committed to git). A pure in-app Media Foundation encoder
  was not built this round.
- Replay buffer: ffmpeg MPEG-TS on stdout is read into a RAM ring sized for the chosen
  bitrate x length (15/30/60/120 s, default 30 s, about 75 MB at 20 Mbps). No disk writes
  while buffering. Save clip (hotkey Ctrl+Alt+C) writes the ring to a temp TS, cuts the
  last N seconds with `-sseof -N` and remuxes to MP4 without re-encoding.
- Manual recording (hotkey Ctrl+Alt+R or buttons) writes a temp TS in the data folder and
  remuxes to `REC_*.mp4` on stop.
- Hotkeys: Ctrl+Alt+C and Ctrl+Alt+R by default, polled with GetAsyncKeyState, editable
  on the CLIPS page.
- Game detection: foreground process name against a built-in known-game list. Buffer
  arms when a known game is in front, or for everything when "Games only" is off. The
  foreground game name shows on the CLIPS page.
- Audio: microphone (Razer Kraken V4 USB - Chat) as an AAC stereo track; mic volume
  control (gain for the clip). Game sound loopback is NOT implemented: no loopback
  capture device exists on this PC (a separate mic track is supported by MP4/AAC).
- CLIPS UI: status tiles, settings card (length, quality, bitrate, mic, buffer, games
  only/everything, hotkeys, save folder, storage cap, notice toggle), clips list with
  real thumbnail (first frame via ffmpeg raw RGB), length, size, resolution, Play, Open
  in folder, Rename, Delete; storage cap deletes oldest clips first; small "CLIP SAVED"
  toast notice.
- Proof (`verification/round16-clip-proof.log`, clips in `verification/clips-test/`):
  buffer 15 s + 3 s -> CLIP Clip_20261220_014204.mp4, 15.00 s, 512,249 bytes, 1920x1080
  H.264 + AAC stereo. Manual recording -> REC_20261220_014212.mp4, 6.07 s, 344,911
  bytes, 1920x1080 H.264 + AAC stereo. CPU: buffer ffmpeg averaged 16.5% of one core
  over the run (73% at startup, 6% at 15 s); manual recording ffmpeg 31.2% of one core;
  whole-system CPU averaged 15%. The screen was static, so bitrate/fps were low.
- Screenshots: screenshots/round16-1920x1080-clips*.png, round16-1280x720-clips*.png.
- Tests: 117 pass (5 new clipper tests), self-check 32, watch-check 3, probe exit 0.
- Still open (not done this round): game-sound loopback audio; DXGI Desktop Duplication
  on this PC; quick effects list; custom mic EQ; lighting/DND switch-off command;
  wireless timeout 0xAC; Chroma Connect bridge; firmware update path; 1280x720
  screenshots from Round 15 not individually reviewed.

## Round 17 (2026-12-20): game sound loopback, capture probe, real-app hotkey test

- Game sound (done): `src/loopback.rs` opens the default Windows playback endpoint in
  WASAPI loopback mode in Rust (shared mode, AUDCLNT_STREAMFLAGS_LOOPBACK), captures the
  32-bit float 48 kHz stereo mix into a RAM ring (about 50 MB at the 130 s cap), writes
  the last N seconds to a temp WAV, and ffmpeg muxes it as AAC track 2 (video 0, mic 1,
  game sound 2). No loopback device is needed.
- Proof with real sound (`verification/round17-clip-proof.log`, `verification/clips-test17/`):
  a 440+880 Hz test tone played through ffplay on the default endpoint. Buffer clip
  `Clip_20261220_015304.mp4`: 9.95 s, 591,565 bytes, 1920x1080, tracks h264 + aac (mic) +
  aac (game). Game track level: mean -22.0 dB, peak -16.0 dB. Mic track: peak -43.5 dB
  (quiet room). Recording `REC_20261220_015312.mp4`: 5.77 s, 474,376 bytes, 3 tracks,
  game track mean -22.0 dB, peak -15.9 dB.
- DXGI Desktop Duplication: ddagrab opens output 0 at 2560x1440 but delivers no frames
  while the Windows session is locked (LockApp.exe is running on this PC; the assistant
  cannot unlock it). Tested ffmpeg 9.1 and 7.1, same result. The engine now probes
  ddagrab once (2 frames) and uses it when it delivers frames; otherwise it uses GDI
  (gdigrab) as a labelled fallback. During this round the probe chose gdigrab.
- Real-app test (no CLI): Synapsis GUI on data dir synapsis-r17, buffer on in
  "Everything" mode (no game window could be put in front while the session is locked,
  so game-name arming was not shown in the GUI). Ctrl+Alt+C pressed in the running app
  saved `Clip_20261220_015648.mp4` (6.4 s, 0.4 MB) and showed the toast
  "CLIP SAVED - Clip saved: Clip_20261220_015648.mp4 (6.4 s, 0.4 MB)"
  (`screenshots/round17-1920x1080-clip-saved-toast.png`). Ctrl+Alt+R started and
  stopped a recording: `REC_20261220_015657.mp4` (3.2 s, 0.2 MB). Rename, Delete, Play
  and Open in folder were not exercised in this run.
- Memory: at the tested settings (10 s, 20 Mbps) the video ring held 0.5 MB during the
  static screen and the game-sound PCM ring held about 3.8 MB per 10 s. At default
  30 s / 20 Mbps the video ring cap is 75 MB and game sound is about 11.5 MB, so about
  87 MB total in RAM.
- Cost during motion was not measured: the session is locked, so no moving content could
  be shown and fps/bitrate/CPU were taken on a static desktop (buffer ffmpeg averaged
  15.7% of one core over the run, 4.7% at 10 s; system CPU averaged 12.2%).
- 1280x720 clips screenshot retaken from a fresh launch: screenshots/round17-1280x720-clips.png.
- ffmpeg at run time: `SYNAPSIS_FFMPEG` env var, else `ffmpeg.exe` in `dist/ffmpeg/`,
  `dist/ffmpeg.exe`, `tools/ffmpeg/ffmpeg.exe` next to the exe, else `tools/ffmpeg` in the
  working folder. Fresh build: run `tools/get-ffmpeg.ps1` (downloads ffmpeg 9.1
  essentials and copies ffmpeg.exe and ffprobe.exe into dist/ffmpeg). dist/ffmpeg is
  gitignored (about 220 MB).
- Tests: 118 pass (1 new loopback WAV test). Self-check/watch-check/probe not rerun.
- Still open: DXGI capture on this PC (blocked by the locked session), cost during
  motion, game-name arming shown in the GUI, Play/Open in folder/Rename/Delete UI clicks
  in this round, quick effects list, custom mic EQ, lighting/DND switch-off command,
  wireless timeout 0xAC, Chroma Connect bridge, firmware update path, remaining Round 15
  1280x720 screenshot review.

## Round 18 (2026-12-20): clip list actions, storage cap, 1280 screenshots, gap review

- Clip actions tested in the running app (real clicks, 1920x1080 window, data dir synapsis-r17,
  buffer on in Everything mode):
  - Play opened the clip through Windows: this PC has no working default .mp4 app, so Windows
    showed the "Select an app to open this .mp4 file" dialog. Evidence:
    screenshots/round18-1920x1080-clip-play-openwith.png. Fix needed later: Play could fall back to
    ffplay when no handler is set.
  - Open in folder opened Explorer at the clips folder with the clip selected
    (round18-1920x1080-clip-open-in-folder.png, explorer PID 21812 started).
  - Rename opened the inline editor, accepted "Clip_renamed_by_test", renamed the file and logged
    "Clip renamed: ...Clip_20261220_020544.mp4 -> ...Clip_renamed_by_test.mp4"
    (round18-1920x1080-clip-rename-edit.png, round18-1920x1080-clip-renamed.png).
  - Delete removed Clip_renamed_by_test.mp4 and logged "Clip deleted: ..." (file count 5 -> 4,
    round18-1920x1080-clip-deleted.png).
  - Storage cap: the cap slider and cap logic now allow 0.01 GB so a test can trigger it. With the
    cap at 0.01 GB (10.24 MB) and 18-19 real clips in Videos\Synapsis\Clips, Save clip now saved
    Clip_20261220_021800.mp4 (0.6 MB), the app logged "Storage cap: removed oldest clip
    REC_20261220_015657.mp4" then "...Clip_20261220_021106.mp4", and the folder went to 18 clips,
    9.861 MB, oldest now Clip_20261220_021108.mp4 (verification/round18-clip-actions.log,
    round18-1920x1080-storage-cap-triggered.png).
  - Bugs found and fixed while testing: failed remuxes could leave 0-byte .mp4 files in the clips
    folder (now mux writes a .part.mp4, checks the size, retries once with a 1 s shorter tail and
    renames on success; list_clips and the cap ignore/remove empty files); two saves in the same
    second could reuse a name (now _2, _3 suffix); cap removals were not logged for hotkey saves
    (now logged).
- Older gaps:
  - Quick effects list: BUILT. The device Lighting tab now has a QUICK EFFECTS row of 12 one-click
    chips (Static, Breathing, Spectrum Cycling, Wave, Reactive, Ripple, Starlight, Fire, Wheel,
    Gradient, Sweep, Morph). Retaken: screenshots/round15-1280x720-device-lighting.png.
  - Custom mic EQ: not built. Kraken V4 rejects write 0x17 / read 0x05 (Round 15 probe). Razer's
    own app exposes only the three mic EQ presets on this model.
  - Lighting / DND switch-off command: not built. No HID command found for sleep lighting, idle
    dim or DND; controls stay profile-only/disabled.
  - Wireless timeout 0xAC: not sent. The command is on the wireless dongle (0x056C) and that dongle
    has no linked headset on this PC.
  - Chroma Connect bridge: not built. Needs the Razer Chroma SDK and third-party Works-with-Chroma
    apps; Synapsis Chroma Connect stays a status page that pauses lighting while a Chroma app runs.
  - Firmware update path: not built. No firmware image or update protocol is available; Razer
    Synapse downloads firmware through Razer's service and sends it over the device's own
    bootloader command, which is not in the captured protocol.
- 1280x720 screenshots from Rounds 15, 16 and 17 viewed. Fixed and retaken:
  - devices.rs had 19 double-encoded "Â·" separators (devices, device-info, device-lighting); now
    proper "·". Retaken: round15-1280x720-devices.png, round15-1280x720-device-info.png,
    round15-1280x720-device-lighting.png.
  - Linked Games top strip clipped "Order" at 1280; the Views/Order controls now wrap left to right.
    Retaken: round15-1280x720-linked.png.
  - Studio shot had a hover tooltip over the top buttons; retaken: round15-1280x720-studio.png.
  - Round 16/17 clips 1280 shots were stale or cut off the page top; retaken from the current build:
    round17-1280x720-clips.png (top of page), round16-1280x720-clips.png,
    round16-1280x720-clips-list.png (SAVED CLIPS section).
- Comparison with the captured Razer pages: docs/round18-comparison.md.
- Checks: cargo test --release 118 passed, 0 failed (verification/round18-unit-tests.log).
  dist/synapsis.exe 12,135,936 bytes, SHA-256 717bffbbe8a9c889361a06a8cd42f051244aaca4f94d4ccbfc93957a1764b9c4.
- Still open: DXGI capture and cost during motion (need the unlocked PC), Play fallback when no
  .mp4 handler exists, and the comparison gaps in docs/round18-comparison.md.
