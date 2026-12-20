# Synapsis notes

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
