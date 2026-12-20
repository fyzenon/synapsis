# Razer layout spec (Round 14)

Capture date: 20 Dec 2026 on this PC, desktop 2560x1440, Razer Kraken V4 connected
(wireless through the 0x056C dongle, battery 88%). All captures are native
1920x1080-class client captures of the real apps and live in
`screenshots/razer-study-round14/`. Razer Synapse and Razer Chroma ran from
`RazerAppEngine.exe` (`--url-params=apps=synapse`, `--url-params=apps=chroma-app`);
Razer Cortex ran as `RazerCortex.exe` / `RazerCortex.Shell.exe` with WebView2.
The apps were relaunched for this round, driven to each page, captured, and then
closed (GUI processes closed; Razer services left as found).

## Captures in this round

| File | App / page | State |
| --- | --- | --- |
| `synapse-dashboard.png` | Synapse > Dashboard | Loaded first try |
| `synapse-kraken-sound-1.png` | Kraken V4 > Sound (top) | Hero, stereo/THX pills, EQ card |
| `synapse-kraken-sound-2.png` | Kraken V4 > Sound (scrolled) | Game profiles, Volume, Game/Chat balance, Sound properties |
| `synapse-kraken-enhancement.png` | Kraken V4 > Enhancement | Do Not Disturb + Audio Enhancement |
| `synapse-kraken-mic.png` | Kraken V4 > Mic | Microphone cards |
| `synapse-kraken-lighting.png` | Kraken V4 > Lighting | Brightness, Switch off lighting, Effects |
| `synapse-kraken-power.png` | Kraken V4 > Power | Wireless Power Saving |
| `synapse-kraken-demo.png` | Kraken V4 > Demo | Stereo / THX pill switch and video cover |
| `synapse-settings.png` | Synapse > Settings | Synapse tab stack |
| `synapse-linked-games.png` | Synapse > Linked Games | Games tab grid with 6 game cards + add card |
| `synapse-gamer-room.png` | Synapse > Gamer Room | Hero, tutorial, override cards |
| `synapse-devices-modules.png` | Synapse > Devices & Modules | Available modules, updated recently |
| `synapse-global-shortcuts.png` | Synapse > Global Shortcuts | Shortcuts heading + add tile |
| `chroma-dashboard.png` | Chroma > Dashboard (top) | Apply lighting effects, immersive cards, devices |
| `chroma-dashboard-bottom.png` | Chroma > Dashboard (scrolled) | Modules list |
| `chroma-devices-modules.png` | Chroma > Devices & Modules | Available modules, updated recently |
| `chroma-apps.png` | Chroma > Chroma Apps | App priority list (Wallpaper Engine, Chroma Test Client, Synapsis Chroma Test Client) |
| `chroma-studio.png` | Chroma > Studio | Editor with Wallpaper Engine takeover modal |
| `chroma-visualizer.png` | Chroma > Visualizer | Visualizer, Preview, Visualization, Background, Properties |
| `chroma-connect.png` | Chroma > Connect | Chroma Connect intro, badge illustration, steps 1-3 |
| `chroma-sensa.png` | Chroma > Sensa HD Haptics | Dynamic Haptics + Detected Sensa HD Devices |
| `cortex-launcher.png` | Cortex > Launcher | My Library / Summary, clips, popular, game summary, blog |

Notes on limits in this round:

- Razer Synapse pages loaded on the first click; no login or paid prompt appeared.
- Chroma Studio showed the real Wallpaper Engine modal: "The Wallpaper Engine app
  is currently controlling your device's lighting." Wallpaper Engine is running
  with Chroma on this PC, so the Studio canvas was dimmed behind the modal.
- Chroma Apps listed Wallpaper Engine plus the two test clients from the Round 13
  takedown proof; no paid or login gate appeared.
- Razer Cortex Launcher loaded. In this round the BOOSTER top tab did not switch
  the page after several clicks and waits, so the fresh captures contain only the
  Launcher. The Round 12 `screenshots/razer-study/cortex-booster.png` remains the
  reference for the Booster page layout (summary block with Auto-Boost toggle and
  green BOOST NOW button, Recommended Settings/Specials/Processes lists).
- The Synapse app-grid (app explorer) button did not open a menu on the click in
  this round; `screenshots/razer-study/synapse-app-explorer.png` stays the
  reference for that overlay.

## Global frame (Synapse and Chroma)

Both apps are one process with separate top-level windows. Each window has no
visible native title bar inside the capture; content is 1922x1082 client at
(119,119).

1. **App bar** (34 px, `#050505`): left-to-right app tabs with a small glyph and
   uppercase label. Synapse: `SYNAPSE` (selected, green icon and 2 px green
   underline), `LINKED GAMES`, a connected device tab `KRAKEN V4` with a headset
   glyph, `SETTINGS`. Chroma: `CHROMA` (selected, green outline box around icon
   and label), `STUDIO`, `VISUALIZER`, `CONNECT`, `SENSA HD HAPTICS`. Window
   controls sit at the far right (minimise, maximise/restore, close).
2. **Second header** (42 px, `#1c1c1c`): left `‹` `›` `⟳`; centred window title
   in light grey uppercase 13 px (`RAZER SYNAPSE`, `RAZER KRAKEN V4`,
   `LINKED GAMES`, `SETTINGS`, `RAZER CHROMA`, `RAZER CHROMA STUDIO`); right
   share/export icon, 3x3 app grid, gear, round orange profile avatar.
3. **Page strip / device tab strip** (44 px, `#1c1c1c`):
   - Synapse app pages use a centred row of uppercase tabs, selected tab = solid
     green pill `#44D62C` with dark text and 14 px radius; unselected = plain
     grey text. Dashboard strip: `DASHBOARD`, `GAMER ROOM`, `DEVICES & MODULES`,
     `GLOBAL SHORTCUTS`. Chroma strip: `DASHBOARD`, `DEVICES & MODULES`,
     `CHROMA APPS`.
   - Device pages use: left profile block (round profile glyph, `Default`
     dropdown, `…`); centre `SOUND`, `ENHANCEMENT`, `MIC`, `LIGHTING`, `POWER`,
     `DEMO`, `HELP`; selected tab is the same green pill; right battery percent
     and icon (`88 %`) and a `?` help circle.
4. **Page body** `#1c1c1c` (flat). Content column centred, about 1220 px wide on a
   1920 window; wide side gutters. Vertical scrollbars are hidden/overlay.

## Shared control look

- **Cards**: `#101010`–`#111111` fill, 1 px border `#202020`, radius 6 px,
  padding 18–22 px, 16 px gap. Two-column pages align card tops. Help `?` is a
  small faint circle at the card top-right.
- **Card headings**: uppercase green `#44D62C`, 12–13 px, semi-bold
  (`AUDIO EQUALIZER`, `BRIGHTNESS`, `SWITCH OFF LIGHTING`, `EFFECTS`,
  `DO NOT DISTURB`, `AUDIO ENHANCEMENT`, `CHROMA VISUALIZER`).
- **Text**: primary `#f2f2f2` 13–14 px; description `#9a9a9a` 12–13 px; disabled
  `#5a5a5a`.
- **Toggle**: pill track ~34x14 px, grey `#4a4a4a` off, green `#44D62C` on,
  white knob at the right when on. Label sits left or above; a green underline
  sometimes marks the active option.
- **Slider**: thin 4 px track, green filled left part, dark grey remainder, round
  green thumb ~10 px; value in a small green-outlined tooltip box above the thumb
  (e.g. `25`); min and max labels at the ends (`0` `100`, `1` `15`).
- **Buttons**: dark `#242424` with grey border and uppercase white label; green
  outline for the selected choice; primary pill green `#44D62C` with near-black
  text; outline button with uppercase green/white label (`LAUNCH CHROMA STUDIO`).
- **Pills / choices**: rounded pill group, selected green filled or green
  outlined (`STEREO` / `THX SPATIAL AUDIO`, `Quick Effects` / `Advanced Effects`).
- **Checkboxes**: 16 px square; green fill with white tick when on, grey outline
  when off.
- **Status colours**: accent `#44D62C`, blue `#00a8ff`/`#0a84ff` app badges,
  warning/in-use grey, orange avatar `#ff7a00`.

## Synapse pages (build order)

1. **Dashboard** (`DASHBOARD` pill selected): first row `DEVICES` card showing
   the connected device with battery ring/percent, `RAZER KRAKEN V4` and active
   profile `Default`; below, `YOU MIGHT BE INTERESTED IN` promo cards (not
   supported by Synapsis); `MODULES` list with rows (Macro, Linked Games,
   Feedback, Add WiFi Device, Synapse 3 Profile Migration, Tour) each with a
   round icon and chevron; `ONLINE SERVICES` list (Razer.com, Gold & Silver,
   Community, Support) — not supported by Synapsis, leave out.
2. **Gamer Room**: hero card `RAZER GAMER ROOM / THE FUTURE IS BRIGHT` with
   Aether lights image and `Learn More`; tutorial card `SYNAPSE OVERRIDE`
   (`SKIP TUTORIAL`, `BACK`, `NEXT`, `1 / 2`); `SYNAPSE OVERRIDE` add-device card;
   `CONTROLLED BY GAMER ROOM APP` card. Synapsis has no Gamer Room feature, so
   this page is left out.
3. **Devices & Modules**: green `AVAILABLE MODULES` heading, dark rows with round
   icon, name (`Alexa`, `Exchange`), `More Information`, green `INSTALL` button;
   green `UPDATED RECENTLY` heading, rows `Razer Kraken V4`, `Linked Games`,
   `Feedback`, `Macro` with update date and disabled `Remove`.
4. **Global Shortcuts**: green/grey `SHORTCUTS` heading, one paragraph, dark
   `ADD A SHORTCUT` tile with `+`.
5. **Linked Games** (`GAMES` selected; `DEVICES` tab next to it): second bar
   left has `+`, grid and search icons; centre tabs `GAMES` (green pill) and
   `DEVICES`; right `Views` / `All games` and `Order` / `Name (A - Z)` dropdowns.
   Body: six-column grid of game cover cards (2 rows visible, 11 games) and a
   dashed `+ ADD A GAME/PROGRAM OR DRAG AND DROP HERE` card. Left sidebar in the
   app is not used on this page (Synapsis keeps its left sidebar).
6. **Settings**: tabs `SYNAPSE` (selected) and `GENERAL`. `SYNAPSE` is a long
   single column of sections, each an uppercase grey label:
   `AUTO-LAUNCH` with checkbox rows (`Start Razer Synapse automatically when
   system starts`, `Minimize to system tray on startup`) + note;
   `NOTIFICATIONS` with checkbox; `RECOMMENDATIONS` with category checkbox grid
   and action links (`NEW RELEASES`, `IGNORE CATEGORIES` + `RESET`, `TUTORIALS`
   `RESET`, `KEYBOARD NAVIGATION` `VIEW ALL SHORTCUTS`, `WINDOWS NOTIFICATIONS`
   `RESET`, `SYNAPSE 3 PROFILE MIGRATION` `LAUNCH`); `DEVICE LIGHTING` radio
   `Chroma RGB` (selected) / `Dynamic Lighting` + warning and link.
   `GENERAL`: `LANGUAGE` dropdown English, `WHAT'S NEW` + Release Notes button,
   `ABOUT` version + legal links, `CONNECT WITH US` social buttons.
7. **Kraken V4 > Sound**: hero area on a dotted dark canvas with a headset line
   drawing and `Switch Audio EQ`; pill switch `STEREO` / `THX SPATIAL AUDIO`
   (selected one is green pill); `AUDIO EQUALIZER` card with help `?`, a short
   description, `REQUIRES RAZER SYNAPSE` badge in the capture, preset pills
   `GAME` `MOVIE` `MUSIC` `CUSTOM` (`CUSTOM` green outline), `Reset` link, and
   10-band green EQ graph `31Hz`..`16kHz`, +12..-12 dB; `GAME PROFILES` card
   listing `Follow Existing Audio EQ/THX Immersive Mode` rows and `Add Games &
   Programs`; `VOLUME` card slider 0..100 (value box `34`) and `Volume Mixer`
   link; `GAME/CHAT BALANCE` card slider 1..15 (`5`) with `MORE CHAT` /
   `MORE GAME`; `SOUND PROPERTIES` card with `Open Windows Sound Properties`
   button.
8. **Kraken V4 > Enhancement**: two cards side by side. Left `DO NOT DISTURB`
   green heading, toggle off, description and note. Right `AUDIO ENHANCEMENT`
   green heading, toggle on, three choice buttons `SOUND NORMALIZATION`,
   `BASS BOOST` (green outline selected), `VOICE CLARITY`, description, value
   box `40`, green slider `LOW`..`HIGH`.
9. **Kraken V4 > Mic**: heading `MICROPHONE`; card stack for microphone input
   volume slider with mute, sidetone, microphone EQ, voice clarity, high-pass,
   preview, ambient noise reduction sensitivity and volume normalization, same
   green headings/pills/sliders.
10. **Kraken V4 > Lighting**: left column `BRIGHTNESS` card (green heading,
    toggle on, value box `25`, slider 0..100) and `SWITCH OFF LIGHTING` card
    (checkboxes `When display is turned Off` selected, `When idle for (minutes)`
    unselected, slider 1..15 value 1); right card `EFFECTS` with
    `Quick Effects` / `Advanced Effects` pills (`Advanced Effects` selected),
    note, `Chroma Studio` label + `Chroma Effect 1` dropdown, `LAUNCH CHROMA
    STUDIO` outlined button, and `App in use: Wallpaper Engine (Chroma Apps)`
    row with gear/help. Cards start directly below the device strip.
11. **Kraken V4 > Power**: single card `WIRELESS POWER SAVING` with toggle/help
    and text "Device will turn off after (mins) of inactivity when running on
    battery.", slider 15..60 value 15.
12. **Kraken V4 > Demo**: pill switch `STEREO` / `THX SPATIAL AUDIO`, tagline
    `Experience the difference.`, large video cover card.

## Chroma pages (build order)

App bar tabs `CHROMA`, `STUDIO`, `VISUALIZER`, `CONNECT`, `SENSA HD HAPTICS`.

1. **Chroma > Dashboard** (`DASHBOARD` pill): `APPLY LIGHTING EFFECTS` accordion
   with nine round effect buttons: `SPECTRUM CYCLING`, `STATIC GREEN`,
   `BREATHING GREEN`, `WAVE`, `FIRE`, `STARLIGHT`, `WHEEL`, `ADVANCED EFFECTS`,
   `CHROMA APPS` (selected card green outline; note "No supported app running
   at the moment" in Round 12, here apps were running). `CHROMA IMMERSIVE
   EXPERIENCE`: three image cards `MOOD ANALYZER`, `SCREEN SYNC`, `CHROMA
   VISUALIZER`. `SENSA IMMERSIVE EXPERIENCE`: `IMPACT ENGINE` card. `RAZER
   CHROMA DEVICES`: device card with battery `88%`, `RAZER KRAKEN V4`,
   brightness `25%`. `THIRD PARTY DEVICES`: `0 WDL COMPATIBLE DEVICES`, 50%.
   `MODULES`: Chroma Studio (`Chroma Effect 1`), Chroma Visualizer, etc.
   Bottom floating pill: `LIGHTING APP IN USE : <app>` with `?`.
2. **Chroma > Devices & Modules**: green `AVAILABLE MODULES` (Hue, More
   information, green `INSTALL`); `UPDATED RECENTLY` rows Chroma Connect, Chroma
   Studio, Chroma Visualizer, Razer Kraken V4, Sensa HD Haptics with dates and
   `Remove`.
3. **Chroma Apps**: intro card `WHAT ARE CHROMA APPS?` (two paragraphs);
   `CHROMA APPS` card with `Auto prioritize application in focus.` checkbox,
   search, `View`/All, `Show disabled apps` checked, `APP PRIORITY LIST` rows
   with app icon, name and `More information`; `CHROMA WORKSHOP` cards Apps,
   Games, Profiles each with `Visit website`.
4. **Studio**: full-width three-pane editor. Left sidebar `EFFECT LAYERS` with
   `Wheel` (green selected) and `ADD EFFECT` 3-column grid of 13 round icons
   (Ambient Awareness, Audio Meter, Breathing, Chroma Generate, Fire, Reactive,
   Ripple, Spectrum Cycling, Starlight, Static, Tidal, Wave, Wheel). Centre
   dotted checker canvas with headset line drawing and green LED rings, top
   toolbar cursor/pen/fill/pan/trash, `Quick Selections` dropdown, bottom-right
   zoom `188%`. Right inspector: `Wheel` title, `COLOR` swatch, `PROPERTIES`
   Speed value `60` slider 0..360, `Center Point`, `Direction` (clockwise
   selected), `Playback Start` / `End` dropdowns, green `SAVE` button. In this
   round the Wallpaper Engine modal dimmed the canvas.
5. **Visualizer**: two top cards `CHROMA VISUALIZER` (green heading, toggle off,
   description, `Default Playback Device` dropdown, `Enable for selected apps`
   checkbox) and `PREVIEW` (toggle off, dark preview area); bottom row
   `VISUALIZATION` (Effect `Spectrum Cycling` dropdown, Brightness `100`, slider
   1..100), `BACKGROUND` (Effect `Off`, disabled `Reactive background`
   checkbox, disabled Brightness `30`, 1..100), `PROPERTIES` (Decay `5`
   Slow..Fast, Scale `5` 1..10). Each card has a `?`.
6. **Connect**: green heading `CHROMA CONNECT`, one-line description "A new
   lighting ecosystem to link devices that are certified Works with Chroma™, to
   sync effects with Razer Chroma Devices", `View supported devices` link,
   centred Chroma badge illustration, numbered green circles 1–3 with steps
   (check badge, install third-party software, enable Chroma Connect in that
   software); no third-party rows when none is active.
7. **Sensa HD Haptics**: pill strip `DYNAMIC HAPTICS` (green selected) and
   `AUDIO-TO-HAPTICS PROFILES`; left `DYNAMIC HAPTICS` card with description,
   `SENSA HD GAMES` and `AUDIO-TO-HAPTICS` rows (links, toggles, sliders);
   right `DETECTED SENSA HD DEVICES` card ("Connect a Razer Sensa HD device to
   get started." + `View Razer Sensa HD devices` link).

## Cortex pages

1. **Top bar** (black, ~36 px): left round green Razer Cortex logo; tabs
   `LAUNCHER`, `BOOSTER`, `DEALS`, `REWARDS`, `GAME CLIPS` with green `BETA`,
   `AVA` with green `BETA`; right small gamepad icon, gear, native window
   controls.
2. **Second bar** (dark `#161616`, ~40 px): left `‹` `›`; page tabs `MY LIBRARY`
   (green, selected), `BOOSTER PRIME` with green `NEW` badge, `PLATFORMS`,
   `IN-GAME`, `REMOTE PLAY`; right round `?` button. On Booster the strip is
   `GAME BOOSTER`, `SYSTEM CLEAN`, `SPEED UP`, `DEFRAG`, `MY RIG`.
3. **Launcher sidebar** (~210 px, `#161616`): header `‹ GAMES` with refresh and
   `+` icons; rows `Summary` (selected, `#2a2a2a` rounded fill), `All games 3`,
   `Installed 3`, `Favorites`, `Steam 2`; bottom-left blue chat bubble button.
4. **Launcher content** (`#1b1b1b`/`#202020`, cards `#141414`, radius ~6 px,
   flat): centred empty-state hero `CONNECT RAZER CORTEX TO GAME PLATFORMS TO
   SEE ALL YOUR GAME STATS HERE.` with green `CONNECT PLATFORMS` link and a
   platform illustration on the right; `MY CLIPS` horizontal cards (banner
   `DON'T MISS YOUR BEST GAMING MOMENTS` with green `TRY CORTEX GAME CLIPS`
   link, then game clip thumbnails, selected one green outline);
   `POPULAR RIGHT NOW` cover carousel with arrows; `GAMES SUMMARY` with
   `Playtime` and `Most played game` placeholders and a small line chart;
   `RAZER BLOG` card row with `VIEW ALL`, advertisement card.
5. **Booster** (from Round 12 reference, not re-captured this round): summary
   block with `Found 84 items ready for optimization`, `Auto-Boost` toggle and
   green `BOOST NOW` button; `Recommended Settings` checkbox row (on);
   `Specials` checklist (11 items, 9 checked); `Processes` list with memory
   usage column and a checkbox per process; fixed summary above a scrolling
   list.

## What Synapsis builds from this spec

- Shell: a black 34 px app bar with `SYNAPSE`, `LINKED GAMES`, the detected
  device tab (`KRAKEN V4`), `CHROMA`, `STUDIO`, `PERFORMANCE`, `SETTINGS`; a
  42 px second header with back/forward/refresh (refresh = read-only rescan),
  centred window title, right app-grid/gear/avatar and the real LIVE / Synapse /
  game status; then the existing left sidebar with modules and detected devices
  and the dark `#1c1c1c` body with a centred 1220 px content column.
- Device detail: device tab strip with profile block, pill tabs
  `SOUND`, `ENHANCEMENT`, `MIC`, `LIGHTING`, `POWER`, `DEMO`, `INFO` (only tabs
  with real controls for this device), battery percent at the right. Kraken V4
  cards follow the order and labels above; rows Razer has that Synapsis cannot
  drive on this model are left out, not shown dead. Existing functions stay:
  audio endpoint read/write rules, THX mode, EQ, mic controls, lighting and
  Chroma takeover notice, electrical/HID details in Info, Driver Lab.
- App pages: Dashboard (device card + modules list), Linked Games (views/order
  controls + game card grid), Chroma dashboard (effect chooser + device card),
  Studio (layers / canvas / inspector), Chroma Connect (intro + steps + the
  honest not-implemented note), Performance (Cortex-style summary + real device
  performance settings), Settings (single-column uppercase section stack with
  the real settings only), Profiles/Macros/Driver Lab keep their functions in
  the same card style.
- Labels, wording, order, colours, spacing, slider/toggle/button look follow the
  sections above. No Razer image, icon or logo file is reused; Synapsis draws
  its own marks and controls.
