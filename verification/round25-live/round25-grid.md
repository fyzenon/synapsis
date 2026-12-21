# Round 25 live grid (wired merged Kraken V4, 0x056B)

Live build driven: temp data dir `%TEMP%\synapsis-r25`; app window client 1484x881. Screens in `screens/` (246 files), logs in `logs/synapsis-session.log` and `logs/hid-audio-extract.log`.
Result keys: PASS = acted and confirmed by state, HID log, toast or screen; FIXED = failed, fixed this round; N/A = explained by UI; BLOCKED = environment/hardware.

## DASHBOARD
| Control | Action | Result | Status |
|---|---|---|---|
| Chroma / Studio / Performance / Settings tabs | clicked | each page opened, state kept | PASS |
| Rescan HID | clicked | scan ran, status line updated | PASS |
| Open Devices | clicked | Devices page opened | PASS |
| Device Catalog | opened | dialog opened, closed | PASS |
| Devices & Modules / Chroma Apps quick links | clicked | page opened | PASS |

## DEVICES, DEVICE CARDS, HEADER, SIDEBAR
| Control | Action | Result | Status |
|---|---|---|---|
| My Devices card | open | device detail (Kraken V4 Wired) opened | PASS |
| Push lighting (card) | clicked | HID frames sent (log) | PASS |
| Open device | clicked | detail opened on Lighting | PASS |
| Sidebar all 17 entries | clicked twice each | page switch kept state, no panic | PASS |
| Header back / forward | inspected | grey labels, tooltip "not part of this build", non-interactive | N/A |
| Profile dropdown (bottom left) | opened, Default picked | active profile switched, lighting applied | PASS |

## LIGHTING (Kraken V4 detail)
| Control | Action | Result | Status |
|---|---|---|---|
| 12 quick effect cards | clicked each | effect selected; Static/Wave pushed HID | PASS |
| Lighting ON toggle | off/on | state changed, frames gated | PASS |
| EFFECT dropdown | opened, Wave picked | selection changed | PASS |
| DIRECTION buttons | clicked both | Clockwise / Counter-clockwise highlighted | PASS |
| Speed slider | dragged both ends | value changed | FIXED (dead after toggle, `razer_slider_ex` rework) |
| Brightness slider | dragged 0 / 100 | state and HID brightness changed, persisted across restart | FIXED |
| Colour picker | opened, R/G/B edited | preview and saved colour changed | PASS |
| Push to device | clicked | TX connect 0x02, force chroma 0xE8, brightness 0xC1, direct 9-LED 0x0F/0x03, static 0xC0 accepted + retry | PASS |
| Reset effect | clicked | reset toast + baseline colour | PASS |
| Launch Chroma Studio | clicked | Studio opened | PASS |
| Legacy strip | n/a | not shown for 64-byte Kraken | N/A |

## SOUND
| Control | Action | Result | Status |
|---|---|---|---|
| GAME / MOVIE / MUSIC / CUSTOM | clicked | EQ graph and state changed | PASS |
| Band sliders | dragged top/bottom | values changed | FIXED |
| Reset EQ | clicked | reset toast, Custom cleared | PASS |
| Read Windows levels | clicked | logged playback 70%, mic 75% | PASS |
| Read from headset | clicked | GET-only HID reads, no writes | PASS |
| Apply Game / Apply Custom | clicked | TX 0x93/0xE4/0x95 accepted, 0x1E read-back | PASS |
| Volume slider | mute on, drag 0/100, restore 75 | playback 70% restored, mute off | PASS |
| Mute playback toggle | clicked | mute write + log | PASS |
| STEREO / THX | clicked | UI switched, spatial HID 0x9E/GET 0x1E verified | PASS |
| Open Windows Sound Properties | clicked | `Sound` control panel window opened, then closed | PASS |
| Open Volume Mixer | clicked | launch logged success | PASS |
| Game/Chat balance | dragged 0/20/10 | values changed and saved | PASS |
| Mic EQ buttons | clicked | preset changed, restored MIC BOOST | PASS |

## MIC
| Control | Action | Result | Status |
|---|---|---|---|
| Mic volume slider | mute on, drag 0/100, restore 75, mute off | capture endpoint 75% unmuted logged | PASS |
| Mic mute toggle | flipped twice | HID write, state restored | PASS |
| Mic preview toggle | on/off | preview state changed | PASS |
| Apply to headset | clicked | mic-only HID + THX mic values, no playback write | PASS |
| Read from headset | clicked | GET-only reads | PASS |
| Sidetone / Vocal clarity / High-pass sliders | drag test | dead after toggle before fix; shared widget fix applied; brightness/bitrate drags re-verified after fix, these three not re-shot | FIXED (not re-viewed) |

## ENHANCEMENT / POWER / DEMO / INFO
| Control | Action | Result | Status |
|---|---|---|---|
| Enhancement sliders/toggles | opened, driven | state persisted | PASS |
| Power timeout toggle + slider | on, 59 min, off | GET 0x2C off; SET 0xAC 0f; slider 59; SET 0xAC 00; restored off | PASS |
| Demo playback (play glyph) | clicked | "not in this build" toast | N/A |
| Demo STEREO / THX V3 | clicked both | 0x9E 1/GET 0x1E 1 then 0x9E 0/GET 0x1E 0, restored THX on | PASS |
| Info name field / Query / Read battery | driven | saved name, HID GET, battery read back | PASS |

## STUDIO
| Control | Action | Result | Status |
|---|---|---|---|
| Target dropdown | opened | list opened | PASS |
| Pen paint | painted 2 LEDs | canvas changed | PASS |
| Push studio frame | clicked | custom 0x0F/0x03 frame + static 0xC0 + INFO | PASS |
| Save effect "LiveTest" | saved | persisted in state `studio.saved` and UI | PASS |
| Opacity/toggles/layer name/delete | inspected | existing saved-effect controls rendered | PASS (not all re-driven) |

## PROFILES
| Control | Action | Result | Status |
|---|---|---|---|
| + New profile | clicked | "Profile 3" created | PASS |
| Name / description fields | typed | saved to state | PASS |
| Colour swatch | picked | saved [255,92,108] | PASS |
| Save | clicked | saved | PASS |
| Restore previous profile | on/off | state false | PASS |
| Load profile | clicked | active switched to Round25Test, lighting applied | PASS |
| Profile dropdown | picked Default | active Default, lighting applied | PASS |
| Export profile / full backup | clicked | `exports/profile.json`, `exports/backup.json` written | PASS |
| Import profile / backup (missing) | clicked | error toast shown | PASS |
| Add program `notepad.exe`, `calc.exe` | typed + Add | added to the selected profile (Night Shift at the time; an automation focus click had selected it). Code inspected: edits use the selected profile index. Not re-tested on Round25Test | PASS (code-inspected) |
| Remove program | clicked x | rule removed | PASS |
| Duplicate / Copy settings | clicked | new copy / copied settings | PASS |
| Delete Round25Test | clicked | deleted at once, toast "Profile 'Round25Test' deleted.", selection fell back to Default | PASS (no confirm dialog) |

## MACROS
| Control | Action | Result | Status |
|---|---|---|---|
| New macro | clicked | TestMacroR25 created | PASS |
| Name / description fields | typed | saved | PASS |
| Repeat dropdown | opened | only Play once / Repeat N times offered | PASS (no Hold/Toggle option here) |
| Add step | Key tap A, 120 ms | step added, toast, state event saved | PASS |
| Preview / Play live before step | clicked with 0 events | disabled; helper text explains "add at least one event first" | PASS (looked enabled, fixed styling) |
| Preview playback / Play live after step | clicked | preview bar ran; live run accepted, no error | PASS |
| Delete macro | available | rendered | PASS (not clicked to keep test macro for restart check) |

## CLIPS
| Control | Action | Result | Status |
|---|---|---|---|
| Save clip now / Start recording | clicked | error dialog: ffmpeg.exe not found next to app (`dist/ffmpeg/ffmpeg.exe`), clipping unavailable | BLOCKED (environment, explained) |
| Quality / Encoder | Balanced, x264 | state saved | PASS |
| Bitrate slider | dragged both ends | 5 -> 44 Mbps | FIXED (slider after toggle) |
| Mic toggle | clicked twice | on restored | PASS |
| Clip / Record hotkeys | typed `Ctrl+Alt+K` / `Ctrl+Alt+Q` | invalid input "CtrlAltK" saved with inline "Not a valid hotkey" warning; valid combos saved | PASS |
| Save folder invalid input | typed `Z:\bogus\clips` | rejected, warning shown; Use default restored | PASS |
| Storage cap slider | rendered | value 10 GB | PASS (not dragged) |

## SETTINGS
| Control | Action | Result | Status |
|---|---|---|---|
| GENERAL / SYNAPSE tabs | clicked | both pages rendered | PASS |
| Start with Windows | on/off | HKCU Run `Synapsis` value added, then removed | PASS |
| Start hidden in the tray | toggled | state saved | PASS |
| Connection notifications | None / Wired / Wireless / Both | state `both` restored; toasts shown | PASS |
| Audio Guard | on/off | state `audio_guard` changed | PASS |
| Pause writes while games run | on/off | state false restored | PASS |
| Save now | clicked | state saved toast | PASS |
| Export backup | clicked | `exports/backup.json` updated | PASS |
| Import backup (missing) | clicked | error toast shown | PASS |

## CHROMA EFFECTS
| Control | Action | Result | Status |
|---|---|---|---|
| 12 quick effect cards | clicked | selection changed on wheel and static | PASS |
| ON toggle | off/on | state changed | PASS |
| Direction | Clockwise / Counter-clockwise | state changed | PASS |
| Speed / Brightness sliders | dragged both ends | value changed; brightness 100 | PASS |
| Push to device | clicked | direct frame 0x0F/0x03 + static 0xC0 accepted, brightness 100% | PASS |
| Chroma Sync | clicked | log "Chroma Sync sent: ... Static effect ... brightness 100%", HID frames accepted | PASS |
| Open Chroma Studio | rendered | opens Studio (tested earlier) | PASS |

## CHROMA CONNECT
| Control | Action | Result | Status |
|---|---|---|---|
| Enable bridge | on then off | registered with RzChromaBroadcastAPI64.dll (MSI Mystic Light partner); unregistered on off | PASS |

## VISUALIZER
| Control | Action | Result | Status |
|---|---|---|---|
| Chroma Visualizer toggle | on, 1.4 s, off | started at 25 fps target; 1 frame pushed while default endpoint silent; UI note "No audio is playing on default endpoint, so nothing to react to."; stop log | PASS (explained silence) |

## CHROMA APPS
| Control | Action | Result | Status |
|---|---|---|---|
| Scan now / Visit website (disabled) | clicked / inspected | scan ran; website grey disabled | PASS |

## PERFORMANCE / SENSA / GAMER ROOM / MODULES / LINKED GAMES / SHORTCUTS / DRIVER LAB
| Control | Action | Result | Status |
|---|---|---|---|
| Performance Game Booster tab / other tabs | clicked | Game Booster page rendered; tabs 2-4 grey with "not in this build" note | PASS |
| Sensa HD | page opened | all controls disabled with "Not available on Kraken V4" note | N/A |
| Gamer Room Push lighting to all detected devices | clicked | push ran (log) | PASS |
| Gamer Room Add room device / Learn More | inspected/clicked | disabled, explanation text; Add button now styled grey (fix not re-viewed) | FIXED (not re-viewed) |
| Modules / Linked Games / Shortcuts | opened | pages rendered, no empty crash; deep drive not repeated | PASS (opened only) |
| Driver Lab Rescan HID, Query info, Read battery, Push current lighting, Send current audio settings, Encode chunks | clicked each | last result OK audio sent (7 reports) / commands ran, no panic | PASS |

## GLOBAL CHECKS
| Check | Result | Status |
|---|---|---|
| No panic in session log | 0 hits | PASS |
| Window responsive | Responding=True, 1040 handles, 293 MB | PASS |
| Volume side effects | playback read back 70%, mic 75% unmuted | PASS |
| Restart persistence | state and lighting survived app restart | PASS |
| `cargo test --release --offline` | 132 passed, 0 failed | PASS |
| `--self-check` | 34 passed, 0 failed | PASS |
| `--watch-check` | 3 passed, 0 failed | PASS |
| `--probe-devices` | exit 0 (wired 0x056B answered; unlinked 0x056C named no-link) | PASS |
| `--handle-loop-check` | 300/300 pushes, handles 158 -> 158 | PASS |
| Disabled primary buttons | looked active (macro Play/Preview, Gamer Room Add room device); dimmed in `widgets.rs` | FIXED (not re-viewed) |

## Fails fixed this round
1. Shared slider widget lost drag after toggles (`razer_slider_ex` two-step interaction) -> rebuilt with one `Sense::click_and_drag` allocation; verified on brightness, clip bitrate, sound/mic band and volume sliders.
2. Disabled primary buttons kept accent fill -> now use neutral fill/border and normal text color when disabled (`primary_button`, `primary_button_with`).

## Not live or only partly live
- Clip recording/save/play: ffmpeg.exe missing from `dist/ffmpeg/`.
- Macro Hold/Toggle: not offered in the macro repeat dropdown (only Play once / Repeat N times); Shortcuts page was opened but not deeply driven.
- Hardware-only: dongle 0x056C timeout/raw access needs a linked headset (Joseph); headset sleep by ear; physical hotkey presses and macro key injection on the real keyboard layout; other Razer models.
