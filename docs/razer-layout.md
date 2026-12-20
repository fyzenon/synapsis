# Razer app layout study (Round 12)

Study date: 19 Dec 2026 on this PC, desktop 2560x1440. All captures in
`screenshots/razer-study/` are native 1920x1080 window captures of the real apps
(`Razer Synapse`, `Razer Chroma`, `Razer Cortex`).

## VPN and page loading (retry notes)

- Mullvad VPN was checked first: `mullvad.exe status` = `Disconnected`; no tunnel
  adapter; `https://apps.razer.com/synapse/dashboard/` answered HTTP 200.
- The apps load their pages from `apps.razer.com`. When the network is blocked, the
  window shows only the black app bar with an empty grey body, or the previous page
  content while the new tab is selected.
- Synapse and Chroma were reloaded with the in-app refresh button after the VPN check.
  Synapse then showed the connected `RAZER KRAKEN V4` page.
- Pages that stayed blank or stale on the first click and rendered only after a
  wait/second read (recorded as retries):
  - Synapse: initial Dashboard after refresh; `GAMER ROOM`; `DEVICES & MODULES`;
    `GLOBAL SHORTCUTS`; `LINKED GAMES`; `SETTINGS`; app explorer menu.
  - Chroma: initial Chroma dashboard after refresh; `CONNECT` (first click gave a
    blank body); `SENSA HD HAPTICS` (first click blank); `CHROMA` dashboard after
    switching back (blank first); `DEVICES & MODULES`, `CHROMA APPS` (content stayed
    on the previous tab for one read); `STUDIO` (blank first, then loaded with the
    Wallpaper Engine modal).
  - Synapse device tabs `SOUND`, `ENHANCEMENT`, `MIC`, `LIGHTING`, `POWER`, `DEMO`
    loaded on first click.
  - Cortex Launcher and Booster loaded on first click; no retry needed.
- No blank or half-loaded capture was kept as a reference. Each PNG in
  `screenshots/razer-study/` is a fully rendered page (the Synapse/Chroma app-level
  rollout and old captures were overwritten after retry).

## Window size and frame

- Synapse and Chroma are one process (`RazerAppEngine.exe`), separate top-level
  windows. Both were placed at outer size 1922x1082 at (119,119), which gives a
  1920x1080 client area at this desktop. Chroma Studio only rendered its canvas
  after the Chroma window was recreated/resized to this size.
- Both windows have native title controls top-right: minimise, maximise/restore,
  close. They are resizable; a minimum size was not exposed by the app for testing
  with MoveWindow. The layouts below are stable from roughly 1280 wide upward; the
  content column is centred with wide side gutters on 1920.
- Cortex (`RazerCortex.Shell.exe` + WebView2) opened at 1024x640 at (768,400) and
  accepted a resize to 1922x1082 at (119,119) with its layout filling the window.
- Native title bar is not part of the page design; the apps draw their own black
  app bar immediately below it.

## Synapse

### Bars

1. **App bar** (black `#050505`, ~34 px high): left to right app tabs, each with a
   small icon and uppercase label: `SYNAPSE` (selected, green icon and 2 px green
   underline), `LINKED GAMES`, a device tab `KRAKEN V4` (headset icon; shown only
   when the device is connected), `SETTINGS`. Window controls are at the far right.
2. **Second header** (~42 px, dark `#1c1c1c`): left back `‹`, forward `›`, refresh
   `⟳`; centre window title (`RAZER SYNAPSE`, `RAZER KRAKEN V4`, `LINKED GAMES`,
   `SETTINGS`) in light grey uppercase 13 px; right icon row: share/export, 3x3 app
   grid (app explorer menu), gear (settings), circular orange/white profile avatar.
3. **Device tab strip** (~44 px, same dark as body top): left profile block with a
   round profile icon, `Default` dropdown and `…` menu; centre tabs `SOUND`,
   `ENHANCEMENT`, `MIC`, `LIGHTING`, `POWER`, `DEMO`, `HELP` in uppercase 11.5 px.
   The selected tab is a solid green pill `#44D62C` with dark text and 14 px radius;
   unselected tabs are plain grey text. Right side: battery percent (`97 %`), battery
   icon, `?` help circle.
4. **App pages** (`SYNAPSE` section) use a centred tab strip instead of the device
   profile bar: `DASHBOARD`, `GAMER ROOM`, `DEVICES & MODULES`, `GLOBAL SHORTCUTS`
   (same green pill for selected). `LINKED GAMES` uses `GAMES` and `DEVICES` pills
   left-aligned? (they sit in the strip under the header).

### Sidebar / device list

- Synapse 4 here has **no left sidebar** on the device or dashboard pages. Navigation
  is the top app bar + device tab strip. Device selection is the top app bar device
  tab and the `DEVICES` card on the Dashboard (`97 % RAZER KRAKEN V4 Default`).
  Settings has its own top tabs `SYNAPSE` and `GENERAL`; Linked Games has left-side
  filter controls (`Views` dropdown `All games`, `Order` dropdown `Name (A - Z)`).
- For Synapsis we keep a left sidebar (the brief asks for one with modules and a
  device list), using the same dark surfaces, uppercase section headings and green
  selection rule as the Synapse bars.

### Cards, controls, colours (sampled from captures)

- Page background: `#1c1c1c` to `#1e1e1e` flat; a faint dotted canvas behind the
  device hero.
- Cards: `#0f0f0f`/`#111111`, 1 px border `#202020`, corner radius about 6 px,
  padding 18-22 px, 16 px gap between cards. Two-column pages: left and right cards
  start at the same top line, max content width about 1220 px centred.
- Section headings inside cards: uppercase green `#44D62C`, 12-13 px, semi-bold
  (`BRIGHTNESS`, `SWITCH OFF LIGHTING`, `EFFECTS`, `DO NOT DISTURB`,
  `AUDIO ENHANCEMENT`). Card help icon `?` in a faint circle top-right.
- Body text: white `#f2f2f2` 13-14 px for labels/values; explanatory text grey
  `#9a9a9a` 12-13 px; disabled text `#5a5a5a`. Buttons: dark `#242424` with grey
  border and uppercase white label, or green outline for the selected choice;
  primary pill green `#44D62C` with near-black text.
- Toggle: small pill track ~34x14 px, grey `#4a4a4a` off, green `#44D62C` on with
  white/green knob at the right; label adjacent (e.g. `BRIGHTNESS` toggle on).
- Sliders: thin 4 px track, green filled part `#44D62C`, dark grey remainder,
  round green thumb ~10 px; value shown in a small green-outlined tooltip box above
  the thumb (`25`); min/max labels at the ends (`0` `100`, `1` `15`).
- Checkboxes: 16 px square, green fill with white tick when selected; grey outline
  when not. Radio choice: rounded pill group with the selected one green-outlined
  or filled (`Quick Effects` / `Advanced Effects`, `STEREO` / `THX SPATIAL AUDIO`).
- Status colours: accent green `#44D62C`, blue `#00a8ff`/`#0a84ff` for app badges,
  warning/in-use text grey, orange avatar badge `#ff7a00`.

### Screen-by-screen order

1. **Dashboard** (`SYNAPSE`): `DASHBOARD` selected. First row: `DEVICES` card with
   battery ring/percent and `RAZER KRAKEN V4` + active profile (`Default`); then
   `YOU MIGHT BE INTERESTED IN` promotional cards; `MODULES` list (Macro, Linked
   Games, Feedback, Add WiFi Device, Synapse 3 Profile Migration, Tour); `ONLINE
   SERVICES` list (Razer.com, Gold & Silver, Community, Support). At 1920 the first
   row of cards is visible and the rest scrolls.
2. **Gamer Room**: large hero card `RAZER GAMER ROOM / THE FUTURE IS BRIGHT` with
   Aether lights image, `Learn More`; tutorial card `SYNAPSE OVERRIDE` with
   `SKIP TUTORIAL`, `BACK`, `NEXT` and `1 / 2`; section cards for `SYNAPSE
   OVERRIDE` ("Add a new device") and `CONTROLLED BY GAMER ROOM APP`.
3. **Devices & Modules**: green heading `AVAILABLE MODULES`; dark list rows with
   round icon, name (`Alexa`, `Exchange`), `More Information`, green `INSTALL`
   button. Green heading `UPDATED RECENTLY`; rows `Razer Kraken V4`, `Linked
   Games`, `Feedback`, `Macro` with `Last update: ...` and `Remove` (disabled).
4. **Global Shortcuts**: green/grey heading `SHORTCUTS`, one paragraph and a dark
   `ADD A SHORTCUT` tile with a `+` icon.
5. **Linked Games** (`GAMES` selected): `Views`/`All games` and `Order`/`Name (A -
   Z)` dropdowns, then a 2-column card grid of game cover cards (Bloodborne, Bloons
   TD 6, CoD, Deadlock, ELDEN RING, ...). `DEVICES` tab next to `GAMES`.
6. **Settings**: tabs `SYNAPSE` (selected) and `GENERAL`. `SYNAPSE` is a long
   single-column stack of sections, each uppercase grey label: `AUTO-LAUNCH` with
   checkboxes `Start Razer Synapse automatically when system starts` and `Minimize
   to system tray on startup` (both checked in capture), note about disabling;
   `NOTIFICATIONS` with checkbox; `RECOMMENDATIONS` with device category checkboxes
   (Accessories, Audio, Chroma HDK, Keyboards, Keypads, Laptops, Mats, Mice,
   Monitors, Streaming), `NEW RELEASES...`, `IGNORE CATEGORIES` + RESET, `TUTORIALS
   RESET`, `KEYBOARD NAVIGATION` + VIEW ALL SHORTCUTS, `WINDOWS NOTIFICATIONS
   RESET`, `SYNAPSE 3 PROFILE MIGRATION` + LAUNCH, `DEVICE LIGHTING` radio
   `Chroma RGB` (selected) / `Dynamic Lighting` and warning with `Windows Dynamic
   Lighting Settings` link. `GENERAL`: `LANGUAGE` dropdown English, `WHAT'S NEW` +
   Release Notes button, `ABOUT` version and legal links, `CONNECT WITH US` social
   buttons.
7. **App explorer** (grid icon, menu): section `MODULES` with rows Add Wifi Device,
   Linked Games, Synapse 3 Profile Migration, Feedback, Macro; `OTHER INSTALLED
   APPS` with `Chroma App`; link `Discover more apps from Razer`; version string.
8. **Kraken V4 device** (top-level device tab):
   - **Sound**: centred device hero (headset drawing on dotted dark canvas), `Switch
     Audio EQ`; pill switch `STEREO` / `THX SPATIAL AUDIO` (green selected);
     `AUDIO EQUALIZER` card with help, description, `REQUIRES RAZER SYNAPSE`
     badge, preset pills GAME/MOVIE/MUSIC/CUSTOM (CUSTOM green outline), Reset, 10
     band green EQ graph 31Hz..16kHz +12..-12 dB; `GAME PROFILES` list with
     `Follow Existing Audio EQ/THX Immersive Mode` and `Add Games & Programs`;
     `VOLUME` card slider 0..100 (`34`) and `Volume Mixer`; `GAME/CHAT BALANCE`
     card slider 1..15 (`5`) with MORE CHAT / MORE GAME; `SOUND PROPERTIES` card
     with `Open Windows Sound Properties`.
   - **Enhancement**: two cards: left `DO NOT DISTURB` green heading + toggle off +
     description + note; right `AUDIO ENHANCEMENT` green heading + toggle on,
     buttons `SOUND NORMALIZATION`, `BASS BOOST` (green outline selected), `VOICE
     CLARITY`, description, value box `40`, green slider LOW..HIGH.
   - **Mic**: page heading `MICROPHONE`; cards for microphone input volume slider
     with mute, sidetone, microphone EQ, voice clarity, high-pass, preview,
     ambient noise reduction, sensitivity, volume normalization (same green pill
     and card style).
   - **Lighting**: left column cards `BRIGHTNESS` (green heading, toggle on, value
     box `25`, slider 0..100) and `SWITCH OFF LIGHTING` (checkboxes `When display
     is turned Off` selected, `When idle for (minutes)` unselected, slider 1..15
     value 1); right card `EFFECTS` with `Quick Effects` / `Advanced Effects`
     pills (Advanced selected), note, `Chroma Studio` label + `Chroma Effect 1`
     dropdown, `LAUNCH CHROMA STUDIO` outlined button, and `App in use:
     Wallpaper Engine (Chroma Apps)` row with gear/help. (No device hero on this
     tab; cards start directly below tab strip.)
   - **Power**: single card `WIRELESS POWER SAVING` with toggle/help and text
     "Device will turn off after (mins) of inactivity when running on battery.",
     slider 15..60 value 15.
   - **Demo**: pill switch `STEREO` / `THX SPATIAL AUDIO`, tagline `Experience the
     difference.`, and a large video cover card.

## Chroma

### Bars

- **App bar** (same black 34 px bar as Synapse, same window controls): tabs with
  small colour icons: `CHROMA` (selected, green outline box around icon+label),
  `STUDIO`, `VISUALIZER`, `CONNECT`, `SENSA HD HAPTICS`.
- **Second header** (dark `#1c1c1c`, ~42 px): back/forward/refresh left, centred
  `RAZER CHROMA`, right share, app-grid, gear, profile avatar.
- **Page strip**: for the `CHROMA` page, centred pills `DASHBOARD`, `DEVICES &
  MODULES`, `CHROMA APPS`; selected is the green pill `#44D62C`. For `STUDIO` the
  strip instead shows left `1. Chroma Effect 1` dropdown + `…`, centre green pill
  `CHROMA STUDIO`, right `?`. `VISUALIZER` has centre pill `CHROMA VISUALIZER` and
  right `?`; `SENSA HD HAPTICS` centre pills `DYNAMIC HAPTICS` and
  `AUDIO-TO-HAPTICS PROFILES`.

### Colours, cards, controls

- Same surface system as Synapse: `#1c1c1c` body, `#101010` cards with 6 px
  radius, green `#44D62C` heading/accents, white text, grey help text.
- Effect chooser: a row of dark circular icon buttons with emoji-like drawn glyphs
  and uppercase tiny grey labels; the selected card (`CHROMA APPS`) has a green
  outline. Accordion headers are green uppercase with a small triangle `▾` and `?`.
- Preview images on immersive cards are dark full-bleed thumbnails with uppercase
  title overlays.
- Bottom floating pill (dark `#111` border, radius 16): icon + `LIGHTING APP IN USE
  : Wallpaper Engine (Chroma Apps)` + `?`.

### Screen-by-screen order

1. **Chroma → Dashboard**: `APPLY LIGHTING EFFECTS` accordion: 9 circles
   `SPECTRUM CYCLING`, `STATIC GREEN`, `BREATHING GREEN`, `WAVE`, `FIRE`,
   `STARLIGHT`, `WHEEL`, `ADVANCED EFFECTS`, `CHROMA APPS` (selected, note "No
   supported app running at the moment"). `CHROMA IMMERSIVE EXPERIENCE`: 3 image
   cards `MOOD ANALYZER` (Chroma effects to match your mood), `SCREEN SYNC` (your
   display as Chroma effects), `CHROMA VISUALIZER` (audio-responsive effects).
   `SENSA IMMERSIVE EXPERIENCE`: 1 card `IMPACT ENGINE` (feel what you hear).
   `RAZER CHROMA DEVICES`: device card with battery `97%`, `RAZER KRAKEN V4`,
   brightness `25%`. `THIRD PARTY DEVICES`: `0 WDL COMPATIBLE DEVICES` 50%.
   `MODULES`: Chroma Studio (`Chroma Effect 1`), Chroma Visualizer, etc.
2. **Chroma → Devices & Modules**: green `AVAILABLE MODULES` (Hue, More
   information, green INSTALL); `UPDATED RECENTLY` rows Chroma Connect, Chroma
   Studio, Chroma Visualizer, Razer Kraken V4, Sensa HD Haptics with update dates
   and Remove buttons.
3. **Chroma Apps**: intro card `WHAT ARE CHROMA APPS?` with two paragraphs;
   `CHROMA APPS` card with `Auto prioritize application in focus.` checkbox,
   search box, `View`/All, `Show disabled apps` checked, `APP PRIORITY LIST` row
   Wallpaper Engine + More information; `CHROMA WORKSHOP` cards Apps, Games,
   Profiles each with `Visit website` button.
4. **Studio**: full-width three-pane editor. Left sidebar `EFFECT LAYERS` (top)
   lists `Wheel` (green selected) and `ADD EFFECT` 13 circular icons in a 3-column
   grid: Ambient Awareness, Audio Meter, Breathing, Chroma Generate, Fire,
   Reactive, Ripple, Spectrum Cycling, Starlight, Static, Tidal, Wave, Wheel.
   Centre canvas: dark dotted checker with a line drawing of the Kraken V4
   headset and green LED rings, top toolbar cursor/pen/fill/pan/trash, `Quick
   Selections` dropdown, bottom-right controls incl. `188%`. Right inspector:
   `Wheel` title, `COLOR` swatch, `PROPERTIES` Speed value `60` slider 0..360,
   Center Point, Direction (clockwise selected), Playback Start/End dropdowns,
   bottom green `SAVE` button. Modal over the canvas: "The Wallpaper Engine app is
   currently controlling your device's lighting." with `Manage Chroma Apps`.
5. **Visualizer**: two top cards `CHROMA VISUALIZER` (green heading, toggle off,
   description, Default Playback Device dropdown, `Enable for selected apps`
   checkbox) and `PREVIEW` (toggle off, empty dark preview area); bottom row
   `VISUALIZATION` (Effect Spectrum Cycling dropdown, Brightness 100, green slider
   1..100), `BACKGROUND` (Effect Off, disabled Reactive background checkbox,
   disabled Brightness 30, 1..100), `PROPERTIES` (Decay 5 Slow..Fast, Scale 5
   1..10) — each card has a `?`.
6. **Connect**: card `CHROMA CONNECT` + description, `View supported devices`
   link, numbered steps 1-3 (check badge, install software, enable Chroma Connect)
   in a dark card; no third-party app rows when none is active.
7. **Sensa HD Haptics**: `DYNAMIC HAPTICS` / `AUDIO-TO-HAPTICS PROFILES` pills;
   description card; two image cards `SENSA HD GAMES` (View games link, disabled
   slider 4) and `AUDIO-TO-HAPTICS` (Learn more link, disabled slider 4); `DETECTED
   SENSA HD DEVICES` card ("Connect a Razer Sensa HD device to get started." +
   View Razer Sensa HD devices link).

## Cortex

Cortex is a separate WebView2 shell with its own top app bar.

### Bars and sidebar

- **Top bar** (black, ~36 px): left round green Razer Cortex logo; tabs `LAUNCHER`,
  `BOOSTER`, `DEALS`, `REWARDS`, `GAME CLIPS` with green `BETA` badge, `AVA` with
  green `BETA` badge; right small gamepad icon, gear, native window controls.
- **Second bar** (dark `#161616`, ~40 px): back `‹` forward `›` left; page tabs
  `MY LIBRARY` (green, selected), `BOOSTER PRIME`, `PLATFORMS`, `IN-GAME`,
  `REMOTE PLAY`; right large round `?` button. On the Booster page the second bar
  is `GAME BOOSTER` (green selected), `SYSTEM CLEAN`, `SPEED UP`, `DEFRAG`,
  `MY RIG`.
- **Left sidebar** (~200 px, dark `#161616`, shown on Launcher): header `‹ GAMES`
  with refresh and `+` icons; items with glyph icons: `Summary` (selected, light
  `#2a2a2a` rounded row), `All games 3`, `Installed 3`, `Favorites`, `Steam 2`.
  Hovering rows highlight; counts are right-aligned grey. Bottom-left small blue
  Discord/chat bubble button.

### Cards, colours, controls

- Background `#202020`/`#1b1b1b`, cards `#141414` with very subtle borders,
  radius ~6 px, flat rather than shadowed. Green accent is the same Razer green
  `#44D62C`; secondary text grey `#9a9a9a`; headings uppercase white 13-15 px
  tracked; large hero text bold white.
- Buttons: green filled pill/rounded rect for primary (`BOOST NOW`, `CONNECT
  PLATFORMS`), dark outline for secondary. Checkboxes are small squares with green
  tick when on. Lists use compact rows with 16 px icons and right-side values.
- Launcher content area: centred empty-state hero text block (`CONNECT RAZER CORTEX
  TO GAME PLATFORMS TO SEE ALL YOUR GAME STATS HERE.` + green underline link) with
  a small game-platform illustration on the right; section `MY CLIPS` horizontal
  image cards (large banner card + 2 smaller); `POPULAR RIGHT NOW` horizontal
  cover carousel with arrows and an advertisement overlay at bottom.
- Booster (`GAME BOOSTER`): top summary block with large status text `20 items
  will be optimized` / `Found 84 items ready for optimization`, `Auto-Boost`
  toggle and green `BOOST NOW` button; `Recommended Settings` checkbox row (on);
  `Specials` checklist (Disable CPU Sleep Mode, Enable game power solutions, Clear
  clipboard, Clean RAM, Sticky key, Disable Cortana, Disable Background Apps,
  Disable Telemetry, Disable Report Problem, Windows key, Launch game on Game
  Desktop; 9 of 11 checked); `Processes` list (Memory Usage, each process with
  checkbox, name, RAM MB; 0 of 34 checked). The list scrolls under a fixed summary.

## What Synapsis copies (structure, drawn by us)

No Razer image, icon or logo file is reused. Synapsis draws its own mark, device
mesh, icons and cards with the same information architecture:

- One toolbar only (the black top app bar from the first draft was removed on
  request because it repeated the sidebar): back/forward/refresh, centred page
  title, and right side with status (LIVE, game state), app grid, gear and avatar.
  Window title is the native title bar; sidebar modules replace the old app tabs.
- Left sidebar with modules and the live detected-device list (the brief asks for a
  sidebar; Razer Synapse 4 on this PC uses top tabs only, Chroma Studio uses a left
  layers panel and Cortex uses a left games sidebar).
- Device page: device hero, then pill tab strip (selected solid green `#44D62C`
  with dark text), then two-column dark cards with green uppercase section labels,
  pill toggles, green sliders and green-outlined choice pills.
- Chroma pages stay under the CHROMA/STUDIO top sections; Cortex-style performance
  summary is the PERFORMANCE section.
- Palette: `#1c1c1c` body, `#101010` cards, `#050505` app bar, `#44D62C` accent,
  `#f2f2f2` primary text, `#9a9a9a` secondary text, radius 6-8 px, 16-20 px card
  padding.
