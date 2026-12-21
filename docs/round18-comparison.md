# Synapsis vs Razer Synapse / Chroma / Cortex (Round 18 comparison)

Sources: Razer captures in `screenshots/razer-study-round14/` (22 files) and the page
spec in `docs/razer-layout.md`; Synapsis pages as built through Round 18.
Only one Razer device is present on this PC: Razer Kraken V4 (wired 0x056B; dongle
0x056C present, unlinked). No Chroma SDK app, Visualizer or Sensa device was captured live.

## Controls Razer has that Synapsis still lacks

### Synapse shell
| Razer control | Synapsis state |
|---|---|
| Dashboard: "You might be interested in" promo cards, Online Services (Razer.com, Gold & Silver, Community, Support) | Left out on purpose (ads/links). |
| Gamer Room page (Aether lights, Synapse Override tutorial) | Not built. |
| Devices & Modules page: Available modules install (Alexa, Exchange), Updated recently with Remove | Not built; Synapsis Devices page shows the detected device and a read-only catalog of 284 models instead. |
| Global Shortcuts page | Not built. |
| Settings: recommendations categories, tutorials/keyboard navigation/Windows notifications reset links, Synapse 3 profile migration launcher, Device Lighting radio (Chroma RGB / Dynamic Lighting), language, What's New / Release Notes, About/legal, social links | Synapsis Settings has autostart, tray, notifications, window state, data folder and reset tools only. |
| Linked Games: six-column cover grid, search, grid/list icons, "+" tile, drag and drop | Synapsis uses a template list and one-executable-per-line add form; no cover grid, no drag and drop, no search. |

### Kraken V4 device tabs
| Razer control | Synapsis state |
|---|---|
| Sound: hero headset drawing, top STEREO / THX SPATIAL AUDIO pill, "Requires Razer Synapse" badge on EQ, Game Profiles card (Follow Existing Audio EQ/THX rows, Add Games & Programs), Volume Mixer link, "Open Windows Sound Properties" button | Synapsis has EQ presets, custom 10-band EQ, game/chat balance, volume, THX; no Game Profiles card, no Volume Mixer link, no Sound Properties button. |
| Enhancement: Do Not Disturb toggle | Profile-only control; no HID command exists for DND. |
| Mic: microphone volume + mute, sidetone, mic EQ, voice clarity, high-pass, preview, ambient noise sensitivity, volume normalization; custom mic EQ | Built except custom mic EQ: the Kraken V4 rejects write 0x17 / read 0x05 (probe in Round 15). Razer's own app exposes only the three mic EQ presets on this model too. |
| Lighting: Quick Effects / Advanced Effects pills, "Chroma Studio" label + "Chroma Effect 1" named effect dropdown, "App in use: Wallpaper Engine (Chroma Apps)" row | Quick effects list built in Round 18 (12 one-click chips). No named Studio scene dropdown on the device page, no "App in use" row (that status lives on Chroma Connect). |
| Lighting: Switch Off Lighting card (display off / idle minutes slider 1..15) | Shown disabled in profile only; no switch-off command in the protocol. Razer's app sends a firmware lighting-off setting. |
| Power: Wireless Power Saving 15..60 min slider | Shown on the device POWER tab; GET 0x2C reads the headset and SET 0xAC writes it on both wired 0x056B and dongle 0x056C. Proven live on wired in Round 24 (15 and 29 min accepted and read back, kept after restart); live dongle write still needs a linked headset. |
| Demo: video cover | Static demo page; no video. |

### Chroma
| Razer control | Synapsis state |
|---|---|
| Chroma Dashboard: 9 quick effect buttons incl. CHROMA APPS, Immersive cards (Mood Analyzer, Screen Sync, Visualizer), Sensa Impact Engine card, Third Party Devices card, Modules | Synapsis Chroma Effects page has the 12 effect cards; no Immersive, Sensa, third-party device cards or CHROMA APPS tile. |
| Chroma Apps page: Auto prioritize app in focus, search, Show disabled apps, App Priority List, Chroma Workshop | Not built. |
| Chroma Studio: 13 effect layers (Ambient Awareness, Audio Meter, Chroma Generate, Tidal not in Synapsis), canvas drawing/pan/zoom, Quick Selections, Playback Start/End | Synapsis Studio has layers, 9-LED canvas, effect/colour/blend/opacity and Save; no free drawing tools, zoom or playback start/end. |
| Chroma Visualizer page | Not built. |
| Sensa HD Haptics page | Not built (no Sensa device). |
| Chroma Connect: real bridge to Works-with-Chroma third-party software, auto-priority, device list | Synapsis Chroma Connect is a status page only; it detects Chroma controller apps (process/module check) and pauses lighting, but does not bridge lighting to third-party SDK apps. |
| Chroma Devices & Modules (install Hue, Remove) | Not built. |

### Cortex
| Razer control | Synapsis state |
|---|---|
| Cortex launcher: MY LIBRARY, BOOSTER PRIME, PLATFORMS, IN-GAME, REMOTE PLAY; DEALS, REWARDS, AVA tabs; system boost/clean/defrag | Not built. Synapsis implements only the Clip part of Cortex Game Clips. |
| Cortex Game Clips: game library, clip browser by game, upload/share, overlay | Synapsis has a replay buffer, manual recording, saved clip list with Play / Open in folder / Rename / Delete, storage cap and hotkeys; no game library view, no share/upload, no in-game overlay. |

## Controls Synapsis has that Razer's captured pages do not show
| Synapsis control | Note |
|---|---|
| Driver Lab page | HID probe / raw protocol log (diagnostic tool for this project). |
| Performance page | Live CPU / memory / process view and Razer-app detection in one place. |
| Device Catalog tab (284 Razer models) | Reference table from OpenRazer + Razer manifest, read-only. |
| Profiles page with export/import and per-profile device checklist | Razer Synapse stores profiles in its own cloud/account format; the captured pages do not show export/import. |
| Info tab: HID interface list, usage/feature/output byte sizes, capability badges, compatibility notes | Razer's INFO tab is not in the captures (Synapse has no comparable raw HID view). |
| Clips settings: clip length 15/30/60/120 s, quality preset, GPU/CPU encoder, bitrate, mic and game-sound tracks, custom hotkeys, save folder, storage cap (0.01..100 GB), clip-saved notice | Razer Cortex Game Clips settings were not captured (Game Clips is marked BETA in the Razer bar). |
| Read-only scan, self-check / watch-check command line checks | Project diagnostics. |

## What is left before Synapsis can replace Razer Synapse on this PC
1. Hardware commands that the Kraken V4 firmware does not answer or that remain without a confirmed map: custom mic EQ (0x17/0x05), lighting switch-off / idle dim, and DND. Wireless timeout is no longer open on the wired headset (GET 0x2C / SET 0xAC proven live in Round 24); only a live dongle write needs a linked headset.
2. Chroma Connect bridge (needs the Chroma SDK and third-party apps) and Chroma Apps priority page.
3. Chroma Visualizer and Sensa HD pages (need audio-loop visualizer and a Sensa device).
4. Studio drawing tools and playback start/end.
5. Synapse shell extras: cover-grid Linked Games with drag and drop, Global Shortcuts, Settings sections, device Sound extras (Game Profiles, Volume Mixer, Sound Properties).
6. Cortex extras beyond clips (library, booster, deals, rewards) — optional if only Synapse replacement is the goal.
7. Unverified on this PC because the screen was locked: DXGI capture and cost during motion (Round 17 items 2 and 4).
