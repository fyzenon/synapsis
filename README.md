# Synapsis

Synapsis is a clean-room Windows device control studio written in Rust with egui. It is a real replacement for Razer Synapse: it talks to devices directly over HID, Windows audio endpoints and THX V3, with no Razer services, no Razer account and no simulated controls.

This is the public source repository at **https://github.com/fyzenon/synapsis**. Release builds are published there as `synapsis.exe` with a `synapsis.exe.sha256` checksum.

## Supported devices and brands

| Brand | Backend | Shown controls |
| --- | --- | --- |
| Razer | Existing Razer HID protocols, THX V3, Windows endpoints | Lighting, performance (DPI, polling, power), button remap, headset audio, microphone, indicators, info. Razer Kraken V4 keeps its merged wired `0x056B` / wireless dongle `0x056C` behavior. |
| Logitech | HID++ 2.0 over USB receiver or direct connection | Probed features: DPI (0x2201), DPI shift, report rate (0x8060/0x8061), onboard profiles (0x8100) with button remaps (normal and G-Shift layers), two lighting zones (0x8070), battery, firmware/name. Lighting and button controls appear only when the device answers the real feature probe. |
| RedDragon | Standard USB HID + EVision vendor HID (usage FF1C/0092) | EVision layout-1 keyboards: 19 lighting modes, colour, brightness, speed, direction, multicolour flag, 126-LED per-key colour grid, single-key / modifier / media remaps and Windows-key lock. Other RedDragon devices keep standard HID keyboard LED indicators (when the descriptor exposes the 1-byte LED report) or info only. |

Every device page is capability driven: tabs, cards and controls are hidden when the connected device does not report that capability. Unsupported controls are not drawn and do not pretend to work. Devices are scanned on startup, on rescan and on hot-plug.

One row is shown per physical device. All HID interfaces and top-level collections of a composite device (for example the six paths of a Logitech G502 mouse or a RedDragon keyboard) are merged into that row and kept internally for feature detection. Logitech G HUB virtual mouse and keyboard endpoints (PIDs 0xC231 and 0xC232) are software-created HID devices, not hardware, and are hidden so they do not duplicate the real mouse or keyboard in the list.

### Mouse DPI page

The Logitech Performance page has clear DPI, Report rate and Onboard memory sections. DPI limits and the slider step come from the device's own `ADJUSTABLE_DPI` (`0x2201`) `getSensorDpiList` reply (for a G502 HERO: 100–25600 DPI in 50 DPI steps). The slider snaps to that step, an EXACT DPI number box accepts typed values in the device range, and the active value is shown in large text. Saved stages appear as chips; click a chip to make it active and edit its DPI. Changes apply live and coalesced with read-back. Razer mouse pages use the same stage editor with the range from the device facts.

## What's new in v0.6.0

- **MIC high-pass**: moving the high-pass slider now turns the filter on and writes the real THX V3 `SetCaptureHighpass` and `SetCaptureHighpassHz` values with read-back. Live on the Kraken V4 dongle: moving the slider from 200 Hz to 270 Hz logged `THX V3 API mic high-pass on applied and read back` and `THX V3 API mic high-pass frequency 270 Hz applied and read back`; the toggle showed ON and 270 Hz. THX surround, mic noise cancellation, mic sensitivity and mic volume normalization stay shown on the Kraken V4 whenever the THX container is present.
- **Clips Save clip now**: the button and the save-clip shortcut now arm the replay buffer when it is off, wait for real video, save the clip and write one status line each. Live with the buffer Off: both paths logged `Replay buffer started for Save clip now` then `Clip saved: Clip_20261223_090529.mp4 (0.5 s, 0.1 MB)` and `Clip_20261223_090552.mp4 (0.5 s, 0.1 MB)`; both files were written to the Clips folder. A recording started and stopped by a shortcut saved `REC_20261223_090617.mp4 (3.1 s, 1.3 MB)`.
- **Visualizer**: audio comes only from WASAPI loopback of the default Windows playback endpoint; there is no simulated source and no fake screen. A new unit test feeds real 1 kHz and 4 kHz PCM to the analyzer and checks that the matching band peaks and silence decays to zero. Live LED streaming needs the wired Kraken V4 (USB `0x056B`), which is not connected on this PC (only the wireless dongle `0x056C` is present); the page shows that reason and draws no start control for the dongle.
- **Macros**: Play once, Repeat N times, Hold and Toggle are real modes; a macro can be bound to a Key combo (at least one of Ctrl/Alt/Shift plus one key; a bare key is refused) or a Mouse button and fires from a 50 ms global key-state poll. Live: `Ctrl+Alt+J` was saved on a macro and fired Play once (`started (1 events, Play once x 1 pass(es))`), Hold started while held and logged `released; hold run stopped.`, and Toggle started and stopped on the second press (`toggled off by trigger Ctrl+Alt+J.`). The Repeat N pass count is checked by a unit test.
- **Profiles**: Add program stores executable names on the selected profile. Live: adding `notepad.exe` to Night Shift saved the chip and `linked_apps: ["notepad.exe"]`; starting Notepad logged `Auto-switch: 'notepad.exe' (notepad.exe) is running. Loading profile 'Night Shift' by itself.`; closing Notepad with Restore previous profile on exit enabled logged `Auto-switch: 'notepad.exe' exited. Restoring the previous profile 'Default'.`
- **Shortcuts**: the key field accepts only A-Z and warns about duplicate, missing-modifier or empty keys; warned rows never fire (duplicates and invalid keys are skipped by the poller). All actions run on the real global hotkey and the shortcut poll keeps running while the window is hidden in the tray, so Open Synapsis window restores it. Live: `Ctrl+Alt+K` opened the Synapsis window, saved a clip, and started/stopped a recording as the action was changed, and the action was saved in the state file.
- **Chroma Apps**: Scan now scans running processes for Chroma SDK lighting controllers, lists them, locks and grays our lighting controls, names the controlling app in the banner and logs the scan result; the Chroma Apps page now also shows the last scan result. Live: Wallpaper Engine (pid 9856) was listed and named in the banner, Effects controls were disabled, Resume override unlocked them, Pause relocked them; Scan now logged `Manual scan: Chroma Apps scan complete: 1 app controlling lighting — Wallpaper Engine (pid 9856).` Chroma Sync also includes the Logitech mouse and RedDragon keyboard through the same brand lighting commands.
- **Sidebar**: the duplicate entry check passed after the new sections; the 17 tabs each appear once under their own section heading (BOOSTER & CLIPS, CHROMA, AUTOMATION & SYSTEM, and the rest).
- **Chroma Effects**: all 13 cards are shown (Off, Static, Breathing, Spectrum Cycling, Wave, Reactive, Ripple, Starlight, Fire, Wheel, Gradient, Sweep, Morph). Each card was clicked live on the G502 HERO and the RedDragon RGB Keyboard and logged a real write and read-back; effects a brand cannot run are plainly mapped to its nearest firmware mode, while the wired Kraken V4 keeps its streamed app-rendered effects.
- **Updater proved**: the released v0.5.1 exe (`6218d165e3493dec3ca6ecdf8e97577dec90260756efda3066bbfa97f5e88ae3`) reported `Update available: v0.6.0 (fyzenon asset synapsis.exe, 13441024 bytes). Installed: v0.5.1.` with `--update-check`. `--update-install` reported `Update v0.6.0 downloaded from the fyzenon/synapsis release, SHA-256 verified (c06d294ee1552b3a7e788a9c45b731b5672300d7cfd0ab2a613a9128dc435e14), and ready.`; the restart helper swapped the exe in 9 s. The replaced exe matched `c06d294ee1552b3a7e788a9c45b731b5672300d7cfd0ab2a613a9128dc435e14`, `--version` reported `synapsis 0.6.0`, the restarted app logged `Synapsis v0.6.0 started.`, and `--update-check` said `Synapsis is up to date: installed v0.6.0, latest release v0.6.0.`

## What's new in v0.5.1

- **System color follows live**: when Theme Color is System, a Windows app light/dark change applies at once, even while the Synapse window is already focused. The hidden HID watcher window handles `WM_SETTINGCHANGE` and wakes the UI; no polling timer and no extra thread were added. Verified live with the window focused on the released v0.5.1 build: Windows dark -> light -> dark applied at 5.5 s and 7.0 s of the session (the first pre-release run logged 5.3 s and 7.1 s) and logged `Theme: System color followed the Windows app theme (now light).` and `Theme: System color followed the Windows app theme (now dark).` while the window stayed in the foreground.
- **Wrapped notes fixed**: Settings card notes inside the two-column layout now keep normal word spacing when a long line or path wraps. Before, justified columns stretched words in Data and Backups (`B a c k u p s  g o  t o`), Live write guards, Reset, Compatibility honesty, Language and Migration. The System color help text now says it updates while Synapse is focused. The Settings page was re-checked in all 10 design/color combinations; all 10 started with 0 warnings.
- **All 18 pages viewed in every remaining design pair**: 144 pages across Synapse Dark, GHub Dark/Light, Adrenalin Dark/Light, Nvidia Dark and RedDragon Dark/Light were captured and read (all `opened=1 warns=0`). No clipped text, overlapping controls or unreadable text remain after the Settings fix.
- **Update controls clicked on released v0.5.0**: Settings > Check For Updates and the tray right-click Check For Updates item were both clicked for real. Both logged `Updater: Synapsis is up to date (v0.5.0; latest release is v0.5.0).` and Settings showed `Latest release check: Synapsis is up to date (v0.5.0; latest release is v0.5.0).`
- **Long tray idle**: measured on the running released v0.5.0 app (PID 23344) before the final v0.5.1 swap; the idle and watcher paths are unchanged. The window was closed to the tray for 8 min 48 s (trimmed to 11.2 MB working set on hide). A 180.3 s CPU sample then measured 0.0156 s CPU = 0.0087% of one core (0.0014% of all six cores), working set 16.1–16.3 MB, private 337.5 MB, 11 threads, 986 handles. After the tray spell the G502 HERO read lighting Zone 1 (DPI indicator) and Zone 2 (Logo) both Cycle 8000 ms 100% and active DPI Stage 3 3200 DPI; switching to Stage 2 read back `2400 DPI` and `Active DPI index 1 set and read back` with both lighting zones set to Cycle and read back, then Stage 3 was restored (`3200 DPI`, `Active DPI index 2 set and read back`). The RedDragon keyboard read its lighting header after the tray spell: Winding paths, brightness 50%, colour #A0A0A4, speed 5, direction 255, multicolour off.
- **Updater proved again**: the released v0.5.0 exe reported `Update available: v0.5.1 (fyzenon asset synapsis.exe, 13322752 bytes). Installed: v0.5.0.` with `--update-check`, downloaded v0.5.1 with `--update-install`, matched its SHA-256 (`6218d165e3493dec3ca6ecdf8e97577dec90260756efda3066bbfa97f5e88ae3`), swapped its exe with the restart helper, restarted and logged `Synapsis v0.5.1 started`; the replaced exe matched the release hash, `--version` reported 0.5.1 and `--update-check` said `Synapsis is up to date: installed v0.5.1, latest release v0.5.1.`

## What's new in v0.5.0

- **Theme Design**: Settings has a Theme card with five designs: **Synapse** (the existing look), **GHub** (Logitech G HUB), **Adrenalin** (AMD Adrenalin), **Nvidia** (dark, tight rows, small caps labels) and **RedDragon** (RedDragon keyboard software). Every design keeps the same pages, features and controls; only colours, spacing, card shapes and layout change.
- **Theme Color**: Dark, Light and System (follows the Windows app theme). Each of the five designs has its own light palette. The choice applies at once, is saved in `state.json`, and is logged at startup (for example `Theme: Nvidia design, System color (dark palette)`).
- **Lower idle use**: rendering is event driven. Background process scans run every 3 s and the expensive Razer/Chroma app scan every 12 s; both pause while hidden in the tray. Tray, updater, hot-plug and dongle events wake the UI directly, and the visualizer and clip polling schedule only what they need. No extra threads were added; the thread count stays at 20.
- **Close to tray**: the close button now keeps a minimised, taskbar-less window and trims the working set. Close-to-tray idle measured 0.000 s CPU over two 20 s samples with 14.7–15.0 MB working set (v0.4.0 visible idle: 1.172 s over 20 s, 280.1 MB; v0.5.0 visible idle: 0.156–0.344 s over 20 s, 281.2 MB on this PC with 6 cores).
- **Startup hidden**: a `--startup` launch with **Start hidden in the tray** ON starts off screen without a taskbar button, is cloaked with DWM, does not appear on screen, and stays paintable for its 3 s warm-up frames. A 10 s sample taken 4 s after launch (after the warm-up) measured 0.000 s CPU and about 10 MB working set. Tray **Open Synapsis** restores the saved position, maximised state and taskbar button. If DWM cloak is not available, the window stays off screen without a taskbar button rather than being minimised during warm-up.
- **Updater proved again**: the released v0.4.0 exe reported `Update available: v0.5.0` with `--update-check`, downloaded v0.5.0 with `--update-install`, matched its SHA-256 (`fc02671f5610b8ceff9da7c015132aa9ff645212b473578247d288c3ba09e3ee`), swapped its exe with the restart helper, restarted and logged `Synapsis v0.5.0 started`; the replaced exe matched the release hash, `--version` reported 0.5.0 and `--update-check` said up to date.

## What's new in v0.4.0

- **Grouped sidebar**: the left sidebar now has four section headings (SYNAPSE, CHROMA, PERFORMANCE, AUTOMATION & SYSTEM) with each existing tab indented below its heading. Page names, larger text, the cleaned-up look, the profile selector at the bottom and the rounded-square lighting tiles are unchanged. All 17 tabs fit at the normal window size (checked in a live window at 1360×912); the tab list scrolls only when the window is too short to show every section.
- **Startup visibility fix**: the window starts hidden only when Windows launches the startup entry, which now passes `--startup`. Opening `synapsis.exe` directly (double-click, shortcut or command line) always shows the window, even when **Start hidden in the tray** is ON. There is still one HKCU Run entry and one **Exit Synapsis** tray command. The old HKCU Run value is updated in place to `"<exe>" --startup`. The release exe stays a GUI-subsystem program, so no console window opens.
- **Lighting verified again**: both devices are detected with real lighting controls. Every mouse zone control and every keyboard lighting control was set on the real devices, read back, and the original look was restored (see Notes).
- **Updater proved end to end**: a fresh v0.3.0 build (new code compiled with version 0.3.0) checked for updates, downloaded v0.4.0, verified its SHA-256, swapped its exe with the restart helper, restarted, and reported v0.4.0. `--update-check` is tested too. New CLI option: `--update-install` runs the same update path as the Settings button without a click.

## Settings apply automatically

There are no Push, Apply or Read buttons. Every setting change goes straight to the device, like Razer Synapse:

- Changes are found by comparing the active profile with a per-device snapshot taken when the device list is built. Opening the app or hot-plugging a device writes nothing, and Windows or headset volume is never changed at startup.
- Changes are coalesced per device (at most one write every 140 ms while a slider is dragged, with a trailing write so the final value always arrives).
- Each change writes only its own setting with a read-back check. A read-back or write error shows an error notice and is written to the log.
- Loading a profile or syncing devices resets the snapshot, so programmatic loads do not double-push.

### Live microphone volume

The "mic on" chime used to play because the headset was reinitialized on every push. The THX V3 device is now initialized once per process, and capture/render bindings are set once. Microphone volume and mute write one Windows endpoint value each, with a read-back of only that value, and never reset the default device. The chime never plays for a setting change.

## Logitech G502 HERO / G HUB parity (v0.3.0, lighting re-verified in v0.4.0)

Tested on a real G502 HERO (`046D:C08B`, HID++ device index 0xFF, report rate 1000 Hz, active DPI 3200):

- **Performance tab**: DPI (up to 5 stages, 100–25600 in 50 DPI steps), DPI-shift stage selector (Sniper/G6 hold stage, stored in profile byte 2), report rate (125/250/500/1000 Hz), and onboard memory.
- **Onboard memory**: 5 profile slots read from HID++ 0x8100, decoded (name, DPI stages, default index, shift index, report rate, 11 normal + 11 G-Shift button bindings, two LED blocks). Profile 1 is active. Onboard mode writes the whole profile with the untouched bytes preserved, fixes CRC-16/CCITT, verifies the read-back, switches to onboard mode, selects the profile, sets the active DPI index and reads live DPI back. Profiles can be renamed (UTF-16LE name at bytes 160..207, CRC checked), enabled or disabled in the directory (sector 0) with CRC verification; the current profile cannot be disabled. Profile 2–5 data stays untouched when disabled.
- **Lighting tab**: two zones (DPI indicator = zone 1 / location 1, logo = zone 2 / location 2), each with Off, Solid, Breathing (colour, period, intensity) and Cycle (period, intensity). Live changes use 0x8070 `setZoneEffect` and read back with `getZoneEffect` / `getZoneColor`. In Onboard mode the matching 11-byte LED blocks (logo at offset 208, DPI indicator at offset 219) are also stored in the active profile.
- **Controls tab**: all 11 button slots on two layers (Normal and G-Shift): Disabled, mouse buttons, keyboard key + Ctrl/Shift/Alt/Win, media keys, DPI shift, DPI up/down/cycle/default, profile cycle/next/previous, G-Shift hold, scroll up/down. Bindings are written into the active onboard profile.
- **Software mode**: DPI and report rate use live HID++ commands (0x2201 `setSensorDpi` / 0x8060) and lighting uses live 0x8070. Button remaps need onboard memory, so the Controls page shows them read-only with a clear message in Software mode.
- HID++ 0x8071 RGB effects are not used. HID++ macros (0x8100 macro format) are not implemented, and G HUB software-mode button remaps and macros need a software input hook that Synapsis does not run; these are stated on the Controls page. G HUB's `lighting_sleep` idle-lighting setting has no verified device command here and is software-only. This wired mouse has no battery or power-saving controls. G HUB button-card guidance is not needed: the onboard profile bytes are authoritative and match the G HUB configuration read on this PC.

## RedDragon K582RGB V2 / RedDragon software parity (v0.3.0, lighting re-verified in v0.4.0)

Tested on the real keyboard (`320F:5000`, EVision layout 1, vendor HID collection usage page `0xFF1C`, usage `0x0092`, 64-byte reports):

- **Lighting tab**: all 19 effect codes with names from the installed RedDragon language file (Go with the stream, Clouds fly, Winding paths, The trial of light, Breathing, Normally on, Pass without trace, Ripple graff, Fast run without trace, Snow winter jasmine, Flowers blooming, Swift action, Hurricane, Accumulate, Digital Times, Both ways, Surmount, Fast and the Furious, Custom per-key), brightness 0–4, speed 0–5, direction 0–3, multicolour flag, header RGB colour. Header writes use begin/end commands around a config-memory write at offset 0 and read the 8-byte header back.
- **Per-key colours**: 6 × 21 grid of rounded squares covering 126 LEDs (index = row × 21 + column). Brush colour picker, click-to-paint, Fill all, All off, Match effect colour. Writing sends only the changed 54-byte packets at offsets 0, 54, ... 324 (command 0x11) and reads all 126 colours back with command 0x10. Painting selects Custom per-key (mode 20).
- **Controls tab**: key-table remaps (126 entries at offset 0xC0) for keyboard keys, modifier keys, media/shortcut usages, Disabled, and restore default, plus a Windows-key lock switch. Writes are one 3-byte entry between begin/end commands and are read back.
- **Not possible on this hardware / not exposed**: macros, hardware onboard profiles, vendor game/scene profiles and USB report rate have no documented EVision layout-1 command here, so no controls are shown for them. The installed RedDragon software can only do those through undocumented or separate paths. The keyboard stays info-only for those features.

## Beyond vendor parity

- Up to 5 DPI stages and per-stage DPI shift on the mouse (G HUB uses the same 5 slots).
- Mouse + keyboard colour sync: one colour picker sets a matching solid colour on both the Logitech mouse zones and the RedDragon keyboard in one step.
- Application profiles now apply saved Logitech and RedDragon settings to the real hardware when a profile is loaded, together with Razer devices. Saved Logitech button, lighting, DPI and report-rate values and RedDragon lighting, per-key and key-table values are pushed with the same read-back checks.
- Per-key lighting on the keyboard and two independent lighting zones on the mouse.
- Existing Synapsis macro editor for software macros is unchanged; it does not write hardware macros into either device.

## Notifications and tooltips

- In-app success and debug notices are **off by default**. Only errors are shown. Settings > Notifications has a switch to turn notices back on. Connection notices have their own setting (Wired only, Wireless only, Both, None).
- Every `?` help mark shows its explanatory text on hover and on click. Other controls show a short tooltip after the pointer rests still for about one second.
- Audio Guard and pause-during-games guards still block live writes when enabled.

## Built-in updates

Synapsis checks `https://api.github.com/repos/fyzenon/synapsis/releases/latest` quietly at startup and can check on demand from **Settings > Updates > Check For Updates** or the tray icon right-click menu **Check For Updates**.

When a newer release exists:

1. Only assets listed in that release are used, and their URLs must start with `https://github.com/fyzenon/synapsis/releases/download/`.
2. `synapsis.exe` and `synapsis.exe.sha256` are downloaded over HTTPS (WinHTTP, redirects allowed only after the release URL is validated).
3. The file must be a Windows executable (MZ header) and its SHA-256 must match the checksum from the same release. The written temp file is hashed again before use.
4. A small helper waits for Synapsis to exit, copies the new exe over the installed copy, starts it and deletes itself. The wait loop calls `%SystemRoot%\System32\tasklist.exe`, `find.exe` and `ping.exe` by absolute path, so a Git `usr/bin` entry in PATH cannot shadow Windows `find` and race the copy.

Synapsis is not code-signed, so an update is never installed without the release URL check and the matching SHA-256 checksum. If either fails, the installed app is left unchanged and the error is shown in Settings (and logged).

CLI check without download: `synapsis.exe --update-check`.
CLI install (same download, hash check, helper and restart as the Settings button): `synapsis.exe --update-install`.

v0.4.0 end-to-end test: a fresh v0.3.0 build (new code compiled with version 0.3.0, not the released v0.3.0 exe) reported `Update available: v0.4.0` with `--update-check`, ran `--update-install` (the same `perform_update` path as Settings > Check For Updates), downloaded the release assets, matched the SHA-256 from `synapsis.exe.sha256`, started the restart helper, had its exe replaced, restarted and logged `Synapsis v0.4.0 started`; `--version` and `--update-check` then reported v0.4.0 / up to date. The Settings button and tray menu click themselves were not clicked.

## Build and run

Windows with Rust stable (GNU toolchain on this PC):

```sh
cargo check --offline
cargo test --offline --lib
cargo build --offline --release
cp target/release/synapsis.exe dist/synapsis.exe
./dist/synapsis.exe --self-check
```

## CLI options

```
synapsis [OPTIONS]
  --help               Show help and exit
  --version            Print the version and exit
  --update-check       Check GitHub releases and print the result (no install)
  --update-install     Download, verify, swap the exe and restart (same as the button)
  --self-check         Run headless checks in a temporary data folder
  --scan               Read-only HID enumeration and process snapshot
  --data-dir <PATH>    Use PATH for state instead of %APPDATA%/Synapsis
  --page <NAME>        Start on a page: dashboard, devices, effects, studio,
                       performance, macros, linked, profiles, connect,
                       driver-lab or settings
  --startup            Used by the HKCU Run entry: hides the window only when Start
                       hidden in the tray is ON. Other launches always show it
  --hidden             Check override: start hidden in the tray for one launch
```

## Notes

- Synapsis never changes Windows or headset volume when it opens.
- Hardware writes only use documented or publicly captured protocol commands and always read back.
- Microsoft Defender SmartScreen may warn about the unsigned exe. Compare the SHA-256 of the downloaded `synapsis.exe` with `synapsis.exe.sha256` from the same release.
- Protocol details, status notes and verification scripts are in `docs/` and `STATUS.md`.
- v0.3.0 real-hardware verification (set, read back, confirmed, original restored and re-read): Logitech G502 HERO profile 1 save/CRC/read-back with DPI stages 1200/2400/3200/6400, active DPI stage, DPI-shift stage byte, report rate 500 Hz, both lighting zone blocks, normal and G-Shift button entries, live Solid/Breathing/Cycle zone effects (colour, period, intensity), profile 2 enable/select/disable, profile rename, software-mode DPI/report-rate/lighting writes and switching back to onboard mode. RedDragon K582: lighting header static and Custom per-key modes plus the original mode restored, brightness, speed, direction, multicolour flag, RGB colour, 126 per-key colour packets (including mode 20 in the same write bracket), key-table remap and Windows-key disable. Final restore check: mouse profile 1 and directory byte-for-byte, profile 1 active, onboard mode on, live DPI 3200, report rate 1000 Hz, both zones Cycle 8000 ms at 100%; keyboard header `03 02 05 FF 00 A0 A0 A4`, 126 colours and 126 key-table entries byte-for-byte.
- v0.4.0 real-hardware verification: mouse lighting detected as 2 zones, each listing effect IDs 0/1/10/3. For every zone, Off, Solid (colour), Breathing (colour, period, intensity) and Cycle (period, intensity) were set, read back and matched, and the active onboard profile LED blocks matched the live values with a valid CRC. Keyboard lighting detected over EVision; all 19 preset modes, brightness 0–4, speed 0–5, direction 0–3, multicolour 0/1, header RGB colours, click-one-key with auto mode 20, Fill all, All off and Use brush as effect colour were set and read back. Original look restored and re-read: mouse both zones Cycle 8000 ms at 100%, profile 1 and directory byte-for-byte, onboard mode, profile 1, DPI 3200, 1000 Hz; keyboard mode 3, brightness 2, speed 5, direction 255, flag 0, RGB 160,160,164, 126 colours (17 lit) and key table byte-for-byte.
- v0.4.0 startup check on this PC (a separate check instance ran beside the open old app): normal launch with Start hidden in the tray ON showed the window; `--startup` with the setting ON stayed hidden in the tray; `--startup` with the setting OFF (temporary data folder) showed the window. HKCU Run holds one Synapsis value: `"C:\Users\joema\Downloads\synapsis\dist\synapsis.exe" --startup`. The release exe is a Windows GUI-subsystem (2) program, so no console window opens.
- Not verified: physical button, key, tilt and sniper presses (software cannot generate them, so remaps and DPI shift still need a hand check), actual LED colours by eye (verified by device read-back only), RedDragon macros / hardware profiles / report rate (no documented layout-1 command, controls intentionally not shown), the keyboard Lighting page and the short-window scroll were not viewed by eye, the Settings > Check For Updates button and tray Check For Updates menu item were not clicked (the same updater code was run with `--update-install`), and the updater test used a fresh v0.3.0 build rather than the released v0.3.0 exe.
- Visual check in v0.4.0: a live 1360×912 window showed the grouped sidebar with all four section headings, all 17 tabs indented and visible above the profile selector, and the G502 HERO Lighting page with Zone 1 (DPI indicator) and Zone 2 (Logo), Off / Solid / Breathing / Cycle, Cycle period 8000 ms and intensity 100%.
- v0.5.0 theme and idle verification: all 10 design/colour combinations were launched in separate restarted processes on the Settings page, logged the expected design and palette, and were viewed in screenshots; all 10 contrast pairs pass unit checks. Synapse Light and Nvidia Light were also swept through all 18 pages with no warnings and readable screenshots. Live theme switches (GHub Light to Nvidia Light) kept working, and the G502 HERO changed DPI stage and lighting with read-back after the live switch and again after about 83 s hidden in the tray; the original stage (3200 DPI) was restored.
- v0.5.0 idle numbers on this PC (20 s samples): v0.4.0 visible 1.172 s CPU = 5.86% of one core, 280.1 MB working set, 335.7 MB private, 20 threads, 1001 handles; v0.4.0 close-to-tray used the old hidden window path and held one core at 100% with about 280 MB working set. v0.5.0 visible 0.156–0.344 s = 0.78–1.72% of one core (0.07–0.14% of all six cores), 281.2 MB working set, 337.3–337.4 MB private; v0.5.0 close-to-tray 0.000 s, 14.7–15.0 MB working set, 337.3–337.4 MB private; v0.5.0 `--startup` hidden 0.000 s, 9.8–10.0 MB working set, 336.3–336.4 MB private, 20 threads. Private commit stays in the same 332–337 MB range before and after; the tray saving is in working set and CPU.
- v0.5.0 startup hidden check: with a saved position of (333, 222) the cloaked window stayed at that position with DWM cloak = 1 and no taskbar button; tray Open cleared the cloak (cloak = 0) and showed the window at (333, 222). With a saved maximised state, tray Open restored a maximised window. Normal close/reopen and `--startup` hidden logs had 0 WARN/ERROR lines; the startup hidden CPU sample uses the same 10 s size as the tray and visible samples, but starts 4 s after launch to exclude the 3 s warm-up.
- Not viewed by eye in v0.5.0 (all covered in v0.5.1): all 18 pages of the eight GHub, Adrenalin, Nvidia Dark and RedDragon combinations (both Dark and Light for each design were viewed on the Settings page only, plus the palette contrast unit checks); Synapse Light and Nvidia Light had the full 18-page sweep. The Settings Check For Updates button and tray menu item were not clicked in v0.5.0; the same updater path was run with `--update-install` from the released v0.4.0 exe.
- v0.5.1 live System theme check: with Theme Color set to System (Adrenalin design), the window in the foreground, Windows dark originally, the test toggled HKCU `AppsUseLightTheme` to 1 then back to 0 and broadcast `WM_SETTINGCHANGE("ImmersiveColorSet")`. The first run (pre-release build) logged `now light` at 5.3 s and `now dark` at 7.1 s. The final v0.5.1 build was tested again with the same script: `Synapsis v0.5.1 started`, `now light` at 5.460 s, `now dark` at 7.020 s, window in the foreground both times, 0 warnings, original registry value restored.
- v0.5.1 page sweep: Synapse Dark, GHub Dark, GHub Light, Adrenalin Dark, Adrenalin Light, Nvidia Dark, RedDragon Dark and RedDragon Light each ran all 18 pages with `opened=1 warns=0` (144 pages). All screenshots were read by eye. The only defect found was the justified `card_note` spacing in Settings; after the fix, the Settings page was captured and read again in all 10 design/color combinations with the final v0.5.1 build (all `opened=1 warns=0`). GHub Light modules INSTALLED badges and RedDragon Light warning banners are pale but readable.
- v0.5.1 update control clicks: on the released v0.5.0 exe (PID 23344), Settings > Check For Updates was clicked at 18:23.145 and the tray right-click menu Check For Updates item was clicked at 19:29.201. Both logged `Update check started.` then `Updater: Synapsis is up to date (v0.5.0; latest release is v0.5.0).` and the Settings card showed the same up-to-date answer.
- v0.5.1 long tray idle and device response: measured on the running released v0.5.0 app (PID 23344) before the final v0.5.1 swap, since the idle, watcher and device paths are the same code as v0.5.1. The app was in the tray from 19:53.244 to 28:54.875 of the session (8 min 48 s). A 180.27 s sample (178 samples, 08:02:50–08:05:30 local) measured CPU total 36.484 -> 36.500 s, delta 0.0156 s = 0.0087% of one core (0.0014% of six cores), working set 16.1–16.3 MB, private 337.5 MB, 11 threads, 986 handles. After tray restore, the G502 HERO Lighting page showed Zone 1 DPI indicator and Zone 2 Logo both Cycle 8000 ms 100%, and the Performance page read 3200 DPI, Stage 3 of 4 active, report rate 1000 Hz. A stage change to Stage 2 read back 2400 DPI and logged `Active DPI index 1 set and read back` plus `Lighting zone 0/1 set to Cycle and read back`; restoring Stage 3 read back 3200 DPI and logged `Active DPI index 2 set and read back` plus the same two lighting read-backs. The RedDragon RGB Keyboard page read Winding paths, brightness 50%, colour #A0A0A4, speed 5, direction 255, multicolour off.
- v0.5.1 updater proof: a copy of the released v0.5.0 exe (SHA-256 `fc02671f5610b8ceff9da7c015132aa9ff645212b473578247d288c3ba09e3ee`, version 0.5.0) was run with a temporary data folder and mutex. `--update-check` printed `Update available: v0.5.1 (fyzenon asset synapsis.exe, 13322752 bytes). Installed: v0.5.0.`; `--update-install` printed `Update v0.5.1 downloaded from the fyzenon/synapsis release, SHA-256 verified (6218d165e3493dec3ca6ecdf8e97577dec90260756efda3066bbfa97f5e88ae3), and ready. Synapsis will restart to finish the update.` The restart helper replaced the exe (new SHA-256 matched the release asset), restarted it, and the new log began `Synapsis v0.5.1 started.` with `Updater: Synapsis is up to date (v0.5.1; latest release is v0.5.1).` Afterward the replaced exe reported `synapsis 0.5.1` and `Synapsis is up to date: installed v0.5.1, latest release v0.5.1.`
