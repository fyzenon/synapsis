# Synapsis

**A clean reimplementation of Razer Synapse for Windows.** Synapsis is a desktop app written in Rust. It controls Razer keyboards, mice and headsets directly over USB HID, with no Razer account, no Razer services and no controls that only pretend to work. It also supports the Logitech G502 HERO mouse and the RedDragon K582RGB V2 keyboard.

Synapsis does not install, replace or change Razer Synapse, Razer Chroma, Razer Cortex or any Razer driver. It runs with Razer Synapse installed.

[Download](#download) · [Features](#features) · [Supported devices](#supported-devices) · [Build from source](#build-from-source) · [Troubleshooting](#troubleshooting) · [Changelog](CHANGELOG.md) · [License](#license)

## Features

- **Changes apply at once.** No Push or Apply buttons. Each change goes to the device and is read back.
- **One card per device.** All HID interfaces of a device are merged into one card. Tabs and controls appear only when the device supports them.
- **Profiles and Linked Games.** Saved settings per device, a profile switch when a program starts, export and import.
- **Chroma Studio.** Layered effects with blend modes and per-LED masks, saved as your own effects.
- **Macros and global shortcuts.** In-app macro editor for software macros, and global shortcuts for clips, recording and opening the Synapsis window.
- **Game clips.** Replay buffer, manual recording and a clip library. FFmpeg does the capture; the first-run window can download it.
- **Tray and startup.** One Exit Synapsis in the tray, start hidden, start with Windows.
- **Themes.** Five layouts (Synapse, G HUB, Adrenalin, NVIDIA App, RedDragon) with dark, light or system colours.
- **Built-in updates.** Settings > Updates, the tray menu or `--update-check`. Every update is checked against the SHA-256 listed in the release notes (or the GitHub asset digest).

### By device type

| Device type | What Synapsis controls |
| --- | --- |
| Keyboards | Lighting (whole-keyboard effects, and per-key colour where the model supports it), brightness, key remaps, polling rate, per model. |
| Mice | Lighting zones and effects, DPI stages and DPI shift, polling rate, button remaps, idle timeout and low-battery threshold, where the model facts list them. |
| Headsets (Razer Kraken V4) | Earcup lighting (9 LEDs, 12 effects, Studio layers, audio visualizer), sound and microphone settings (EQ, game/chat balance, sidetone, mic mute), THX Spatial Audio and the THX microphone controls, Windows playback and microphone volume, firmware, serial and battery. |
| Keyboard with software effects (RedDragon K582RGB V2) | 19 lighting modes, a 126-LED per-key colour grid with brush animation, Color On Key Press, key remaps, Windows-key lock. |
| Mouse with HID++ 2.0 (Logitech G502 HERO) | DPI stages, DPI shift, report rate, onboard profiles and button remaps (Normal and G-Shift), two lighting zones, Color On Click. |

## Supported devices

| Brand | Models |
| --- | --- |
| Razer | **Razer Ornata V3** (`1532:02A1`), **Razer Kraken V4** (wired `0x056B`, wireless dongle `0x056C`), and other Razer keyboards, mice, headsets, mousepads, accessories and monitors from the built-in catalog: 284 Razer devices (126 keyboards, 121 mice, 10 headsets, 8 mousepads, 17 accessories, 2 monitors). Names and USB IDs come from the public OpenRazer tables and the Synapse 4 supported-device list. |
| Logitech | G502 HERO (`046D:C08B`, HID++ 2.0). |
| RedDragon | K582RGB V2 (`320F:5000`, EVision). |

Checked on real hardware: Razer Ornata V3, Razer Kraken V4 (wired and wireless dongle), Logitech G502 HERO, RedDragon K582RGB V2.

### Razer keyboard support

Synapsis uses the public OpenRazer per-model facts for Razer keyboards and mice (USB product ID → lighting family, transaction ID, effects). A model gets a control only when OpenRazer lists that command for it and the device answers the read-only probe. Unsupported controls are hidden instead of shown dead.

- **Razer Ornata V3 (new in v1.1.0):** 10 lighting zones, brightness, and the on-board effects Off, Static, Breathing (one colour, two colours, random), Spectrum Cycling, and Wave with direction. Every lighting write is read back from the keyboard and compared byte for byte with what was sent. A write the keyboard did not apply is shown as an error. The device page has the Lighting and Info tabs only, because the firmware has no command for Studio, per-key colour, speed, remap, macros, game mode, polling, DPI or on-board profiles.
- **Other Razer keyboards:** Lighting, key remaps, polling rate and the other controls that their OpenRazer model facts support.

## Download

**Windows (64-bit):** download `synapsis.exe` from the [latest release](https://github.com/fyzenon/synapsis/releases/latest) and run it. No installer, no account and no Razer Synapse are needed. The exe is not code-signed, so Windows SmartScreen may warn you. Compare the SHA-256 of the file with the SHA-256 line at the bottom of the release notes.

**Linux (x86-64):** download `synapsis-1.1.0-x86_64.AppImage` from the [latest release](https://github.com/fyzenon/synapsis/releases/latest), make it executable (`chmod +x`) and run it. The AppImage has the same v1.1.0 source as the Windows exe. THX V3 and the Chroma SDK takeover are Windows-only and are hidden on Linux with a plain note. On Linux, install `packaging/udev/99-synapsis.rules`, reload udev, add your user to the `input` group and replug the device. The AppImage needs FUSE (`libfuse2`); without it, run it with `APPIMAGE_EXTRACT_AND_RUN=1`. Compare the SHA-256 with the release notes.

**Updates:** Synapsis checks GitHub releases at startup and on demand (Settings > Updates, the tray menu or `--update-check`). Synapsis v1.0.0 and newer can update to v1.1.0 from inside the app: the exe is replaced in place on Windows, and the AppImage is replaced in its folder on Linux. v0.9.3 and older need the new exe downloaded by hand once. Every update is checked against the SHA-256 line at the bottom of the release notes (or the GitHub asset digest) before it is installed. The SHA-256 and size of each v1.1.0 release file are in the [v1.1.0 release notes](https://github.com/fyzenon/synapsis/releases/tag/v1.1.0).

## Build from source

Windows with Rust stable:

```sh
cargo build --release
cp target/release/synapsis.exe dist/synapsis.exe
./dist/synapsis.exe --self-check
```

Linux with Rust stable (same source):

```sh
cargo build --release
./target/release/synapsis --self-check
```

Tests: `cargo test --lib`. Linux needs `libfuse2` for the AppImage, `ffmpeg` for clips (the first-run window can also install a copy), `pactl` (PulseAudio or PipeWire) for headset audio, and the udev rules above for HID, input and macro access. Protocol notes and verification logs are in `docs/` and `STATUS.md`.

## Troubleshooting

- **The keyboard stops applying lighting changes.** If Synapsis says the keyboard acknowledged a write but did not apply it, unplug the keyboard's USB cable and plug it back in. This resets the keyboard's lighting controller. Then set the effect again.
- **The keyboard is missing from the device list.** A USB glitch can drop the device. Click Rescan on the Devices page, or replug the cable, and Synapsis finds it again.
- **Windows SmartScreen warning.** The exe is not code-signed. Click More info > Run anyway only after the SHA-256 of the file matches the release notes.
- **Linux: device not found or permission denied.** Install `packaging/udev/99-synapsis.rules` in `/etc/udev/rules.d/`, reload udev, add your user to the `input` group and replug the device or log in again.
- **Clips need FFmpeg.** The first-run window can download and install FFmpeg. Skip opens Synapsis without clips; every other feature keeps working.
- **Razer Synapse also running.** Synapsis works with the Razer Synapse services running and does not change Synapse or its settings. Lighting writes from Synapsis are read back from the keyboard, so a change that does not reach the keyboard is shown as an error.

## License

Synapsis is released under the [MIT License](LICENSE).
