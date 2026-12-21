# Round 25 summary — live drive of every page and control

Final build: `dist/synapsis.exe`, 12,603,392 bytes, SHA-256 `0a8a0c787a1744054baefbdce945a0e5b560c3887fa29d5807c4b4d45a1fc96f`.
Headset: wired merged Kraken V4 (`0x056B`, 64-byte live). Test data dir: `%TEMP%\synapsis-r25`. No push.

## What was driven live
All pages were opened from the sidebar and checked for state on return. Full grid in `verification/round25-live/round25-grid.md`: **113 recorded control checks** (some rows group related controls); screens in `verification/round25-live/screens/`; log extracts in `verification/round25-live/logs/`.

A second pass ran the GUI from `dist/synapsis.exe` (where `ffmpeg/ffmpeg.exe` is present) on the same temp data dir: **CLIPS recording and saving worked live** (4.6 s, 3.0 MB `REC_20261220_231016.mp4`, toast "CLIP SAVED", storage updated; test clip deleted after capture). Disabled primary button styling was re-viewed on Macros (Preview/Play grey with reason). MIC sliders were re-driven after the fix (sidetone 8 -> 15/15, volume normalization 55 -> 85, restored); Enhancement sub-tabs, sliders, Bass Boost toggle, Apply and Read worked (THX V3 playback controls applied and read back).

- DASHBOARD: tabs, Rescan HID, Open Devices, Device Catalog quick links.
- DEVICES: card open, Push lighting, card/open-device buttons, profile dropdown.
- LIGHTING: 12 effects, ON/OFF, EFFECT dropdown, direction, speed/brightness sliders, colour picker, Push, Reset, Launch Studio. HID proof: TX connect 0x02, force chroma 0xE8, brightness 0xC1, direct 9-LED 0x0F/0x03, static 0xC0 accepted with retry.
- SOUND: EQ presets, band sliders, Reset, Read Windows levels (70/75), Read from headset (GET only), Apply Game/Custom (0x93/0x95/0xE4 accepted), volume/mute, STEREO/THX (0x9E/0x1E), Sound Properties, Volume Mixer, balance, mic EQ buttons.
- MIC: capture volume/mute, HID mute, preview, Apply (mic-only), Read.
- ENHANCEMENT (sub-tabs, sliders, Bass Boost toggle, Apply THX read-back, Read GET-only), POWER (GET 0x2C off, SET 0xAC on/off with 59 min), DEMO (STEREO/THX V3 0x9E/0x1E), INFO.
- STUDIO: paint, Push custom frame + static, save effect "LiveTest".
- PROFILES: create, name/description, colour, save, restore toggle, load, dropdown switch, export/import/backup, add/remove program, duplicate/copy, delete without confirm (toast + fallback).
- MACROS: new, name/description, repeat dropdown, add Key tap step, Preview, Play live.
- CLIPS: Start/Stop recording (saved MP4 from dist build), quality/encoder/bitrate slider, mic toggle, hotkeys (valid + invalid warning), invalid save folder rejection. Save clip now on the target/release build showed the ffmpeg-missing error because ffmpeg exists only in `dist/ffmpeg/`; it was not clicked on the dist build (replay buffer was off). No Play control exists.
- SETTINGS: tabs, Start with Windows (HKCU Run added/removed), hidden tray, notifications, Audio Guard, Pause writes, Save now, Export backup, missing-import error.
- CHROMA EFFECTS: cards, ON, direction, speed, brightness, colour picker, Push (0x0F/0x03 + 0xC0), Chroma Sync (log + HID).
- CHROMA CONNECT: bridge on registers RzChromaBroadcastAPI64.dll, off unregisters.
- VISUALIZER: on/off, frame counter, silent-endpoint note.
- CHROMA APPS, PERFORMANCE, SENSA (disabled with reason), GAMER ROOM (push; disabled buttons), MODULES, LINKED GAMES, SHORTCUTS (opened), DRIVER LAB (Rescan HID, Query info, Read battery, Push current lighting, Send current audio settings, Encode chunks).

## Fixes
1. `src/app/widgets.rs` — `razer_slider_ex` used two separate widget/interaction allocations, so sliders lost their active id after a toggle or lost drag; now one `allocate_exact_size` with `Sense::click_and_drag`. Verified dead sliders now drag: LIGHTING brightness, CLIPS bitrate, SOUND/MIC sliders.
2. `src/app/widgets.rs` — disabled primary buttons used the accent fill and looked enabled (Macro Preview/Play with zero steps, Gamer Room "Add room device"). `primary_button` and `primary_button_with` now use neutral fill/border and normal text when disabled. Re-viewed live on Macros: Preview playback and Play live are grey/dim with the reason text below.

## Finds that were not bugs
- Profiles "Add program went to Night Shift": an automation focus click at (280,430) selected the Night Shift card. Both `notepad.exe` and `calc.exe` were added while that card was selected, and state matched the selection. The code builds the edit from the selected profile index. Add on Round25Test was not separately re-tested.
- Visualizer: 1 frame while running is expected with silence on the default endpoint; the UI states this.
- Header back/forward: grey non-interactive labels with tooltip; not part of this build.
- Legacy strip: not present for 64-byte Kraken V4.

## Checks (final build)
Saved in `verification/round25-checks.txt`: library tests 132 passed, 0 failed (the initial file captured only tail output; `--lib` rerun recorded 132 passed).
- `cargo test --release --offline`: 132 passed, 0 failed.
- `--self-check`: 34 passed, 0 failed.
- `--watch-check`: 3 passed, 0 failed.
- `--probe-devices`: exit 0; wired 0x056B answered, unlinked 0x056C stopped with the named no-link state.
- `--handle-loop-check`: 300/300 pushes, handles 158 -> 158, PASS.
Session: no panic lines; window Responding=True; playback 70% and mic 75% unmuted read back; state survived app restart.

## Not fully live / needs Joseph on hardware
1. **Dongle 0x056C timeout/raw access:** needs a linked headset to drive SET 0xAC and GET 0x2C on the dongle.
2. **By ear:** headset sleep after the timeout and audio output changes.
3. **Clips replay clip / play:** click Save clip now from `dist/synapsis.exe` with Replay buffer on to test the RAM-buffer path and Open clips folder; the page has no play control. Recording and saving were proven live.
4. **Clips fires / macro key output / Circle:** physical hotkey presses, macro key injection, and the dedicated Circle button need a human at the keyboard. Macro key output was only smoke-tested with a Key tap A step.
5. **Hold/Toggle:** the macro repeat dropdown only offers Play once / Repeat N times; the Shortcuts page was only opened, not driven.
6. **Other Razer models:** untouched; only Kraken V4 wired was tested.
