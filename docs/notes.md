# Synapsis notes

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
