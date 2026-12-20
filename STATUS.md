# Synapsis status

Current build: `dist/synapsis.exe`, 11,770,880 bytes, SHA-256
`4b3d6214dca8a63fb7b36477dcb12152396472590ab6211b0033acf5d9575990`
(release build, 2026-12-20, Round 13).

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

## Current checks (final build)

- Unit tests: 112 passed, 0 failed (`cargo test`; 2 new Round 13 tests:
  `connection_notifications_default_both_and_old_state_migrates_to_both`,
  `short_device_name_strips_only_the_razer_brand`).
- `--self-check`: 32 passed, 0 failed (exit 0).
- `--watch-check`: 3 passed, 0 failed (exit 0).
- `--probe-devices`: exit 0; wireless dongle 0x056C linked, Lighting / Audio
  / Mic / Info tabs, THX container found.
- Logs: `verification/round13-unit-tests.log`, `round13-self-check.log`,
  `round13-watch-check.log`, `round13-probe.txt`.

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
