# Round 22 - lightweight idle, DXGI capture, no console flash

Final build: `dist/synapsis.exe`, 12,497,920 bytes, SHA-256
`7822e1ddda291a6579ac004a3e09c6915d830245a76b8845077c1de34df2eadb`.

Note on evidence: `verification/round22-*.txt` files with prose in them are run
summaries typed from the live output; the raw files are the `*.log` outputs,
the soak TSV-style text, the console-watch output, `round22-frames-tx.log`
(extracted from the raw frames log) and the `round21-*` pattern. The unlocked
DXGI clip and raw DXGI log were not kept (the log was overwritten by later
locked runs and the clip file was removed), so the DXGI numbers below come from
the run notes, not from a raw file in the repo.

## 1. Console window flash (reported by Joseph)

Cause: helper console programs were started with `std::process::Command` without
`CREATE_NO_WINDOW`. Windows opened a short console window for each helper, and the
replay buffer now starts and stops ffmpeg on motion/idle switches, so the flash
could repeat.

Fix: new `src/win_proc.rs` with `hidden(Command)`, which sets the Windows
`CREATE_NO_WINDOW` flag (0x08000000). Applied to all 15 spawn sites:

- `src/clipper.rs`: ffmpeg dshow audio probe, DXGI `pick_capture` probe, ffprobe
  clip probe, replay-buffer ffmpeg (`spawn_buffer_ffmpeg`), manual recording
  ffmpeg, remux/mux ffmpeg (`mux_ts_to_mp4`).
- `src/app/clips.rs`: clip thumbnail ffmpeg, `explorer.exe /select`, `explorer.exe` folder.
- `src/app/connect.rs`: `sc query`, `reg query`.
- `src/app/devices.rs`: `control.exe mmsys.cpl`, `explorer.exe ms-settings:apps-volume`.
- `src/app/settings.rs`: `explorer.exe` data folder, `explorer.exe` lighting settings.

Evidence: `verification/round22-console-watch.txt`. A watcher polled every 40 ms
for 16 s while the final `dist\synapsis.exe` started with the replay buffer on
(Clips page, buffer arming, rate switch, storage scan): 0 console-like visible
windows (ConsoleWindowClass / CASCADIA / ffmpeg / ffprobe / sc / reg titles),
and all 35 ffmpeg, ffprobe and conhost processes seen had `MainWindowHandle = 0`.

## 2. Capture path and cost (targets: idle < 15%, motion < 50% of one core)

### What was tried

- ffmpeg idle options: `mpdecimate` 108% (worse than 90% gdigrab), `zscale` 210%,
  `-filter_threads 4` 95%, `scale` flags neighbor 117%. GDI `gdigrab` cannot
  scale, only crop (`-video_size` kept the top-left and lost the rest).
- GPU scale with `scale_d3d11` failed on this machine ("Could not create the
  texture (80070057)") with both bgra and nv12, with gdigrab and with ddagrab frames.
- AMF's own GPU filter `vpp_amf` works directly on `ddagrab` D3D11 frames:
  `ddagrab=output_idx=0:framerate=F:dup_frames=1,vpp_amf=w=1920:h=1080:format=nv12`
  -> `h264_amf`. The frames stay on the GPU until the encoder.
- Direct 8 s ffmpeg tests (60 fps, moving desktop): ddagrab + CPU `hwdownload` +
  `scale` + h264_amf = 78-82% of one core; ddagrab + `vpp_amf` + h264_amf = 10.9%
  with `dup_frames=1`, 5.3% with `dup_frames=0`; gdigrab 60 fps + scale + amf = 90.2%.

### Capture selection

`pick_capture(cfg)` probes DXGI at each buffer start with `probe_capture_args(cfg)`,
which builds on `capture_encode_args(cfg, 30, Dxgi)` (the exact chain the buffer
will run for the chosen encoder, audio input left out; hidden ffmpeg, 5 s
limit). With the CPU encoder (x264) the DXGI chain is
`ddagrab...,hwdownload,format=bgra,scale=1920:1080:flags=fast_bilinear` so the
D3D11 frames are downloaded before the CPU filter; that branch is unit-tested
only (PC locked before a live x264 run). If it delivers frames: `CaptureBackend::Dxgi`, logged as
`Replay buffer: capture backend DXGI Desktop Duplication (ddagrab, GPU scale/convert vpp_amf)`.
If not (locked session or display off): `CaptureBackend::Gdi` (gdigrab + CPU scale).
The buffer keeps the chosen backend for all rate switches.

Proof on the unlocked desktop (before the PC was locked again):

- Log line: `[00:00.785] INFO Clipping: Replay buffer: capture backend DXGI Desktop
  Duplication (ddagrab, GPU scale/convert vpp_amf); adaptive 2 fps idle / 60 fps motion.`
- Running ffmpeg command line (Win32_Process):
  `...ffmpeg.exe -hide_banner -loglevel error -init_hw_device d3d11va=dx -filter_complex
  ddagrab=output_idx=0:framerate=2:dup_frames=1,vpp_amf=w=1920:h=1080:format=nv12 -c:v
  h264_amf -quality quality -rc cbr -b:v 20000k -maxrate 20000k -bufsize 40000k -g 4 -bf 0
  -output_ts_offset 2.106 -f mpegts pipe:1` (no gdigrab).

### Measured numbers (unlocked desktop, DXGI path, buffer on, Clips page)

| Test | Synapsis | ffmpeg | Total | Memory |
| --- | ---: | ---: | ---: | --- |
| Idle, screen static, 30 s (2 fps idle mode) | 6.9% | 0.2% | **7.1%** of one core | WS 303.3 MB, private 454.9 MB |
| Motion, Synapsis window moved/resized every 120 ms for 12 s, 10 s sample (60 fps) | 15.0% | 7.0% | **22.0%** of one core | WS 335.1 MB, private 467.1 MB |

Both targets met on the DXGI path: 7.1% < 15% idle, 22.0% < 50% motion at 1080p60.

Clip saved while the picture was moving (DXGI path): `Clip_20261220_164556.mp4`,
29.2 s, 25.7 MB, 1920x1080 h264 + AAC, 837 frames. Frame gaps: 29 gaps of about
0.5 s (2 fps idle part), one switch gap, 806 gaps of 25 ms or less (60 fps run
during the 12 s motion). A 60 fps run of 60+ frames is present.

Note: these DXGI figures were taken with the same capture chain and adaptive code
while the PC was unlocked. After that Joseph locked the PC again; the last two
edits (first-frame log line, monitor poll 150 -> 250 ms, clip tick 150 -> 120 ms)
were checked on the locked GDI fallback, not re-run on DXGI.

### Locked / software fallback (final build, GDI, locked screen)

| Test | Synapsis | ffmpeg | Total |
| --- | ---: | ---: | ---: |
| Idle, screen static, 25 s (2 fps idle mode) | 6.8% | 6.1% | **12.8%** of one core |

Motion switch log (window resized 17 times over 2.5 s):
motion start engine clock 35.254 s, detected at 35.548 s = **0.29 s**;
`first full-rate frame arrived 237 ms after the switch started` (earlier runs
223 ms and 259 ms) -> **about 0.53 s from motion to full-rate frames**. The
monitor polls every 250 ms (an extra check runs within 50 ms of keyboard/mouse
input) and the clip tick runs every 120 ms. Drop back to 2 fps is 1.5 s after the
last screen change. Clip saved on this path after a motion switch:
30.5 s, 4.7 MB, 230 frames, 1920x1080.

## 3. Visualizer 25 fps with the buffer on

Fix: removed `|| self.viz_on` from `animating` (it forced a 60 fps UI repaint while
the visualizer's own frame grid is 40 ms, which produced the 21.6 fps), gave
`visualize::tick` a fixed 40 ms grid that requests a repaint exactly when the next
frame is due, sent `Visualizer frame` TX/RX lines to `synapsis-frames.log` (they
were rewriting the main log 50 times/s), and copied only the last 2048 audio
frames (16 KB) per tick instead of 1 s (384 KB).

Measured with buffer on, wired Kraken V4, tone loop playing; raw TX timestamps
are in `verification/round22-frames-tx.log` (extracted from the frames log):
713 frames over 29.594 s = **24.06 fps** (15 gaps over 90 ms: 101-164 ms, max
164 ms, median 39 ms, mean 41.56 ms) and 3876 frames over 157.42 s = **24.62 fps**
(79 gaps over 90 ms, max 271 ms, median 39 ms, mean 40.62 ms). Round 21 soak
baseline: 21.6 fps. The gaps over 100 ms happen exactly every 2.0 s. Cause: the
existing 2 s `refresh_processes` + `scan_companion_apps` step on the UI thread
(`detect_chroma_sdk_apps` opens every process and lists its modules). 25 fps
holds between those scans. CPU during one streaming sample: Synapsis 60.4%,
ffmpeg 3.2% (buffer idle). Main log `Visualizer frame` lines: 0.

## 4. Memory rings

- Replay ring: `VecDeque::with_capacity(ring_cap_bytes)` = 75,000,000 B at the
  default 20 Mbps / 30 s; trimmed before extend so it never doubles past the cap.
- Clip loopback ring: pre-sized to 130 s at the endpoint format (48 kHz stereo
  float = 49.9 MB), trimmed before extend.
- Visualizer loopback ring: pre-sized to 2 s (about 0.77 MB) instead of 130 s.
- 105 s memory sample with buffer on (locked, GDI fallback): private bytes
  460.0 MB in every sample (flat), working set 307.5-340.9 MB, handles 905-912,
  threads 12, ffmpeg WS 117-132 MB. Round 21 soak rose to WS 501 MB / private
  558 MB because the rings doubled; now private stays at its cap.

## 5. Checks on the final build

`cargo test --release`: 128 passed, 0 failed. `--self-check`: 34 passed, 0 failed.
`--watch-check`: 3 passed, 0 failed. `--probe-devices`: exit 0.
`--handle-loop-check`: 300/300 pushes, handles 149 -> 149.

## Follow-up fixes after the audit

- `pick_capture(cfg)` now probes the exact chain `capture_encode_args` builds
  for the configured encoder (one source of truth).
- x264 + DXGI fixed: `hwdownload,format=bgra` before the CPU `scale` (previously
  D3D11 frames went straight into a CPU filter). Unit test replaced the dead
  `&& false` assertion and covers the x264 chain and the probe arguments.
- Idle wake: `poll_capture_rate` wakes on any screen change recorded after the
  idle rate started (`BufferJob.idle_mark`), so a short one-off change seen
  during a UI stall is not missed; late final build re-checked on the locked
  GDI fallback (probe, motion switch, console watch).

## Still open

- DXGI idle/motion numbers were not re-run after the final poll/tick tweak
  because the PC was locked again; the raw DXGI log and clip were not kept.
- x264 + DXGI chain is unit-tested only (no live unlocked run).
- Visualizer holds 24.1-24.6 fps, not 25.0: the 2 s companion-app scan on the UI
  thread causes gaps of 100-165 ms every 2 s; moving that scan off the UI thread
  is the fix.
- Motion target < 50% is met on DXGI; the GDI fallback (locked screen) costs
  about 90% during motion in a direct ffmpeg test (no in-app motion sample).
- Physical checks for Joseph: saved clip plays by eye, LED look, volume, unplug.
