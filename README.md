# Synapsis

Synapsis is a clean-room Windows device control studio written in Rust with egui. It is a real replacement for Razer Synapse: it talks to devices directly over HID, Windows audio endpoints and THX V3, with no Razer services, no Razer account and no simulated controls.

This is the public source repository at **https://github.com/fyzenon/synapsis**. Release builds are published there as `synapsis.exe` with a `synapsis.exe.sha256` checksum.

## Supported devices and brands

| Brand | Backend | Shown controls |
| --- | --- | --- |
| Razer | Existing Razer HID protocols, THX V3, Windows endpoints | Lighting, performance (DPI, polling, power), button remap, headset audio, microphone, indicators, info. Razer Kraken V4 keeps its merged wired `0x056B` / wireless dongle `0x056C` behavior. |
| Logitech | HID++ 2.0 over USB receiver or direct connection | Only probed features: DPI (0x2201), report rate (0x8060/0x8061), battery, firmware/name, onboard profiles (0x8100). Lighting controls are not shown unless a verified layout exists. |
| RedDragon | Standard USB HID | Keyboard LED indicators via the standard HID LED output report, only when the HID descriptor exposes that report. Mice and other devices show info only. No vendor RGB protocol is assumed. |

Every device page is capability driven: tabs, cards and controls are hidden when the connected device does not report that capability. Unsupported controls are not drawn and do not pretend to work. Devices are scanned on startup, on rescan and on hot-plug.

One row is shown per physical device. All HID interfaces and top-level collections of a composite device (for example the six paths of a Logitech G502 mouse or a RedDragon keyboard) are merged into that row and kept internally for feature detection. Logitech G HUB virtual mouse and keyboard endpoints (PIDs 0xC231 and 0xC232) are software-created HID devices, not hardware, and are hidden so they do not duplicate the real mouse or keyboard in the list.

### Mouse DPI page

The Logitech Performance page has clear DPI, Report rate and Onboard memory sections. DPI limits and the slider step come from the device's own `ADJUSTABLE_DPI` (`0x2201`) `getSensorDpiList` reply (for a G502 HERO: 100–25600 DPI in 50 DPI steps). The slider snaps to that step, an EXACT DPI number box accepts typed values in the device range, and the active value is shown in large text. Saved stages appear as chips; click a chip to make it active and edit its DPI. Changes apply live and coalesced with read-back. Razer mouse pages use the same stage editor with the range from the device facts.

## Settings apply automatically

There are no Push, Apply or Read buttons. Every setting change goes straight to the device, like Razer Synapse:

- Changes are found by comparing the active profile with a per-device snapshot taken when the device list is built. Opening the app or hot-plugging a device writes nothing, and Windows or headset volume is never changed at startup.
- Changes are coalesced per device (at most one write every 140 ms while a slider is dragged, with a trailing write so the final value always arrives).
- Each change writes only its own setting with a read-back check. A read-back or write error shows an error notice and is written to the log.
- Loading a profile or syncing devices resets the snapshot, so programmatic loads do not double-push.

### Live microphone volume

The "mic on" chime used to play because the headset was reinitialized on every push. The THX V3 device is now initialized once per process, and capture/render bindings are set once. Microphone volume and mute write one Windows endpoint value each, with a read-back of only that value, and never reset the default device. The chime never plays for a setting change.

## Logitech onboard memory mode

For Logitech devices whose probe reports onboard profiles (0x8100), the Performance page shows an Onboard Memory section:

- **Onboard mode** writes DPI stages, the active DPI stage and the polling rate into the selected initialized onboard profile using HID++ 0x8100 memory writes, recomputes and verifies the sector CRC-16/CCITT, reads the sector back, sets the current profile and switches the device to onboard mode. Settings stay on the device with Synapsis closed.
- **Software mode** sends the device back to host mode so it follows live Synapsis settings.
- The active profile number is shown. If a profile is not initialized on the device, Synapsis says so and does not invent a layout. Button assignments and lighting are written only when the capability probe exposes those features; otherwise only DPI and report rate are stored.

Onboard memory writing is implemented from public HID++ 0x8100 protocol documentation and has not been tested on real Logitech hardware in this build.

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
4. A small helper waits for Synapsis to exit, copies the new exe over the installed copy, starts it and deletes itself.

Synapsis is not code-signed, so an update is never installed without the release URL check and the matching SHA-256 checksum. If either fails, the installed app is left unchanged and the error is shown in Settings (and logged).

CLI check without download: `synapsis.exe --update-check`.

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
  --self-check         Run headless checks in a temporary data folder
  --scan               Read-only HID enumeration and process snapshot
  --data-dir <PATH>    Use PATH for state instead of %APPDATA%/Synapsis
  --page <NAME>        Start on a page: dashboard, devices, effects, studio,
                       performance, macros, linked, profiles, connect,
                       driver-lab or settings
```

## Notes

- Synapsis never changes Windows or headset volume when it opens.
- Hardware writes only use documented or publicly captured protocol commands and always read back.
- Microsoft Defender SmartScreen may warn about the unsigned exe. Compare the SHA-256 of the downloaded `synapsis.exe` with `synapsis.exe.sha256` from the same release.
- Protocol details, status notes and verification scripts are in `docs/` and `STATUS.md`.
