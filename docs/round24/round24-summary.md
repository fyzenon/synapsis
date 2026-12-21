# Round 24 - wireless power saving timeout fixed; full UI review

Final build: `dist/synapsis.exe`, 12,603,392 bytes, SHA-256 `26c0fbc446ae3e5b92600488222e9c32b42c8d85d7ef0e456ee49705c51803e5`.
HID proof: `verification/round24-power-hid.log`. Screenshots: `screenshots/round24-*.png`.

## 1. Wireless power saving slider (reported bug)

### What was wrong today

- The old code sent GET `0xAC` as the read command. `0xAC` is a SET id, so a "GET" was a
  zero write, not a read. The real read is GET `0x2C`.
- On the wired headset (`0x056B`) the old path skipped the write ("wired has no wireless
  timeout"), so the slider was never sent there.
- The generic audio `apply` wrote the timeout too. On the dongle (`0x056C`) every Apply,
  profile load or automatic restore could overwrite the timeout with the stored default.
- The Power tab had its own Apply button that ran the whole audio Apply (EQ, game/chat,
  mic, THX), so pressing it changed other settings.

### Fix

- Protocol (`src/driver/protocol.rs`): `K64_CMD_GET_WIRELESS_TIMEOUT = 0x2C`,
  `K64_CMD_SET_WIRELESS_TIMEOUT = 0xAC`, `k64_decode_timeout_minutes` (0 = off,
  15..60 = minutes, other values rejected). SET frame payload is selector `00`, value
  `TO` (`01 TO 00 00 00`), on the 64-byte report-0x02 frame (`02 00 <seq> ... ac 00 01 <TO>`
  on wired flag `0x00`, `... 00 80 ac 00 01 <TO>` on dongle flag `0x80`).
- Driver (`src/driver/mod.rs`): new `read_kraken64_wireless_timeout` (GET 0x2C) and
  `set_kraken64_wireless_timeout` (link check on 0x056C, SET 0xAC, requires status `0x02`,
  then GET 0x2C read-back must match). The timeout is removed from
  `apply_kraken64_audio_inner`; no other apply, profile load or restore writes it.
  The probe asks GET 0x2C on both links and reports the value.
- App (`src/app/mod.rs`, `src/app/devices.rs`, `src/app/widgets.rs`): the POWER tab
  syncs GET 0x2C when it opens or is re-entered (`sync_wireless_timeout_key`), shows the
  headset value, and sends SET 0xAC on toggle click or slider release
  (`razer_slider_i32_commit` returns changed/committed). On error the control reverts to
  the last GET value. The Power tab `Apply` button is removed; `Read from headset` sends
  GET queries only. An amber note appears when 0x056C is unlinked.
- Self-check (`src/main.rs`) checks the GET 0x2C and SET 0xAC frames, the decoder,
  simulated read `0`, and that generic audio apply does not write the timeout. Tests in
  `src/driver/protocol.rs` and `src/driver/mod.rs` cover the frame/checksum and the
  "only its own method writes it on both links" rule.

### Live proof (wired Kraken V4 0x056B, flag 0x00, `verification/round24-power-hid.log`)

| Step | What was sent / received | Result |
| --- | --- | --- |
| Probe at startup | GET 0x2C | `00` (off) |
| Open POWER tab | GET `02 00 62 00 00 00 04 00 00 00 2c ...` | reply `02 02 62 ... 2c 01 01 00`; UI shows off |
| Click toggle ON | SET `02 00 63 00 00 00 05 00 00 00 ac 00 01 0f ...`, checksum `c6` | reply `02 02 63 ... ac 01 01 00` (status `0x02`); GET 0x2C reads `0f`; log "15 min accepted by SET 0xAC (status 0x02) and verified by GET 0x2C" |
| Drag slider to 29 | SET `02 00 65 00 00 00 05 00 00 00 ac 00 01 1d ...`, checksum `d2` | status `0x02`; GET 0x2C reads `1d`; log "29 min accepted ... verified by GET 0x2C" |
| SOUND tab Apply to headset | EQ preset `93 00 01 07`, game/chat `e4 00 01 0a`, THX V3 render + HID 0x9E/0x1E | no SET 0xAC frame; timeout stayed 29 |
| POWER tab Read from headset | 0x13, 0x15, 0x16, 0x55, 0x18, 0x19, 0xE5, 0x2C, 0x1E GETs + THX getters | no SET frame; "Headset read (GET only, no value written)" |
| Close + reopen app | Probe GET 0x2C = `1d`; POWER tab GET 0x2C reply `2c 01 01 1d` | log "Power tab shows the headset value: wireless power saving timeout 29 min (GET 0x2C)"; screenshot `round24-reopen-power-29min.png` |
| Restore toggle OFF | SET `02 00 6c 00 00 00 05 00 00 00 ac 00 01 00 ...`, checksum `c6` | status `0x02`; GET 0x2C reads `00`; state `wireless_timeout_min: 0`; device left as found |

Microphone-only Apply live check (same log, section 9): four microphone SET frames only
(`96 00 01 01` mic EQ, `99 00 01 08` sidetone level, `98 00 01 00` sidetone enable,
`e9 00 01 00` mic mute), then GET read-backs, then THX V3 capture-only. No playback EQ,
game/chat, 0x9E or 0xAC write.

Dongle 0x056C: the same frames use flag `0x80`. The dongle was present but unlinked
(GET 0x20 no reply), so a live dongle SET could not run; unit test
`wireless_timeout_is_written_only_by_its_own_method_on_both_links` covers the frame
with flag 0x80, and the dongle unlinked path shows the amber banner and sends nothing.

## 2. Full UI review - every broken or fake control found and fixed

Method: four read-only code audits (Devices/Sound/Mic/Power/Demo; Lighting/Effects/Studio/
Visualizer/Chroma Connect/Chroma Apps; Performance/Driver Lab/Settings/Profiles/Linked;
Macros/Clips/Shell/tray/widgets) plus live app driving of the changed device controls,
self-check, unit tests and build. Items marked "live" were driven in the real app this
round; the rest are code fixes with test/self-check coverage.

Device pages (Kraken V4)

1. **Wireless power saving slider (POWER)** - fake: sent GET 0xAC (zero write), never wrote on
   wired, showed a stored value not the headset. Fixed: GET 0x2C read on open, SET 0xAC on
   toggle/slider release, read-back check, revert on error. Live proof above.
2. **POWER tab Apply button** - ran the full audio Apply (EQ, game/chat, mic, THX), so it
   changed unrelated settings. Removed; the tab has `Read from headset` only. Live: GETs only.
3. **POWER tab Read from headset** - now reads GET 0x2C with the other GETs and writes nothing.
   Live: log shows GET-only.
4. **SOUND tab Apply to headset on the dongle path** - wrote the timeout (and could overwrite
   the user's value). Removed from generic apply; live wired Apply sent no 0xAC frame, and the
   unit test checks both links.
5. **MIC tab Apply to headset** - wrote playback EQ, game/chat balance, HID 0x9E speaker EQ
   status and the timeout while labelled as microphone controls. Now mic-only HID
   (`apply_kraken64_audio_mic_only`: mic EQ, sidetone, headset mic mute) + THX capture-only
   (`apply_kraken_thx_capture_only`), no 0x9E, no timeout. Live proof above; toast and log say
   playback settings were not written.
6. **DEMO tab STEREO / THX SPATIAL AUDIO switch** - called the full audio apply (EQ, game/chat,
   mic, timeout). Now `push_thx_render_key`: THX render controls + 0x9E/0x1E only, nothing else.
   Also disabled under Audio Guard with a reason.
7. **DEMO tab play glyph** - click did nothing visible. Now shows an info toast.
8. **SOUND tab volume / mute controls under Audio Guard or a game/fullscreen app** - could be
   moved while the endpoint block refused the write (label said disabled path, controls were
   active). Now disabled with an amber note; headings and Apply notes tell which settings each
   Apply changes. Windows playback/mic volume and mute are still written only by their own
   controls and Apply.
9. **MIC tab volume / mute** - same fix: disabled when endpoints are blocked with a reason.
10. **MIC tab sidetone slider** - value was rounded/mapped off the hardware steps. Now 0..15
    direct steps (`8/15 hardware steps (0x99)`), matching GET 0x19 values.
11. **MIC/SOUND "Game Profiles" row** - read the wrong settings map; now uses
    `device_settings.get(key)`.
12. **LIGHTING tab effect pickers** - PRIMARY/COLOURS pickers appeared for effects that ignore
    them (Starlight was listed twice, Wave, Reactive second colour). Fixed: Starlight duplicate
    removed, Wave excluded, Reactive gets a "Two colours" checkbox, Breathing random ignores the
    pickers (live screenshot `round24-lighting-breathing.png` shows picker, Two colours, Random
    only where they apply).
13. **LIGHTING tab "LAUNCH CHROMA STUDIO"** - label promised Studio but did nothing useful.
    Now opens `Page::Studio` with the device selected. Live: `round24-studio-open.png`.
14. **LIGHTING tab legacy performance strip** - duplicated a disabled "wireless" checkbox and
    carried stale text ("0xAC on SOUND tab", "wired has no wireless timeout"). Duplicate
    removed; banner text now says DPI/polling/game-mode only and points to POWER (GET 0x2C /
    SET 0xAC, both 0x056B and 0x056C).
15. **INFO tab / Power tab texts** - updated to GET 0x2C read / SET 0xAC write on wired and
    dongle; no old "dongle only, 0xAC GET" wording.
16. **Dongle 0x056C unlinked** - The device detail shows an amber banner when the dongle has no
    linked headset; on the POWER tab the toggle and slider are disabled with the reason "No headset
    is linked to the 0x056C dongle. The timeout cannot be read or written until the headset
    links." The banner now says exactly what the queue sends (lighting and playback Audio/THX);
    microphone settings and the timeout are saved but not queued. Audio pending queue no longer
    lists the timeout (it is not written by Apply).

Global widgets and shell

17. **Slider and toggle widgets while disabled** - `razer_toggle` and the slider changed local
    state even when `ui.is_enabled()` was false, so grayed controls could change values.
    Now they check `ui.is_enabled()` first; slider has `razer_slider_ex`,
    `razer_slider_commit`, `razer_slider_i32_commit` (release-commit) helpers.
18. **Header back / forward arrows** - clickable-looking but did nothing. Now grey labels.
19. **Apps-grid `▦` button** - dead. Now opens Modules.
20. **Kraken device profile block / Back button** - profile block now opens Profiles; Back
    returns to My Devices. (Live: used Back/Open device.)
21. **Shell hotkey combo matching (`combo_held`)** - a combo could fire from a superset of
    modifiers (e.g. Ctrl+Shift+A pressed while binding Ctrl+A) and with no real modifier.
    Now requires an exact modifier match and at least one modifier.
22. **Gamer Room duplicate keys** - the same key could be listed twice; now deduped.
23. **Kraken V4 merged device** - `lighting_devices()`, `chroma_sync_apply` and `load_profile`
    now use `listed_devices()` so the merged wired/dongle device is not duplicated or targeted
    twice.

Other pages

24. **CHROMA EFFECTS strip DASHBOARD button** - dead control; now a label. PRIMARY picker only
    shown for Static/Reactive; dead "Reverse / dual tone" checkbox removed; Reactive fade
    checkbox and picker only shown when live; software-effect note corrected.
25. **CHROMA STUDIO** - button renamed "Push studio frame"; switching tools now clears
    `studio_shape_start` (a half-drawn shape could capture clicks in the new tool); colour
    pickers only shown for effect kinds that use them; Two colours checkbox for
    Breathing/Reactive/Starlight; no pickers for Off/Spectrum/Wave/Wheel. Live: Studio page
    opened from the LIGHTING button (`round24-studio-open.png`).
26. **VISUALIZER** - Start was offered for devices/links that cannot stream (non-Kraken,
    unlinked 0x056C). Now blocked with a reason, toggle disabled, and `start_visualizer`
    rejects 0x056C.
27. **CHROMA CONNECT status labels** - "HID frames sent" and "Target" claimed a wired
    Kraken V4 target from a remembered key even when no wired headset was connected. Now
    checked with `wired_target(app).is_some()` and shows "No wired Kraken V4 (0x056B)
    connected" otherwise.
28. **PERFORMANCE page** - dead strip buttons became labels; Kraken V4 removed from the
    performance device list (it has no DPI/polling/haptics commands); status line and counts
    corrected; LIVE badge now shows SIMULATION unless `EngineMode::LiveArmed`; audio endpoint
    row checks real Kraken presence instead of a hard-coded label.
29. **MACROS page** - legacy `HoldToRepeat` / `Toggle` repeat modes were dead (no working
    playback loop); they migrate to `RepeatCount`, and `RepeatMode::all()` returns the two
    working modes. The macro name is normalised when focus leaves, not on every keystroke.
    Restart preview and Stop preview are separate flags. Invalid key steps are detected,
    warned and block live Play with a reason; "Add step" rejects an invalid key with a toast.
    Custom colour picker now marks the profile changed (`.changed()`).
    `platform_windows.rs` vk names accept ArrowUp/Left/RightShift/Ctrl/Alt/Meta and ARROWUP
    forms; driver worker reports macro errors (`take_macro_error`) and validates live macro
    events before starting.
30. **CLIPS page** - hotkey parser accepted junk and modifier-less keys; `parse_hotkey` now
    requires at least one modifier and rejects unknown/duplicate parts (new tests in
    `src/clipper.rs`); the hotkey field shows a validation warning and the note matches the
    rule. Case-only rename now goes through a temp file instead of a no-op rename.
31. **PROFILES page** - custom colour picker now sets `p_changed` so the edit persists.
32. **SETTINGS page** - dead strip buttons became non-interactive labels.
33. **LINKED GAMES** - the fake static `GAMES`, `DEVICES` and `All games` strip buttons were
    changed to plain labels; the shared slider/toggle disabled-state fix applies here too.

Follow-up fixes from the Round 24 audit (commit after `a5db1be`)

34. **DEMO tab STEREO / THX SPATIAL AUDIO switch** still wrote bass boost, sound normalization
    and voice clarity (the render block) while the text said "only THX Spatial Audio". New
    `apply_kraken_thx_spatial_only` calls only `SetRenderSpatialProcessing` with its getter
    read-back; `push_thx_render_key` then syncs HID 0x9E/0x1E only. The switch text now lists
    the controls that are not changed. Live on the final build (`verification/round24-followup-demo.txt`):
    STEREO -> "THX V3 API spatial control applied and read back: THX Spatial Audio off. Bass
    boost, sound normalization, voice clarity and all microphone controls were not changed",
    HID 0x9E 1 accepted, GET 0x1E = 1; THX SPATIAL AUDIO -> pre-clear 0x9E 0 / GET 0x1E 0, spatial
    on, 0x9E 0 / GET 0x1E 0; 0 other HID SET frames (EQ, custom EQ, game/chat, mic EQ, sidetone,
    mic mute, timeout). Restored to THX Spatial Audio on (screenshot `round24-demo-thx-only.png`).
35. **POWER tab value freshness** - the GET 0x2C sync state lived in egui temp memory and was
    cleared only while another device sub-tab rendered, so leaving Devices by the sidebar and
    returning to POWER could show the saved value without a new read; a failed read was hidden.
    State now lives in `SynapsisApp` (`power_synced_key`, `power_confirmed`, `power_pending`,
    `power_read_error`), clears when leaving the tab, device or page, and POWER re-reads GET 0x2C
    on every entry (first open, tab re-entry, sidebar return, device switch). A failed read shows
    "Not read from the headset: <reason>" and disables the toggle and slider until `Read from
    headset` succeeds. Live: `verification/round24-followup-reentry.txt`.
36. **Unlinked dongle queue wording** - `push_audio_key_mic` said microphone settings were queued
    but the queue calls `push_audio_auto_result` (playback HID + THX render only). Messages now
    say microphone settings and the timeout are not queued; the queue sends lighting and
    playback Audio/THX. The duplicated toast/dongle handling moved to one helper
    (`finish_audio_apply`); dead `push_audio_key` / `push_audio_key_result` wrappers removed.
37. **Breathing Random renderer** - the note said random ignores the colour pickers, but the
    renderer used `color1` for LEDs whose hash was <= 0.6. Random now picks a fresh colour per
    LED for every breath and never reads the pickers (`src/core/lighting.rs`).
38. **Non-Windows THX stub** - `#[cfg(not(windows))] mod imp::apply` now has the same five
    parameters as the Windows build (render, capture, spatial-only).
39. **Result box wording** - the shared status box on the POWER tab was titled "LAST AUDIO
    ACTION"; it is now "LAST RESULT" (and "ACTION STOPPED" on errors).
40. **Selector wording** - the SET 0xAC frame is described one way in the code and docs: bytes
    `00 ac 00 01 TO` (`frame[11]=0x00`, `frame[12]=0x01`, `frame[13]=TO`).

Not changed / audited clean: `src/driver/audio_endpoints.rs` (no issue found).
Driver Lab note: its target list shows the merged Kraken device (one entry), so raw 0x056C
selection while a wired 0x056B is also present is not possible; this is a lab limitation,
not a fake control. `Chroma Apps` unused-import warning is pre-existing.

## 3. Checks on the final build

- `cargo test --release`: 132 passed, 0 failed.
- `--self-check`: 34 passed, 0 failed.
- `--watch-check`: 3 passed, 0 failed.
- `--probe-devices`: exit 0 (wired 0x056B wireless timeout GET 0x2C answered `00`; unlinked
  0x056C stopped early with the named no-link state).
- `--handle-loop-check`: 300/300 pushes, handles 158 -> 158, PASS.
- `verification/round24-checks.txt` holds the command output on the final build;
  `verification/round24-power-hid.log` holds the live HID frame/reply proof (done on build
  `a5db1be`); `verification/round24-followup-reentry.txt` and
  `verification/round24-followup-demo.txt` hold the live proof on the final build for the
  POWER re-read on sidebar return and the spatial-only DEMO switch. The microphone-only Apply
  HID/THX functions did not change after `a5db1be` (only the toast/dongle helper moved).

## 4. What needs Joseph on hardware

1. **Dongle 0x056C with a linked headset:** unplug the USB cable (or link the headset to the
   dongle), open Devices > Kraken V4 > POWER, move the slider to 30 and back, and check
   `synapsis.log` for `TX ... (SET 0xAC)` frame with flag `0x80` and byte `ac 00 01 1e`, a
   status `0x02` reply, and a GET 0x2C read-back of `1e`. This is the only part of the timeout
   path not live-tested (the dongle had no linked headset here).
2. **By ear/eye:** confirm the headset sleeps after the set number of minutes and does not
   sleep with the toggle off (the value is proven on the wire, the actual sleep timing is not).
3. **Driver Lab dongle raw access:** try selecting the 0x056C dongle while wired is connected
   (see limitation above) if raw dongle probing is needed.
4. **Clips hotkeys / macros:** press one clip hotkey with a modifier and run one edited macro
   live to confirm the new validation and repeat-count migration behave as expected on your
   keyboard.
5. **Other Razer models:** untouched this round; keyboard/mouse/other-headset paths remain
   untested on hardware.
