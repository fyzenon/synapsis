# Wake check: what to look at with your own eyes

Synapsis was tested with the screen locked and the headset not watched by eye.
These are the few things that only a person in front of the PC can confirm.
Everything here needs the wired Razer Kraken V4 headset plugged in, `dist\synapsis.exe`
open (it starts from `dist\synapsis.exe` or from the tray icon), and the PC unlocked.

## 1. LED colours and mapping

1. Open **Chroma Effects**, pick **Static**, set the first colour to pure red
   (`#FF0000`), brightness 100, and press **Push to device**.
2. Then pick **Spectrum Cycling** and press **Push to device**.

What right looks like:

- Static red: all 9 LEDs around both earcups glow pure red (not pink or dim).
  (Earlier rounds saw `#A63030` as a light red/pink and pure red as red, so the
  mapping is right if pure red looks red.)
- Spectrum: a red-orange-yellow-green-cyan-blue-violet rainbow around the ring in
  the same order as the 9-dot preview strip on the page.
- Wire LED 0 to 8 run around the **right earcup counter-clockwise** starting at the
  top centre: top centre (red), upper-left (orange), left (yellow), lower-left
  (green), bottom-left (spring green), bottom centre (cyan), lower-right (azure),
  right (blue-violet), upper-right (violet). The **left earcup mirrors** it
  (top centre red, upper-right orange, right yellow ... upper-left violet).
- The rainbow turns slowly as one piece (about 0.055 turn per second at speed 1).
- What would be wrong: a random or scrambled colour order, one earcup out of
  step with the other, one dead LED, or pink at the "violet" end.

## 2. Effects moving

1. On **Chroma Effects**, push **Wave** (speed 1).
2. Watch the ring for 10 seconds, then push **Breathing**.

What right looks like:

- Wave: one bright spot travels around the ring LED by LED (LED 0 -> 1 -> ... -> 8
  -> 0) with a fading tail, smooth at 25 frames per second, not stepping or frozen.
- Breathing: the whole ring fades up and down smoothly in a 7-second cycle.
- Leaving the page or pushing **Static** stops the animation at once.
- What would be wrong: a frozen frame, strobing, or a bright spot that jumps two
  LEDs at a time.

## 3. Volume staying put

1. Note the current Windows playback volume and microphone volume (Quick Settings
   or Settings > System > Sound), for example 70% and 75%.
2. Open Synapsis (or leave it running in the tray). Do **not** drag any volume
   slider and do **not** press **Apply to headset**.
3. Wait 20 seconds, then unplug the headset USB cable and plug it back in.
4. Check the Windows playback and microphone volume again.

What right looks like:

- Both levels are the same as before, unmuted, after opening Synapsis and after the
  headset reconnects.
- In `%APPDATA%\Synapsis\synapsis.log` there is no "Windows audio updated" line
  unless you pressed Apply. Hotplug only logs lighting, HID audio/THX restore and
  the short connect notice.
- The level changes only when you drag a volume slider on Devices > Audio or Mic,
  or press **Apply to headset**.

## 4. A saved clip playing

1. On the **Clips** page turn **Replay buffer on**, switch **Games only** off so it
   buffers everything, and wait about 35 seconds (the status shows the buffer is
   running).
2. Press **Save clip now** (or the default hotkey `Ctrl+Alt+C`).
3. When the clip appears in the list, press **Play**; also press **Open in folder**
   and play the `.mp4` in your normal media player.
4. Look in `C:\Users\<you>\Videos\Synapsis\Clips` (or the folder set on the page).

What right looks like:

- A new clip appears within a few seconds, with a size of a few MB to about 20 MB
  for 30 seconds at the default 20 Mbps.
- The clip shows the last ~30 seconds of the desktop and plays from start to end
  with picture and sound (microphone if "Microphone" is on in the clip settings).
- There is no `.part.mp4` or `.ts` file left in the Clips folder.
- What would be wrong: a black or frozen picture, a clip that cuts off early, or a
  file that a player refuses. Note it and check item 1 of the open list in
  `README.md` (DXGI capture): the capture source is the first thing to look at.

## 5. Unplug and plug the headset back in

1. With Synapsis open (works while it sits in the tray), pull the headset USB
   cable, wait a few seconds, push it back in.
2. Watch the Devices page and the tray area.

What right looks like:

- Unplug: a short notice `Kraken V4 disconnected`, Devices shows `MY DEVICES (0)`
  and "No Razer device found", the tray icon stays, the window stays open.
- Plug back: a short notice `Kraken V4 connected`, the Devices list shows exactly
  **one** card `Razer Kraken V4 (Wired)`, and the lighting and audio settings from
  the active profile are restored with no click.
- The log has one `Hotplug (USB device event)` detach line and one attach line per
  cable event.
