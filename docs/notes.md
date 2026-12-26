# Synapsis notes

## Round 14 (Razer layout rebuild)

- **Captures:** Razer Synapse, Chroma and Cortex were started for the study and
  captured at 1920x1082 on 20 Dec 2026 for the Kraken V4 (22 PNGs in
  `screenshots/razer-study-round14/`, list in `docs/razer-layout.md`). A Razer
  Central respawn triggered the Synapsis Razer warning during the study; it was
  dismissed with Continue. All Razer GUI apps started for the study were closed;
  the Razer services were left running. Chroma Studio showed the real Wallpaper
  Engine takeover modal; the Cortex Booster tab did not switch on clicks and the
  Round 12 capture stays the reference. No login or paid prompt appeared.
- **Spec:** `docs/razer-layout.md` now describes the Round 14 build: shell
  (34 px black app bar, 42 px header, 220 px sidebar, 1220 px content column),
  palette (`#1c1c1c` background, `#101010` cards, `#262626` borders, `#9a9a9a`
  muted text, green accent), fonts and sizes, card/toggle/slider/tab/pill
  styles, page order (Dashboard, devices, Linked Games, Chroma Effects, Studio,
  Connect, Performance, Profiles, Macros, Driver Lab, Settings), per-page panel
  order and wording, and the list of Razer rows left out because this build
  cannot drive them.
- **UI code:** `theme.rs` holds the palette; `widgets.rs` adds
  `card_heading`, `card_heading_row`, `help_dot`, `section_label`,
  `razer_toggle`, `razer_tabs`, `razer_slider`, `razer_slider_i32` and one green
  toggle/slider/tab look across the app. `mod.rs` draws the two top bars
  (app-bar tabs, device tab opens the device page), the sidebar and the centred
  content area; `dashboard.rs` puts the device card and battery ring above the
  Modules list and keeps CONNECTION and RECENT ACTIVITY. All other pages were
  rebuilt to the spec: `devices.rs`, `effects.rs`, `studio.rs`, `connect.rs`,
  `performance.rs`, `linked.rs`, `settings.rs`, `profiles.rs`, `macros.rs`,
  `driver_lab.rs`. The `DeviceDetailTab` enum and its tests are unchanged; the
  Kraken V4 strip tabs live in `kraken_sub` temp memory and map to the same
  detail views (Sound = Audio, Mic, Lighting, Info, etc.).
- **Takeover fix:** `controls_locked` in `mod.rs` now locks only Effects and
  Studio for a Chroma SDK controller, and `devices.rs` wraps only the Lighting
  tab body in `add_enabled_ui(!locked)`; the device tab strip stays clickable.
- **Notices:** wired notices proved for `wired_only`, `wireless_only`, `both`
  and `off` using the `SYNAPSIS_HID_SNAPSHOT` pair plus
  `--inject-device-event remove|arrive` (`verification/round14-wired-notices.log`).
  Wireless notices proved on the real 0x056C dongle with
  `--inject-dongle-link unlinked|linked` (`verification/round14-dongle-notices.log`):
  `wireless_only` and `both` show connect/disconnect/connect, `wired_only` and
  `off` show none.
- **Checks:** `cargo check --release` clean; `cargo test --release` 112 passed;
  `--self-check` 32 passed; `--watch-check` 3 passed; `--probe-devices` exit 0
  with the 0x056C dongle linked. Logs: `verification/round14-unit-tests.log`,
  `round14-self-check.log`, `round14-watch-check.log`, `round14-probe.txt`.
- **Screenshots:** 18 views at 1920x1080 and 18 at 1280x720
  (`screenshots/round14-{1920x1080,1280x720}-*.png`). Wallpaper Engine was
  stopped briefly for clean lighting shots and restored through Steam
  (`-applaunch 431960 -showbrowse`).
- **Limits:** no wired 0x056B cable was attached (snapshot hook used for the
  wired proof); the wireless proof used the link hook on the real dongle, not a
  headset power-cycle; Cortex Booster tab was not re-captured.

## Round 13 (volume-on-open, notices, Razer warning, Chroma takeover, tray)

### Volume on open

- Windows Core Audio writers live only behind `audio_endpoints::apply_kraken`,
  called from `push_audio_key_result` (user value change / Apply on Audio or
  Mic) and Driver Lab user actions. Startup, read-only probe, hotplug
  restore, dongle queue and profile load use `push_audio_auto_result` or
  `push_audio_profile_result`, which send HID audio/THX only and never call
  Windows endpoint setters. No read-back call writes a value.
- Proof on the final release build (`verification/round13-volume-proof.log`):
  playback set to 40% unmuted and capture left at 75% unmuted, app launched
  fresh (`--page effects`), read after 6.5 s: identical 40% / 75% unmuted,
  no `Windows audio updated` line in the log. Baseline restored to 70% / 75%.

### Connection notifications

- `ConnectionNotify` in `src/core/state.rs`: `WiredOnly` (`wired_only`),
  `WirelessOnly` (`wireless_only`), `Both` (`both`, default), `Off` (`off`,
  label `None`). Old saved state without the field migrates to `Both`.
- `SynapsisApp::device_connection_notice` logs and shows short in-app notices
  (`Kraken V4 connected` / `Kraken V4 disconnected`); `short_device_name`
  strips only the `Razer ` prefix. The long wireless link toast and hotplug
  restore success toast were removed; dongle link transitions and hotplug
  add/remove call the short notice path. Settings has a Connection
  notifications card with four choice chips.
- Live matrix (`verification/round13-notifications.log`): real startup with
  linked dongle logs `Kraken V4 connected (wireless link, setting Both)`;
  clicking `Wired only` saved `wired_only`; `dongle-link-hook.txt=unlinked`
  changed link state with no notice (suppressed); switching to `Both` and
  `linked` produced the notice. This hook is a check helper, not a hardware
  unplug. Wired notifications share the same function and are unit-tested.

### Razer app warning

- `detect_razer_apps` in `src/driver/platform_windows.rs` enumerates GUI
  processes by name (Synapse, Chroma, Cortex, Razer Central; services
  excluded) read-only. The modal re-shows when the detected signature
  changes after Continue. Continue records the dismissed signature and
  changes nothing; Close Synapsis sets `allow_exit` and closes the app only;
  Close App(s) calls `OpenProcess(PROCESS_TERMINATE)` + `TerminateProcess` on
  the detected GUI PIDs only, never services.
- Live proof with Razer Cortex started for the test
  (`verification/round13-razer-warning.log`): Continue logged dismissal with
  apps still running; Close Synapsis exited Synapsis with Razer apps still
  running; Close App(s) closed Razer Cortex, RazerCortex.Shell and Razer
  Central and left Razer services running. Screenshot:
  `screenshots/round13-1920x1080-razer-warning.png`.

### Chroma SDK takeover

- `detect_chroma_sdk_apps` scans processes read-only: a module name
  containing `rzchroma`, `chromasdk` or `ledextensions`, or an executable
  folder with partner `ChromaAppInfo.xml` (title parsed from the XML; WPE's
  `bin` executable picks up the parent XML). Verified live with Wallpaper
  Engine (PID 18724/3284 loading `RzChromaSDK64.dll` and
  `ledextensions64.dll`, title `Wallpaper Engine`) and with the local
  `chroma_test_client` (loads `RzChromaSDK64.dll`, calls `Init` -> 0).
- While `chroma_apps` is non-empty: lighting pages show `Lighting controlled
  by {app} (Razer Chroma SDK)`, controls are wrapped in
  `add_enabled_ui(false)` (Effects, Studio, Devices lighting detail),
  push buttons report the takeover reason, lighting writes are blocked,
  automatic dongle/hotplug lighting is skipped and a running stream stops.
  When the list becomes empty the banner clears, controls return and the
  log records `Chroma SDK controller stopped; Synapsis lighting controls are
  enabled again.`
- Live sequence (`verification/round13-chroma.log`): WPE detected at launch
  and lighting queue skipped with screenshots at 1920 and 1280; WPE stopped
  -> controls enabled; Chroma Test Client started -> `Chroma Test Client`
  detected; test client exited -> controls enabled again (screenshots
  `round13-1920x1080-chroma-{wpe-takeover,returned,test-client-takeover}.png`).
  WPE was restored through Steam with `-showbrowse` so its Chroma plugin
  loaded again; it was not started directly.

### Tray, startup and state

- Tray proofs: WM_CLOSE hides to tray while the process stays; tray
  left-click/Open restores the saved 1600x960 window at (120,50), page
  `profiles`; the tray menu has one Open Synapsis and one Exit Synapsis;
  Exit leaves 0 processes and no tray icon; relaunch restores normal and
  maximized (`maximised=true`) state and last page. Logs:
  `verification/round13-tray.log`, `screenshots/round13-tray-menu.png`.
- Start with Windows toggled HKCU Run `Synapsis` ON/OFF live. Start hidden in
  the tray was found to still show the first frame on this Windows backend
  even with `with_visible(false)`; `SynapsisApp::update` now sends one
  `ViewportCommand::Visible(false)` on the first frame when
  `start_hidden_startup` is set. Retest: hidden launch has no visible
  `Synapsis` window (only the 6x6 winit helper), a second launch keeps 1
  process, logs `Second launch ... brought the existing window to the
  front` and makes the window visible/foreground; settings then restored to
  OFF and the Run value removed. Logs:
  `verification/round13-start-hidden.log`.
- Screenshots: all 11 pages at 1920x1080 and 1280x720 on the final binary
  (`screenshots/round13-{1920x1080,1280x720}-*.png`), including missing
  1280x720 Macros, Driver Lab and Settings.

## Round 12 (top bar removal, wireless fixes, read-only startup)

### Wireless 0x056C write path and THX failure

- The linked Kraken V4 answers on the dongle's vendor HID collection
  `\\?\hid#vid_1532&pid_056c&mi_05&col04#...`, usage `0xFF14:0x0001`,
  report id `0x02`, 64-byte frames with the wireless flag `0x80`. Replies
  come back on the same collection as an input report: `02 02 <seq> 00 00
  00 ...` (status `0x02` = accepted). No different report id, endpoint or
  extra command is needed; `GET 0x20` link state is read on the same
  collection.
- The old "queued 0x056C writes did not complete" error was not a missing
  ack. The HID writes acked (`status 0x02`) and read back; the failure was
  `SetRenderSpatialProcessing returned false` in the THX V3 DLL. That one
  error failed the whole Audio/Mic/THX bundle and kept the queue.
- Cause: the THX DLL refuses to turn Spatial Audio on while Kraken V4
  firmware speaker EQ (HID GET `0x1E`) is on. Failure log: GET `0x1E` data
  `01`; success log: `00`. Fix: before spatial-on apply, write HID `0x9E=0`
  and verify GET `0x1E=0`, apply THX, then restore `0x9E` to the profile
  value. THX V3 returns only a bool, not an error code.
- Wireless THX container: `{DCF223DC-E412-5016-9F6D-F977CF00C37F}`; render
  endpoint `{0.0.0.00000000}.{b90f32ab-08fb-45d7-9b12-9a187e734451}`
  (Speakers (Razer Kraken V4 - Game)); capture endpoint
  `{0.0.1.00000000}.{3e818c7c-a842-474f-83aa-a81e1a714af8}`
  (Microphone (Razer Kraken V4 - Chat)). The same THX DLL accepts the
  wireless container; no wired-only limit.
- Startup with 0x1E on: pre-clear verified, THX playback controls applied
  and read back, final GET `0x1E=0`, 3 playback HID reports acked/read back,
  no warning. Manual Apply on the Audio tab (user action) writes all 7 HID
  reports plus full THX capture/render and Windows endpoints, all accepted
  and read back. Evidence: `verification/round12-wireless-fix.log`.

### Microphone stays untouched until a user action

- Old automatic startup probe and dongle queue touched the microphone: the
  probe read THX (which binds the capture device), the queue sent HID mic
  EQ/sidetone/mic mute writes and THX capture setters
  (`SetCaptureDevice`, noise cancellation, range/normalization), and the
  full profile path wrote the Windows capture endpoint `SetMute(false)`.
- Now the probe finds the THX container from Windows endpoints only (no THX
  DLL/capture call). The automatic dongle queue and hotplug restore use
  `apply_kraken64_audio_no_mic` (EQ, game/chat, wireless timeout: 3 HID
  reports) plus `apply_kraken_thx_render_only` (`DeviceInitialize` only;
  render setters only, no `SetCaptureDevice`, no capture setters, no
  Windows endpoints) and the HID `0x9E/0x1E` sync. `--self-check` is
  simulated only.
- Only Apply buttons, Profile Load, Driver Lab ApplyAudio and Read from
  headset use the full HID/THX/capture path. Evidence:
  `verification/round12-mic-no-startup.log`: with the capture endpoint muted
  before launch it stays muted, `active=0`, no capture session becomes
  active, the Windows microphone privacy registry has no Synapsis entry,
  and the same holds around `--probe-devices` and `--self-check`. Endpoint
  restored to its original unmuted state after the test.

## Round 11 (hotplug, dongle queue, device probe)

### Hotplug

- `DeviceWatcher` in `src/driver/platform_windows.rs` creates a hidden
  top-level window (not shown, no taskbar button) and registers it with
  `RegisterDeviceNotificationW` for `GUID_DEVINTERFACE_HID`. A message-only
  window is not a top-level window, so Round 11 moved the watcher window from
  `HWND_MESSAGE` to a hidden top-level window. It receives WM_DEVICECHANGE:
  DBT_DEVICEARRIVAL and DBT_DEVICEREMOVECOMPLETE from the registered HID
  interface class, plus node-change broadcasts.
- On an event, `App::update` calls `hotplug_refresh`, which rescans HID
  interfaces and rebuilds the device list. Removed devices close their held
  `KrakenSession` handle and stop any stream (`Hotplug (...): ... detached.
  Held HID session closed and stream stopped safely.`). Added devices run
  `restore_wired_device_after_arrival`: query device info, push active
  profile lighting, apply HID audio + THX, and log `Hotplug restore ...`.
- Check hook: `--inject-device-event arrive|remove` posts the real
  WM_DEVICECHANGE message to the watcher window. Combined with
  `SYNAPSIS_HID_SNAPSHOT`, it changes the enumerated device set without
  unplugging hardware. `--watch-check` verifies both messages reach the
  window.
- Loop test: `--handle-loop-check` opens, pushes Static, and closes the real
  wired vendor collection (`usage 0xFF14:0x0001`) 300 times in live mode. It
  counts process handles with `GetProcessHandleCount` before and after and
  fails on any push error or handle increase. Result: 300/300 pushes, 149 ->
  149 handles (delta 0).

### Dongle link state and queue

- Link state comes from GET command `0x20` (wireless flag `0x80`):
  `data[0] = 0x01` means linked; `0x00` or no reply means not linked. The
  wired 0x056B answers `00`; the unlinked 0x056C gives no reply.
- When a dongle lighting or audio/mic/THX write fails as "no linked
  headset", the app keeps the values in the active profile, logs the full
  waiting settings list, shows a toast and device report line, and adds the
  category to `dongle_pending`.
- Every 10 seconds while the dongle is present, a worker reads GET `0x20`.
  On a change from not linked to linked, `apply_dongle_when_linked` fires the
  queued lighting and audio/THX writes. If a write fails, the queue is kept
  for the next link change.
- `--inject-dongle-link linked|unlinked|real` writes or removes
  `<data-dir>/dongle-link-hook.txt`. This is a documented check hook; normal
  use has no hook file and the app uses GET `0x20` only.

### Device probe

- `--probe-devices` scans HID interfaces, picks each connected Razer PID's
  best collection (vendor usage `0xFF14:0x0001`, else the largest feature
  report), and runs `probe_device_readonly`. It uses safe GET commands only:
  link `0x20`, firmware `0x02`, chroma `0x40`, brightness `0x41`, EQ preset
  `0x13`, EQ bands `0x15`, speaker EQ status `0x1E`, game/chat `0xE5`, mic
  EQ `0x16`, headset mic mute `0x55`, sidetone enable `0x18`, sidetone level
  `0x19`, battery `0x21`, plus wireless timeout `0xAC` on the wireless flag.
  THX container comes from `thx::read_kraken_thx`. A dongle with no link
  (`0x20` not `01`) stops before headset-addressed probes.
- `DeviceProbe` stores the answers and `visible_detail_tabs_with_probe`
  derives tabs: Lighting only if lighting/chroma answered; Audio if audio
  answers exist; Mic if mic answers exist; Performance/Controls only as a
  hint for non-k64 keyboards/mice; Info always last and is the fallback.
  When no probe ran (snapshot hook or no live transport) the old
  known-model `visible_detail_tabs` is used as a hint.
- Round 11 connected devices:
  - `Razer Kraken V4 (Wired)` 0x056B, `\\?\hid#vid_1532&pid_056b&mi_05&col04...`:
    GET 0x20 `00`; firmware `01 06`; chroma `04`; brightness `FF`; EQ
    preset `07`; EQ bands `01 02 01 FE 00 02 03 01 01 FF`; speaker EQ
    status `01`; game/chat `0A`; mic EQ `01`; mic mute `00`; sidetone
    enable `00`; sidetone level `08`; battery `64` (100%). 4 audio and 4
    mic GETs answered. THX `{6B511AE0-A04A-5511-BA7E-069DF575B834}`.
    Tabs: Lighting, Audio, Mic, Info.
  - `Razer Kraken V4` 0x056C, `\\?\hid#vid_1532&pid_056c&mi_05&col04...`:
    GET 0x20 no reply (no linked headset); early stop. THX
    `{DCF223DC-E412-5016-9F6D-F977CF00C37F}`. Tabs: Info only.

## Round 15 notes (2026-12-20)

- Volume bug cause: Apply on Sound/Enhancement/Power/Demo/Mic called the Windows endpoint
  writers with saved profile values (master_volume, mic_volume). Removed from Apply; new
  apply_windows_playback_levels / apply_windows_capture_levels are called only from the
  volume slider and mute toggle handlers. See verification/round15-volume-proof.log.
- One headset, two links: canonical_device_key maps 0x056C to det-056B. listed_devices()
  shows one card per settings key. Kraken V4 has no serial shared across wire and dongle;
  pairing is by product family. Settings live in the profile JSON, not on the headset.
- Mic chime: playback apply never calls SetCaptureDevice or opens the capture endpoint.
- Chroma takeover test this round used the Chroma Test Client, not Wallpaper Engine.
- Text scale +15%: theme.rs, widgets.rs, sidebar, top bar, status bar, notices, tabs.
- Screenshots: screenshots/round15-1920x1080-*.png, screenshots/round15-1280x720-*.png.

## Round 16 notes (2026-12-20)

- Game clipping engine: src/clipper.rs (ffmpeg child processes, RAM ring, hotkeys,
  foreground game detection, storage cap, probes) and src/app/clips.rs (CLIPS page).
- ddagrab opens output 0 but yields no frame on this PC; gdigrab + h264_amf works and
  was used for the proof clips.
- ffmpeg lives in dist/ffmpeg (gitignored); SYNAPSIS_FFMPEG overrides the path.
- Audio: mic AAC track only; game-sound loopback is not available on this machine.
- Proof: verification/round16-clip-proof.log; clips in verification/clips-test/.

## Round 17 notes (2026-12-20)

- WASAPI loopback capture lives in src/loopback.rs (default render endpoint, shared mode,
  AUDCLNT_STREAMFLAGS_LOOPBACK, 32-bit float stereo 48 kHz into a RAM ring). ffmpeg muxes
  the WAV as AAC track 2 next to mic track 1 and video track 0.
- Capture backend: ddagrab is probed once (2 frames in 5 s); on this PC the desktop session
  is locked (LockApp.exe), so DXGI duplication returns no frame and the GDI fallback is used.
- Proof: verification/round17-clip-proof.log + verification/clips-test17/.

## Round 30 notes (2026-12-23, v0.9.0)

- Single instance: `src/single_instance.rs` holds only the shared `Local\Synapsis.SingleInstance` mutex; no env override. On a conflict `tray::signal_existing_open()` posts `WM_LBUTTONUP` to the first instance tray window (`SynapsisTrayWindow`, class title `Synapsis Tray`) and retries until it exists.
- Tray hide/show: `tray::set_main_window_cloaked` (DWMWA_CLOAK = 13, in process, UI thread) replaces Visible(false)/Minimized/SW_HIDE. Cloaked WS_VISIBLE window idles at 0 CPU; SW_HIDE spun one core at 100%. Open: uncloak, Minimized(false), Visible(true), OuterPosition only when a saved or measured place exists, Maximized(true) when saved, Focus.
- Ghost window cause: old hide set WS_EX_TOOLWINDOW + ITaskbarList::DeleteTab + SW_MINIMIZE; minimized window at (-32000,-32000) 160x28 is the mini title bar seen at the bottom-left corner above the taskbar.
- RedDragon per-key page: RD_OTHER_* chips and notes removed; canvas draws the 104 keys of `rd_key_layout()`; `RD_UNUSED_LEDS` is test-only.

## Round 31 notes (2026-12-23, v0.9.1)

- Audit fixes: single-instance acquire loops on the mutex (Launch::Primary / Launch::Existing { asked }); if the running app exits while a second launch waits (tray Exit, update restart), the second launch takes the mutex and starts. Log line says "asked it to open its window" only when the tray window took the request.
- capture_window_geometry returns early while minimized so a maximized window keeps maximised=true through minimize -> X -> tray Open.
- tray::main_window_hwnd caches the main HWND once (AtomicIsize) for set_main_window_cloaked; comments in main.rs native_options and the hide branch match the cloak behaviour.

## Round 32 notes (2026-12-23, v0.9.2)

- Firmware facts (raw EVision probe on the real 320F:5000 board, collection COL04): no per-key animation, offset or speed in stored lighting; modes 1–18 are whole-keyboard effects with one header colour, mode 20 is static per-key (0x10/0x11). Live colours command 0x12 accepted (384 bytes = 128 entries, 7 x 56-byte packets at offsets 0..336, status 0; 33 frames in 4 s, 94 frames in 2 s, 47 frames in 1 s with the board in mode 20); 0x13 end status 0; flash header/colours/table unchanged. Reading 0x12 returns zeros.
- Key table: 128 entries (384 bytes at 0xC0); entries 126 = 020258 Keypad Enter, 127 = 020285 Keypad Comma. `reddragon_read_live_table` reads all 128 into `live_table`; `keys_table` stays the 126-name remap table. Live index -> factory key code -> named layout key -> flash LED (row*21+col) via `rd_live_map`; 104 keys map once, 24 entries stay dark.
- Animation: `RdBrushAnim` (Static, Breathing, Fade, Wave, Spectrum) in model.rs with serde defaults (speed 3, offset 40). `rd_brush_rate(speed) = 0.08 * 1.55^(speed-1)` cycles/s; phase = time*rate - pos*offset/100 with pos = key centre x / 22.5; `rd_brush_colour`; `rd_live_frame` builds the 384-byte frame (black stays black). Worker `src/driver/rd_live.rs`: lazy thread only while a job exists, 40 ms interval (25 fps), 2 s retry after an error, 0x13 on stop, events drained through `log_rd_live_events` (also in on_exit after shutdown). Re-entrant `evision_lock()` serializes live frames and flash writes.
- UI: BRUSH ANIMATION pills tagged · keyboard / · Synapsis; Animate Speed 1–5 and Animate Offset 0–100% only for Synapsis modes in mode 20; otherwise a paused note naming the firmware mode plus one "Switch to Custom per-key (mode 20)" button; stream status line (frames sent or the reason it is not streaming); preview animates with `anim_time` and 40 ms repaint only while visible. Selecting a Synapsis mode sets mode 20.
- Mismatch recovery: when the saved mode is 20 but the keyboard reports another mode, the card shows the reported mode and a "Send mode 20 to the keyboard" button (`SynapsisApp::resend_reddragon_header`, writes the saved header and reads it back); clicking the selected Synapsis pill does the same. Live: one click wrote mode 20 and started Breathing; Static stopped the stream with 0x13; the paused switch button wrote mode 20 and restarted Spectrum; a launch with saved Synapsis and the keyboard already in mode 20 started the stream at scan; tray Exit logged `stopped (application closed)` with 0x13.
- Live: see README What's new in v0.9.2. Original look restored and read back: header 03 02 05 FF 00 5C 5C BA, 13 lit LEDs (15,16,17,95,97,116,117,118,119,120,121,123,124), key table matches the saved original.

## Round 33 notes (2026-12-23, v0.9.3)

- Debug log: `UserSettings.debug_log` (serde default false) + `state::debug_log_enabled_in(dir)` reads state.json/.bak before logging. `console::prepare(args, log_path, debug_log)` sends no-arg/--startup stdout/stderr to NUL when off; `crash::install_hook(Option<PathBuf>)` + `set_log_file(None)`; `DriverEngine::log_file` only set when on; second-launch append gated; `SynapsisApp::set_debug_log` opens/closes engine + crash path at once. Worker threads write log lines through `crash::worker_log` (same capped writer) at emit time, so lines appear at once even with the window hidden in the tray; `engine.log_from_worker` adds them to the window log ring without a second file write.
- Raw input: `src/driver/raw_input.rs`: hidden top-level window on its own thread (`synapsis-raw-input`), `RegisterRawInputDevices` keyboard usage 0x06 + mouse usage 0x02 with `RIDEV_INPUTSINK`, WM_INPUT parse RAWKEYBOARD (MakeCode + RI_KEY_E0/E1/BREAK, VKey 0xFF skipped) and RAWMOUSE button flag pairs (left/right/middle/back/forward). Read-only; never blocks or injects. Listener exists only while a Color On switch is on (shared Sink -> PressState / ClickState).
- Color On Key Press: RedDragonSettings `key_press_on` false, `key_press_color` [255,255,255], `key_press_fade_ms` 1000 (clamped 100..=5000). `rd_press_colour` blends painted base to press colour; `rd_press_overlay` lights the pressed live entries. `rd_live.rs`: PressState shared with raw input (auto-repeat ignored, key held at 100%, released -> linear fade), RdLiveJob.press + scan_map; Static base with nothing lit blocks on rx.recv() (no frames, no wakeups); last fade end sends 0x13; anim + press combine. `brand_pages.rs`: `rd_scan_for_key` (PS/2 set 1 make code + E0/E1; Fn has none), `rd_press_scan_map` (103 mapped keys; media/dark entries skipped), tested against the real 128-entry key table; card on RedDragon lighting page with toggle, colour, fade slider, handler text, paused/switch/resend states and live status.
- Color On Click: LogitechSettings `click_on` false, `click_color` [255,255,255], `click_fade_ms` 500. `mouse_click.rs` Controller worker `synapsis-mouse-click` only while a job exists; button 0..4 down starts fade at 25 Hz (MOUSE_CLICK_INTERVAL 40 ms) writing Solid through `logitech_set_zone_raw` (HID++ 0x8070 live RAM, no profile write); fade end restores the stored zone lighting and reads it back (`logitech_get_zone_raw`); warning-only if a zone lacks Solid (card not offered; note shown instead). Card on Logitech lighting page with toggle, colour, fade slider, handler text and status.
- Hardware checks: EVision K582RGB V2 (320F:5000) stored modes 1-18 whole-keyboard, mode 20 static per-key; no key-event report/reactive command. G502 HERO (046D:C08B, HID++ 0x8070 index 2) zones 2: effects Off/Solid/Breathing/Cycle only, 0x8071 absent. Live tests: injected F9 via keybd_event with scan code -> `key F9 down -> EVision live entry 72 = RGB (255, 0, 0)`, started line, up after 0.6 s, `stopped (the highlighted keys finished fading) after 40 frames in 1.6 s; command 0x13 sent`; same while cloaked in tray (window hidden, log written at once). Real typing also lit keys (D live entry 27, I 66, etc.). Injected left and right mouse clicks -> `mouse left/right button down`, frames 1/6/11/16 at 100/75/50/25%, 20 frames in 0.80 s, `zone 0/1 restored to Solid (colour RGB (68, 240, 138) read back, read-back ok)`. hidpp zones read back `00 01 44 F0 8A` / `01 01 44 F0 8A`. Debug off with both features on and injected F9/clicks: temp data folder had only state.json/window.json, no synapsis.log or synapsis-frames.log. Keyboard restored via evision restore: header match True; colours match True; table match True.
- Idle cuts: `PROCESS_SCAN_IDLE_SECS=6`, `COMPANION_SCAN_IDLE_SECS=30` (active 3/12 while a game or Razer Synapse runs; Chroma SDK apps such as Wallpaper Engine alone do not keep the fast cadence), scans still paused while hidden; `bg_scan` remembers last process/fullscreen signature and last companion signature and calls ctx.request_repaint() only when the result changed (unit tested); `poll_auto_apply` compares saved settings by reference (Rust) before cloning. Clip repaint: `capture_active` no longer includes `clip_cfg.buffer_enabled` alone, so a replay buffer that is only armed for games (no game, buffer not started) does not keep the window at the 120 ms repaint; visible repaint is 250 ms only when ffmpeg is present for the clip hotkeys, 120 ms only while buffering/recording/pending save or an extra global shortcut is active. Measurement before/after in README What's new in v0.9.3: same-condition back-to-back v0.9.2 vs v0.9.3 visible CPU 3.067% -> 1.915% of one core, WS 249.79 -> 241.71 MB, private 532.35 -> 515.55 MB; hidden WS 13.19 -> 13.10 MB, private 533.17 -> 517.10 MB, hidden CPU at the tick noise floor.
- See README What's new in v0.9.3 for the full live evidence and numbers.

## Round 34 notes (2026-12-24, v1.0.0)

- FFmpeg first-run check: `src/clipper.rs` now has `find_ffmpeg()` (SYNAPSIS_FFMPEG, exe-dir `ffmpeg/ffmpeg.exe`, `ffmpeg.exe`, `tools/ffmpeg/ffmpeg.exe`, dev `tools/ffmpeg`, process PATH), `find_ffmpeg_in(data_dir)` (adds `<data>/ffmpeg/ffmpeg.exe`; cheap per-frame lookup) and `find_ffmpeg_fresh(data_dir)` (adds the saved user and machine PATH from the registry: HKCU\Environment, HKLM ...\Session Manager\Environment, %VAR% expanded). `SynapsisApp::ffmpeg_path()` = `find_ffmpeg_in` or the path found by the last check (`ffmpeg_resolved`), so a folder added to the saved PATH turns features on without a relaunch.
- FFmpeg setup module: `src/app/ffmpeg_setup.rs`. State: `UserSettings.ffmpeg_check_passed`, `UserSettings.ffmpeg_first_run_done` (serde default false). Startup `initial_check`: skipped on non-Windows; if `ffmpeg_first_run_done` no modal; if ffmpeg found set both flags (dirty -> saved) and no modal; else `Modal { first_run: true }`. `update()` returns early into `modal_update` while `ffmpeg_modal` is Some, so no page is drawn or interactive. Buttons: Continue (recheck; on fail status says what was found and where it looked), Download and install FFmpeg (thread `synapsis-ffmpeg-download`), Skip (first run; sets `ffmpeg_first_run_done`, keeps passed false, saves) or Close (reopened modal). `open_modal(app)` from the tab buttons sets `first_run: false`.
- Auto install `install_ffmpeg(data_dir)`: `updater::http_get` (now `pub(crate)`; error text uses the host) downloads `https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip` (fallback BtbN `ffmpeg-master-latest-win64-gpl.zip`), saves `ffmpeg-download.zip`, unpacks with `%SystemRoot%\System32\tar.exe -xf` (hidden), copies the first `ffmpeg.exe` + `ffprobe.exe` found into `<data>/ffmpeg`, removes the temp zip/folder, runs `ffmpeg.exe -version` to check, then `add_to_user_path` (HKCU\Environment Path, case-insensitive duplicate check, keeps REG_EXPAND_SZ/REG_SZ, append with `;`). If opening the user PATH key fails, `add_to_machine_path_elevated` runs an elevated PowerShell (`ShellExecuteW runas`, i.e. a UAC prompt only after the button click) and polls machine PATH for up to 5 s; a decline or failure returns an error that tells the user to add the folder by hand and click Continue. `find_ffmpeg_fresh` also reads machine PATH.
- FFmpeg feature gate: with FFmpeg missing the clip tick uses `buffer_enabled = false`, stops a buffer/recording, clears `buffer_failed` and `cancel_queued_actions()` (force_save_clip, force_toggle_record, pending_save), so hotkeys and old requests do nothing. Clips tab: top button `Set up FFmpeg (needed)` / `FFmpeg setup`, amber `FFmpeg needed` banner, disabled Save clip now / Start recording, `Needs FFmpeg` tiles, `NEEDS FFMPEG` settings note in place of the clipping settings, `NEEDS FFMPEG` thumbnail placeholder, clips list/Play/Reveal/Rename/Delete still work. Global Shortcuts tab: top button + `FFmpeg: NOT SET UP...` tag, `(needs FFmpeg)` action names, `Needs FFmpeg: ... is off` note; `tick_shortcuts` does not fire save_clip/toggle_record when ffmpeg is missing.
- Device art: `src/app/device_art.rs` (PictureKind Keyboard, Mouse, Headset, Dock, Mousepad, Microphone, Speaker, Generic; `picture_kind` from DeviceCategory/layout; egui painter drawing, theme colours, live effect accents), used by `devices.rs` card preview (`CARD_PICTURE_H = 118.0`); unit test `generic_pictures_map_by_device_type`.
- Audit fixes: `mouse_click.rs` `set_job` checks `worker_alive()` and handles a closed channel by stopping the worker and emitting Warn (restart on next update); worker spawn wrapped in `catch_unwind`; `worker_alive()`; `brand_pages.rs` Color On Click card shows `Color On Click worker: NOT RUNNING...`; `raw_input.rs` start timeout clears SINK and posts WM_CLOSE to the late HWND and joins the finished thread; `set_debug_log` comment rewritten; `platform_stub.rs` `KrakenSession::drain_input`; `clipper.rs` LastInputInfo fast path is `#[cfg(windows)]`.
- Live tests (v1.0.0 build, temporary data folders under syn-r34, original user PATH restored from `orig_user_path.txt`): see README What's new in v1.0.0 for the FFmpeg outcomes (modal, Continue still missing, auto install 119,467,219-byte gyan.dev zip, manual PATH + Continue, Skip, reopen from both tabs, later install turning features on, relaunch checks) and the Debug log switch click test.
- Linux: WSL Ubuntu 26.04 build of the same source, `--version` `synapsis 1.0.0`, `--self-check` 34 passed; AppImage `synapsis-1.0.0-x86_64.AppImage` (AppDir + mksquashfs xz + AppImageKit runtime) built by script, tests in WSL (FUSE direct, APPIMAGE_EXTRACT_AND_RUN, no display, xvfb-run). Hardware control on Linux: none (platform stub).
- Release: GitHub release v1.0.0 (id 495421686) assets `synapsis.exe` (14,382,080 bytes, sha256 7c1b230ce17c2351b1faebaef9c4710b32917ea099f36e4cafd9239d82f71b96), `synapsis.exe.sha256`, `README.md`, `synapsis-1.0.0-x86_64.AppImage` (5,649,600 bytes, sha256 5d95a97472e011b12b07952525267377c366632f8a92336c75ad1871c959f88e), `synapsis-1.0.0-x86_64.AppImage.sha256`; asset digests from the API match. Updater proof v0.9.3 -> v1.0.0 with the final build: the v0.9.3 exe from the release (sha256 67bb30cd0f682ea6f58281b50aec268f2276e18f43e214e8dd8807a8b27c6ffc, `--version` `synapsis 0.9.3`) was run in temp folders upd100c/upd100d; `--update-check` saw only `fyzenon asset synapsis.exe, 14382080 bytes`; `--update-install` printed `SHA-256 verified (7c1b230ce17c2351b1faebaef9c4710b32917ea099f36e4cafd9239d82f71b96)`; the helper swapped the exe (hash matched, 14,382,080 bytes) and the restarted v1.0.0 exe ran from the temp app folder (PID 9176, window `Synapsis`); `--version` of the swapped exe `synapsis 1.0.0`. An earlier proof run (upd100/upd100b) with the first v1.0.0 build (9b88c667...) behaved the same.
- Audit follow-ups (after the v1.0.0 audit): `clipper::set_resolved_ffmpeg` stores the path the app check resolved; `find_ffmpeg()` returns it first so `dshow_has_audio` (microphone probe), `pick_capture` (capture backend probe) and every buffer/recording use the installed or PATH-added ffmpeg at once. `add_to_user_path` uses `clipper::append_path_entry` and calls `broadcast_environment_change` (SendMessageTimeoutW HWND_BROADCAST WM_SETTINGCHANGE "Environment", 5 s) after the write. `path_contains` takes a slice; `expand_env_vars`, `append_path_entry` and the first-run check have unit tests (190 total); dead `modal_open`, the unreachable branch and stale doc comments are removed.
- See README What's new in v1.0.0 for the full live evidence.
# Round 34 notes (2026-12-24, v1.0.0 Linux parity round)

## Linux platform layer

- `src/driver/platform_linux.rs` replaces the stub on Linux (`#[cfg(target_os = "linux")]` in `src/driver/mod.rs`). Shipping transport: `/dev/hidraw*` (opened only after the vendor ID is read from sysfs; Razer 0x1532, Logitech 0x046D, RedDragon vendor IDs), `HIDIOCGRDESCSIZE`/`HIDIOCGRDESC` report descriptor parsing for `usage_page`, `usage`, input/output/feature report lengths and buttons, `HIDIOCSFEATURE`/`HIDIOCGFEATURE` 90-byte Razer reports (CRC checked by the shared protocol code), 64-byte report-0x02 Kraken V4 frames (open handle kept for the lighting session; `KrakenSession::exchange` sends, sleeps 4 ms and reads replies matched by report ID, sequence, wireless flag, command echo, response ID and checksum; status byte is reported by name), 20-byte HID++ 2.0 long reports (report ID 0x11, write timeout 400 ms, read timeout 250 ms, up to 4 reads), 64-byte EVision reports (usage page 0xFF1C, write 500 ms, read 250 ms, up to 8 reads, reply must match report ID 0x04 and command/offset bytes), standard HID output reports. "Permission denied" messages name the udev rules file; `hid_access_note()` scans `/sys/class/hidraw` and returns a note for the Devices page when a supported vendor's node is not readable/writable.
- Test hook (not a feature): `SYNAPSIS_HID_TEST_SOCKET` sends every HID call to a Unix socket (ops 1 list, 2 Razer 90, 3 Logitech HID++, 4 RedDragon EVision, 5 output report, 6 Kraken send, 7 Kraken exchange, 9 product name, 10 caps). When unset, only `/dev/hidraw*` is used. `verification/linux-fake-hid.py` serves Kraken V4 wired/dongle, G502 HERO (6 paths), K582RGB V2 and an unrelated device for WSL tests.
- Input: read-only evdev monitor (`/dev/input/event*`, `EVIOCGBIT` check for keys `KEY_A`/`KEY_Z` or `BTN_LEFT`, `poll` 200 ms) keeps held keys (`key_down` for global shortcuts and clip hotkeys), maps evdev codes to PS/2 set 1 scan codes for the Color On tables and feeds the shared raw-input sink with key and mouse button events. uinput output device `Synapsis Virtual Input` (EV_KEY 1..255, mouse buttons, EV_REL X/Y/WHEEL), chords, KeyDown/KeyUp, ASCII text (non-ASCII refused plainly), mouse move/buttons/scroll.
- Processes: `/proc/<pid>/comm`, `/proc/<pid>/exe`; game detection via `/proc` plus X11 `_NET_ACTIVE_WINDOW`/`_NET_WM_STATE_FULLSCREEN`/`_NET_WM_PID` (x11rb).
- Device watcher: polls `/sys/class/hidraw` every 300 ms plus a per-user Unix socket (`synapsis-hidwatch-<uid>.sock`) for `--inject-device-event`; GNOME `color-scheme` theme detection with 500 ms timeout, cached.

## Linux updater

- `src/updater.rs` selects the `synapsis-*-x86_64.AppImage` asset plus `.sha256` from the same release on Linux, downloads through `curl` (wget fallback), verifies SHA-256 before any file change, refuses a mismatch, requires an ELF AppImage, requires `APPIMAGE` (plain manual instruction when unset), copies the running file to `<name>.old`, writes the new file next to it with mode 0755, renames over the old path, spawns a restart helper that waits for the parent to exit, starts the new AppImage and removes `.old`. `APPIMAGE_EXTRACT_AND_RUN=1` is handled as a normal on-disk replace with a note in the message. A download/write failure keeps the old file and adds the manual download/replace instruction. Linux code never touches `synapsis.exe`; Windows code never offers the AppImage.
- WSL test (`verification/linux-updater-test.sh`): local CA + HTTPS server on 127.0.0.1:443 with `/etc/hosts` override, 10/10 pass (check, missing asset, bad SHA, good SHA swap + exec bit + backup removed + new file reports 1.0.1, unset APPIMAGE, read-only folder as `nobody`, extract-and-run). Hosts and CA restored.

## Audio, tray, single instance, FFmpeg, clips

- `src/driver/audio_endpoints.rs` Linux path uses `pactl` for sink/source lists, volume and mute on the endpoint named like the Kraken V4 device and never changes the default device. `find_endpoint` monitor filter fixed: a source is skipped only when its name ends with `.monitor` or its description contains `monitor of` (old check wrongly skipped normal sources printing "Monitor of Sink: n/a"). Ignored test `pulse_endpoints_write_and_read_back_without_touching_the_other_side` passes against a dedicated PulseAudio server (`verification/linux-pulse-start.sh`).
- `src/loopback.rs`: game sound from `ffmpeg -f pulse -i <monitor>`; `src/clipper.rs`: X11 capture (`x11grab`, screen size from x11rb, CPU scale to 1920x1080, libx264 veryfast zerolatency, MPEG-TS pipe into the RAM ring; manual recording to MP4), `xdg-open` for play/folder, clip rename/delete in `src/app/clips.rs`. `src/app/ffmpeg_setup.rs`: Linux first-run window (Continue, Download and install FFmpeg from johnvansickle.com amd64 static build with BtbN mirror into `<data>/ffmpeg`, Skip, remembered), Linux text in the modal.
- `src/tray.rs` Linux: zbus blocking StatusNotifierItem `org.synapsis.Tray` at `/StatusNotifierItem` (category, id, title, Active, 32x32 ARGB pixmap drawn in code, tooltip), dbusmenu at `/MenuBar` with items 1001 Open Synapsis, 1002 Check For Updates, 1003 Exit Synapsis; registers with `org.kde.StatusNotifierWatcher`; failure falls back to the in-app top menu bar. Autostart writes `~/.config/autostart/synapsis.desktop` with `Exec=<APPIMAGE or exe> --startup`. `src/single_instance.rs` Linux: abstract Unix socket `\0synapsis-single-instance-<uid>`, second launch calls the running item's `Activate` and exits; `signal_existing_open` exists on Linux.
- `src/app/connect.rs` and `src/app/chroma_apps.rs`: Linux shows a plain "not available on Linux" card (no Wallpaper Engine section, no Chroma SDK takeover handling). `src/driver/thx.rs`: `thx_available()` is false on Linux, THX controls hidden with a note; Kraken V4 HID audio and mic controls keep working.
- `src/app/devices.rs`: amber "HID permission denied" banner from `platform::hid_access_note()` (Windows and stub return None).

## WSL verification (Ubuntu 26.04, root, Xvfb + software GL)

- `--version` `synapsis 1.0.0`; `--self-check` 34 passed, 0 failed; no-display run prints the renderer error and exits cleanly.
- `cargo test --offline --lib`: 193 passed, 0 failed, 1 ignored; ignored PulseAudio test passes with the dedicated server (1 passed). New Linux tests: `uinput_macro_output_creates_the_virtual_device_when_available` and `evdev_monitor_reads_key_and_mouse_events_from_a_real_uinput_device` (WSL has no udev, so the test creates `/dev/input/eventX` with `mknod` from the kernel major:minor as root; on a real desktop the node already exists and the test runs there too; it skips with a printed message when `/dev/uinput` or the node is not available).
- `verification/linux-fake-hid-test.sh`: 16/16 ([PASS] items as in README). GUI screenshots viewed by eye: Devices (Kraken V4 wired card, G502 HERO card with Logitech HID++ connection text, Redragon K582RGB V2 card, fallback top menu bar), Chroma Studio (frames pushed), Chroma Connect (NOT AVAILABLE ON LINUX), FFmpeg first-run window (Continue / Download and install FFmpeg / Skip).
- `verification/linux-tray-test.py` under `dbus-run-session`: 10/10 (watcher registration, SNI properties, icon pixmap, dbusmenu labels, Open, second launch, Exit rc 0, no panic).
- `verification/linux-gui-test.sh`: 14/15 (the one FAIL was the test reading `state.json` before the first-run modal wrote it; the check now accepts a missing file and reads "first-run flag still pending"). No panic in logs; X11 window close via `WM_DELETE_WINDOW` without a tray host exits the app.
- `verification/linux-clip-test.sh`: replay clip 7.00 s 839,575 bytes H.264 1920x1080, recording 3.03 s 1,497,013 bytes H.264 1920x1080, PulseAudio monitor loopback 48 kHz stereo 16-bit; one script grep fixed (`CLIP:` line).
- Tools installed in WSL for the tests: pulseaudio, pulseaudio-utils, ffmpeg, python3-xlib, python3-dbus, python3-gi.

## Release

- AppImage rebuilt from the final source: `dist/synapsis-1.0.0-x86_64.AppImage` and `dist/synapsis-1.0.0-x86_64.AppImage.sha256`; release v1.0.0 (id 495421686) assets replaced for the AppImage and its checksum only; Windows exe, exe sha256 and README asset untouched. Version stays 1.0.0; tag v1.0.0 not moved. Old AppImage users have no Linux updater, so they download this build once by hand; later releases update in-app.

## Audit follow-up fixes (2026-12-24, same round)

- Input lifecycle: the read-only evdev monitor now starts in `main.rs` on every Linux GUI launch (before `run_gui`), not only from `raw_input::Listener::start` when Color On is on. Global shortcuts, clip hotkeys and macro triggers read `platform::key_down` (held-key state) and now work on a default install; dropping the Color On listener only clears the raw-input sink, the monitor keeps running.
- Mouse macro triggers: `evdev_for_vk` maps Windows mouse virtual keys 0x01 LBUTTON, 0x02 RBUTTON, 0x04 MBUTTON, 0x05 XBUTTON1, 0x06 XBUTTON2 to `BTN_LEFT`/`BTN_RIGHT`/`BTN_MIDDLE`/`BTN_SIDE`/`BTN_EXTRA`, so `MacroTrigger::Mouse` fires. The real-uinput kernel test now also holds the right mouse button and checks `key_down(0x02)` and its release.
- Single-instance fallback: the Linux abstract lock socket is now also a listening socket. The owner accepts connections and calls `tray::request_open()`; the UI takes the request (`tray::take_open_request()`) next to the tray event loop and calls `open_main_window(ctx)`. A second launch connects, writes "open", waits 250 ms and exits 0; this works without D-Bus or a StatusNotifier host. `verification/linux-single-instance-test.sh`: 10/10 (no tray host: first window opens, second launch reports the running window was opened, owner stays, close via WM_DELETE exits and releases the lock, next launch starts normally, no panic).
- hidraw buffer layout: the Razer 90-byte feature exchange now sends `[0x00 report number, 90-byte report]` with `HIDIOCSFEATURE(91)` and reads `HIDIOCGFEATURE(91)` taking the report from bytes 1..91 (kernel hidraw + usbhid_get_raw_report layout: report number in byte 0, data from byte 1, len = report data + 1). Standard LED output reports are written as `[0x00 report number, led byte]`. Unit test `hidraw_buffers_carry_the_report_number_first`. (WSL has no `/dev/uhid` module, so the hidraw ioctl path was not exercised against a real kernel HID device.)
- UI: Global Shortcuts and Clips tabs show `platform::input_access_note()` on Linux when evdev access is denied.
- Follow-up test run: Linux lib tests 194 passed, 0 failed, 1 ignored; ignored PulseAudio test passes (fixed `module-null-source description="Razer Kraken V4 Chat"` in `verification/linux-pulse-start.sh`); fake HID 16/16; tray 10/10; single instance 10/10; GUI under Xvfb 15/15 on the final AppImage; real-uinput evdev and uinput tests pass without skip. New AppImage rebuilt and re-uploaded; README asset updated again.

## Release files only the binaries; checksums at the bottom of the release notes (2026-12-24)

- Release v1.0.0 (id 495421686) assets are now only `synapsis.exe` and `synapsis-1.0.0-x86_64.AppImage`; `README.md`, `synapsis.exe.sha256` and `synapsis-1.0.0-x86_64.AppImage.sha256` were removed. The release notes list the SHA-256 and size of each file at the bottom: `synapsis.exe` `78fc8ba612329f3845e7db2521f29e8513ea38d168503c1eb02c94b9766416f8` (14,401,024 bytes), `synapsis-1.0.0-x86_64.AppImage` `17f31960953a3f374b54a4348302c3de7e33493ab719894bd027ffa31ea92075` (6,522,048 bytes). The stale Linux and Updater bullets were corrected.
- Release v0.9.3 (id 495370491) assets are now only `synapsis.exe` (14,308,352 bytes, SHA-256 `67bb30cd0f682ea6f58281b50aec268f2276e18f43e214e8dd8807a8b27c6ffc`); `README.md` and `synapsis.exe.sha256` were removed and the SHA-256 line was added at the bottom of its notes. Older releases (v0.9.2 and earlier) keep their historical files.
- `src/updater.rs`: `ReleaseInfo` now has `sha_url: Option<String>` and `expected_sha: String`. The expected SHA-256 comes from `parse_sha_from_notes` (SHA-256 line at the bottom of the release notes, exact asset-name boundary so `synapsis.exe.sha256` does not match `synapsis.exe`, 64 hex digits required, parsed from the full release body before the 600-character notes preview is cut), else the GitHub asset `digest` (`sha256:<hex>`), else the legacy `.sha256` asset downloaded at install time. A release with no checksum is refused (`no SHA-256 checksum for <asset> in its release notes or as a .sha256 asset; unsigned update refused.`). `expected_sha(rel)` resolves the checksum in Windows and Linux `install_downloaded`.
- `src/app/settings.rs`: UPDATES card text and Check For Updates hover text now say release files are only the binaries and the checksum is in the release notes (with a `.sha256` asset or asset digest as fallback).
- `verification/linux-updater-test.sh`: the local v1.0.1 test release now has only the two binaries (`synapsis.exe`, `synapsis-1.0.1-x86_64.AppImage`) with the SHA-256 lines in the release notes; new checks for a release with no checksum (refused), bad notes hash (refused, file unchanged) and a legacy `.sha256`-asset release (accepted); `mkdir -p /root/syn-verify` added. 12 passed, 0 failed.
- Rebuilds: Windows release exe `78fc8ba612329f3845e7db2521f29e8513ea38d168503c1eb02c94b9766416f8` (14,401,024 bytes; `dist/synapsis.exe` updated; the old running copy was renamed to `dist/synapsis.exe.running-17368` because PID 17368 had it open); Linux AppImage `17f31960953a3f374b54a4348302c3de7e33493ab719894bd027ffa31ea92075` (6,522,048 bytes; `dist/synapsis-1.0.0-x86_64.AppImage` and its `.sha256` updated).
- Checks: Windows `cargo test --offline --lib` 194 passed (updater tests 9/9); Windows release build + `--self-check` 34 passed, 0 failed; Linux `cargo test --offline --lib` 197 passed, 0 failed, 1 ignored (updater tests 9/9); AppImage `--version` `synapsis 1.0.0` and `--self-check` 34 passed in FUSE and `APPIMAGE_EXTRACT_AND_RUN=1` modes; `verification/linux-gui-test.sh` 15/15 on the final AppImage; `verification/linux-updater-test.sh` 12/12.
- Compatibility: old released exes (v0.9.3 and older) and the earlier v1.0.0 exe (`7c1b230c...`) require a `synapsis.exe.sha256` asset; they cannot auto-update from a release that has only the binaries and show a clear error; the new v1.0.0 exe and AppImage read the notes hashes.

## Follow-up: all releases cleaned, legacy install test, old AppImage note (2026-12-24)

- All 12 older releases (v0.9.2 down to v0.2.0) now carry only `synapsis.exe`: `README.md` and `synapsis.exe.sha256` were removed from each, and the exe SHA-256 line (GitHub asset digest and size) was added at the bottom of each release's notes. v0.5.1 already had a `synapsis.exe` hash line but without size; the standard bottom line was added. All 14 releases now have hash lines at the bottom that match the GitHub asset digests; no Freebuff footer in any release.
- v1.0.0 notes updated: test count 13/13 (includes legacy `.sha256` asset check and install), and a note that the earlier v1.0.0 AppImage (`5d95a974`) has no Linux updater and must be downloaded by hand once.
- `verification/linux-updater-test.sh` step 4b now also installs from a legacy `.sha256`-asset release with no notes hash: check and install verified from the asset, swapped, backup removed; 13 passed, 0 failed. WSL restarted at 22:49 and `target/release/deps` was missing afterwards, which left the v1.0.1 test build stale (new file reported 1.0.0); a clean release rebuild (`rm -rf target/release && cargo build --release --offline`, 58.57 s) fixed it. The final AppImage hash did not change (`17f31960...`).

## FFmpeg download stall fix (2026-12-24)

- Symptom: the user clicked Download and install FFmpeg (the v1.0.0 exe in Downloads, data folder `%APPDATA%\Synapsis`) at 23:15:27. `<data>\ffmpeg` was created, the process held an established TCP connection to www.gyan.dev (`208.94.117.187:443`) and read no data for minutes; no `ffmpeg-download.zip` appeared because `updater::http_get` buffered the whole 119 MB in memory. Every modal button (Continue, Download, Skip/Close) was disabled while busy, so the stalled download could not be cancelled, skipped or closed. The gyan.dev URL was healthy from the same machine a minute later (a WinHTTP probe read all 119,467,219 bytes in 3.6 s), so the connection had stalled transiently and the app had no way out. The process was gone by 23:20; its `state.json` still had `ffmpeg_check_passed=false`, `ffmpeg_first_run_done=false`.
- `src/updater.rs`: Windows `http_get` now calls `WinHttpSetTimeouts(session, 10_000, 15_000, 30_000, 30_000)`. New `http_download(url, dest, idle, cancel, on_progress)` (Windows): WinHTTP GET streamed to `dest` in 64 KB chunks, `WinHttpSetTimeouts` with the `idle` receive timeout and `WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT`, Content-Length total (`WINHTTP_QUERY_FLAG_NUMBER64`), progress callback returns false to cancel, partial file removed on error or cancel, WinHTTP errors mapped to plain text (`winhttp_error_text`: timeout, DNS lookup, cannot connect, connection lost, invalid response, certificate). On Linux `linux_http::download(url, dest, on_progress)` runs curl with `--connect-timeout 20 --speed-limit 1024 --speed-time 20` (wget `--timeout=30`) and polls the destination file size every 100 ms, kills the tool on cancel and removes the partial file; the Linux AppImage updater passes a no-op callback. Cancel during a blocked WinHTTP call: a watchdog thread polls `cancel` every 60 ms and closes the request handle, which aborts a pending `WinHttpSendRequest` / `WinHttpReceiveResponse` / `WinHttpReadData` at once (error 12017, returned as `Download cancelled.`); the handle is closed exactly once (`compare_exchange` on a flag shared by the watchdog and `close()`), and `close()` joins the watchdog before it closes the other handles. `on_progress` still stops a flowing download between chunks. `http_download` and the installers take `cancel: &Arc<AtomicBool>` so the watchdog can hold a clone.
- `src/app/ffmpeg_setup.rs`: `InstallState { phase, done, total, bps, can_cancel }` shared through `Arc<Mutex<...>>` and `Arc<AtomicBool>` cancel in `Modal`; `format_bytes` and `progress_line`; the worker sets phases (`Downloading FFmpeg from gyan.dev...`, `Unpacking FFmpeg...`, `Checking that FFmpeg runs...`, `Adding FFmpeg to PATH...`), bytes, percent and speed (speed recalculated every 250 ms); each source has a 20 s stall limit; errors are collected per source, the BtbN mirror is tried, and a final error names both sources; channel result is `End { Done, Failed, Cancelled }`. The modal shows a spinner, the progress line and an `egui::ProgressBar` when the size is known. **Cancel download** is shown only while a download runs (`can_cancel` true and not yet cancelling); `set_phase` clears `can_cancel`, `start_download` sets it and `finish_download(state, cancel)` clears it after each source attempt and returns whether Cancel was clicked. The modal's Cancel handler takes the same `progress` lock and sets the flag only while `can_cancel` is true; `finish_download` reads the flag under that lock, so a click that lands after the download ended is ignored and the window cannot say "Cancelling" during unpack. The spinner stays visible while cancelling (the bar is hidden). The `egui::ProgressBar` has no `desired_width` (the earlier `f32::INFINITY` value was wrong for egui 0.31; without it the bar takes the width of the card). After the download phase both installers always remove the ZIP/archive and the unpack folder, also when `create_dir_all`, `tar`, copy or `set_permissions` fails (one `Result` closure per installer). A cancel shows "Download cancelled. Nothing was installed..." and re-enables all buttons.
- New unit tests: byte formatting, progress line (total, unknown total, >100% clamp), progress reporter cancel, source names, Cancel only while a download runs.
- Live Windows probe (temporary ignored test, removed afterwards; user PATH saved with the registry value and kind and restored): cancel after 2,162,688 bytes (`Downloading FFmpeg from gyan.dev... 2.1 MB of 113.9 MB (1%) at 3.1 MB/s`) returned `Download cancelled.` in 43.2 ms with no `ffmpeg-download.zip` and no files in `ffmpeg`; `https://192.0.2.1/x.zip` failed in 18.68 s with `Download from 192.0.2.1 failed: the server stopped sending data (timed out).` and no partial file; full install 4.87 s, `ffmpeg.exe` 110,590,976 + `ffprobe.exe` 110,374,912 bytes, `ffmpeg version 9.1-essentials_build-www.gyan.dev`, user PATH restored exactly. WinHTTP timeout probe against a silent local TCP listener: with `WinHttpSetTimeouts` 3 s, `WinHttpSendRequest` (TLS handshake) failed with error 12002 after 4.0 s. Watchdog probe (temporary ignored test, removed): a silent local TCP listener on 127.0.0.1:443 accepted the connection and sent nothing, so `WinHttpSendRequest` blocked in the TLS handshake; `cancel` was set after 600 ms and `http_download` returned `Err("Download cancelled.")` at 603 ms (3 ms after the click) with no destination file.
- Live Windows GUI (final `dist/synapsis.exe` copied to a temp folder, `--data-dir` temp): the first test run clicked Download and then Cancel, but the download had already finished and the old test build installed while the UI said "Cancelling the download..."; this exposed that Cancel stayed visible during unpack and was ignored. Fixed by hiding Cancel outside the download phase (`can_cancel`). With the rebuilt exe: modal up, Download showed the busy state (spinner, `Downloading FFmpeg from gyan.dev...`, Continue/Download/Skip disabled, `Cancel download` enabled); the next screenshot showed `Unpacking FFmpeg...` with Cancel hidden; the install completed (`ffmpeg.exe` + `ffprobe.exe` present, `ffmpeg_check_passed=true`, `ffmpeg_first_run_done=true`, main window open); user PATH restored to the exact saved value and the temp data folder removed. Final run on the final exe (after the watchdog, lock and cleanup fixes): modal up; a click on Download showed the busy status (spinner, `Downloading FFmpeg from gyan.dev...`, Continue/Download/Skip disabled, `Cancel download` enabled); 8 s later `ffmpeg-download.zip` held the full 119,467,219 bytes and the unpack folder was empty (tar running); about 10 s later the install was complete: `ffmpeg.exe` (110,590,976 bytes) + `ffprobe.exe` (110,374,912 bytes) in `<data>\ffmpeg`, ZIP and unpack folder removed, `ffmpeg_check_passed=true`, `ffmpeg_first_run_done=true`, main window open, PATH had `...\data\ffmpeg` appended; user PATH restored to the exact saved value and the temp data folder removed. The numeric progress line and bar were not caught in a screenshot because gyan.dev answered in under 1 s on this machine (the line was verified in the live Rust run).
- WSL Linux live probe: cancel at 8.9 MB in 88.7 ms (`Downloading FFmpeg from GitHub (BtbN build)... 8.5 MB at 93.2 KB/s`), partial archive removed, nothing installed; johnvansickle.com returned HTTP 200 with an HTML page (7,318 bytes, `content-type: text/html`), rejected by the 5 MB check, and the BtbN mirror downloaded and installed in 4.61 s (`ffmpeg version N-130592-g2f9b44c128-20261223`); full install cleanup. A leftover v1.0.1 instance from the updater test's restart step held the single-instance socket and made one GUI run fail (4 passed, 8 failed, log said `Synapsis is already running`); after killing it, `verification/linux-gui-test.sh` 15/15 on the final AppImage. The timed-out combined test run also left `/root/syn-src/Cargo.toml` at `1.0.1` and the test CA in the store; both were repaired before the rebuilds.
- Rebuilds: Windows `dist/synapsis.exe` `84c7c0eba6183b6fc4ae1e88b92b52267b08c5574f6866e312f3a9b145243763` (14,453,760 bytes; the old `dist/synapsis.exe.running-17368` was removed because that process had exited); Linux `dist/synapsis-1.0.0-x86_64.AppImage` `f2783221be3770d5cdcc608648a02c747ec5e44de93a73c2878e4c3ccdea9106` (6,534,336 bytes) and its `.sha256`. Checks on the final files: Windows `cargo test --offline --lib` 199 passed, `--version` `synapsis 1.0.0` and `--self-check` 34 passed on the new exe, plus the Windows GUI run above; Linux `cargo test --offline --lib` 203 passed, 0 failed, 1 ignored, `verification/linux-gui-test.sh` 15/15 on the final AppImage, `--self-check` 34 passed on the new AppImage; `verification/linux-updater-test.sh` 13/13 (earlier build; the Linux updater code did not change in the watchdog edits). v1.0.0 release assets replaced (only `synapsis.exe` and `synapsis-1.0.0-x86_64.AppImage`; hashes at the bottom of the notes).

## Round 35 notes (2026-12-26, v1.1.0 Linux AppImage)

- The v1.1.0 source (commit e8c1463, same as the Windows exe) was synced to WSL Ubuntu 26.04 (`/root/syn-src`; rsync from the Windows workspace, existing `target` cache kept) and built with `cargo build --release --offline`: `synapsis 1.1.0`.
- Checks on the Linux release binary: `cargo test --offline --lib` 206 passed, 0 failed, 1 ignored (the PulseAudio test needs a dedicated server); `--self-check` 37 passed, 0 failed (includes the Ornata Wave direction check); Ornata tests 3/3; `verification/linux-fake-hid-test.sh` 16/16.
- AppImage built from `/root/syn-appimage/build-1.1.0/Synapsis.AppDir` (AppRun, synapsis.desktop, synapsis.png, `usr/bin/synapsis`, `usr/share/synapsis/99-synapsis.rules`) with `mksquashfs ... -comp xz` plus the AppImageKit `runtime-x86_64`: `synapsis-1.1.0-x86_64.AppImage`, 6,534,336 bytes, SHA-256 `0df0bb78612fe7a5bf97acb13b43e159b74f125cd619d09020144923067429d9`.
- Checks on the AppImage: `--version` `synapsis 1.1.0` and `--self-check` 37 passed in FUSE and `APPIMAGE_EXTRACT_AND_RUN=1` modes; `verification/linux-gui-test.sh` 15/15 under Xvfb (Devices, Studio, Connect, FFmpeg first-run window, no panic); `verification/linux-tray-test.py` 10/10 under `dbus-run-session`; `verification/linux-single-instance-test.sh` 10/10; `verification/linux-fake-hid-test.sh` 16/16 on the release binary.
- Live Linux update: the released v1.0.0 AppImage (`f2783221...`) `--update-check` printed `Update available: v1.1.0 (fyzenon asset synapsis-1.1.0-x86_64.AppImage, 6534336 bytes). Installed: v1.0.0.`; `--update-install` printed `SHA-256 verified (0df0bb78...)`, replaced the file (executable bit kept), removed the `.old` backup and restarted `synapsis 1.1.0` (sha256 of the replaced file `0df0bb78...`).
- Release v1.1.0 (id 498219437) now has both assets: `synapsis.exe` (id 945443641, 14,480,384 bytes, SHA-256 `273f810a8631565504c7639faa0542f30dc0ea0fa7252c2984ab245d77af6c05`) and `synapsis-1.1.0-x86_64.AppImage` (id 945568589, 6,534,336 bytes, SHA-256 `0df0bb78...`). Release notes list both downloads and end with the two SHA-256 lines; the Windows exe line is unchanged. No change to `src/app/settings.rs` was needed: the in-app v1.1.0 release note made no claim about the Linux build.
- Not tested on Linux: real HID hardware (WSL has no hidraw devices; device control on Linux is proven through the test-only fake HID transport hook), the FFmpeg download from inside the AppImage, a real Wayland session and a real desktop with a tray host.
