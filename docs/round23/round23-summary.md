# Round 23 - visualizer stall fixed (2 s scan moved to a background thread)

Final build: `dist/synapsis.exe`, 12,543,488 bytes, SHA-256
`a0017b352f4061c9a9e28fefd3f705851960575ba167c6a0d8ee6e8dc6e39654`.

## Problem

The 2 s timer in `update` (`src/app/mod.rs`) ran the whole scan on the UI thread:

1. `engine.refresh_processes` -> `platform::list_processes` + `foreground_fullscreen_process`.
2. `detect_razer_apps` -> another process snapshot.
3. `detect_chroma_sdk_apps` -> a third process snapshot, then `OpenProcess` +
   `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)` and a module list for every process.

That took 100-165 ms every 2 s. The whole app froze for that time, and the
visualizer (driven by UI ticks on a 40 ms grid) lost the frames that fell in the
gap: 24.06-24.62 fps in Round 22, with gaps of 101-164 ms exactly every 2.0 s.

## Fix (only where the scan runs)

New `src/app/bg_scan.rs`:

- `BgScan` owns one worker thread named `synapsis-bg-scan`, a request channel and
  a result channel. `start(ctx)` takes the egui context; after sending a result
  the worker calls `ctx.request_repaint()`, so the UI applies it at once.
- `scan_now()` makes the same calls in the same order:
  `DriverEngine::collect_process_scan()` (process list + foreground fullscreen
  from one snapshot), `platform::detect_razer_apps()`,
  `platform::detect_chroma_sdk_apps()`. Nothing in the detection code changed.
- `BgScan::request()` asks for a scan unless one is already in flight;
  `BgScan::poll()` returns finished results. A panic in a scan is caught and
  returned as an error (logged as `Process scan failed: ...`), and the worker
  stays alive for the next request.
- `DriverEngine::collect_process_scan()` is shared with `refresh_processes`, so
  the direct path (startup, `Scan now`, after Close App(s)) and the periodic
  background path build the process snapshot the same way.

`src/app/mod.rs`:

- The 2 s timer now only calls `self.bg_scan.request()`.
- New `poll_bg_scan()` runs every frame: for each finished result it calls
  `engine.apply_detection(scan.names, scan.fullscreen, &self.data)`, then
  `apply_companion_apps(scan.razer, scan.chroma, false)` (the apply/logging part
  of `scan_companion_apps`, split out without changes), then
  `handle_auto_switch()` - the same sequence the UI thread ran before.
- The UI thread no longer takes any process snapshot, module list or Razer/Chroma
  app scan in the 2 s loop.

Worker health (follow-up in the same round):

- A scan still in flight after 10 s (`SCAN_TIMEOUT`) is dropped with a logged
  warning (`Background scan: a process scan took longer than 10 s and was
  dropped; the next scan starts fresh`) and the next 2 s request starts a new one.
- If the worker stops (result channel disconnected or request send fails), the UI
  logs one warning (`the scan worker stopped; periodic process scans are paused
  until Synapsis restarts`) and does not retry a dead worker.
- A scan that fails (`Err`) still runs `handle_auto_switch()` for that cycle.
- Two new unit tests: `stale_scan_is_dropped_and_reported` and
  `worker_disconnect_is_reported_once_and_not_retried`.

## Result

Setup: final build, replay buffer on, wired Kraken V4, tone loop on the default
playback endpoint, Visualizer page. The PC was locked, so the buffer ran its GDI
fallback (log: `capture backend GDI software fallback (gdigrab, CPU scale)`).

Visualizer frames on the final build (raw TX timestamps in
`verification/round23-frames-tx.log`, analysis in
`verification/round23-visualizer.txt`), whole run in the committed extract:

- **1826 TX frames over 73.003 s = 25.00 fps** (1701 frames over 68.001 s =
  25.00 fps from 5 s after the first frame)
- gap: min 34 ms, median 39 ms, mean 40.00 ms, 95th percentile 45 ms, **max 49 ms**
- gaps over 55 ms: **0** (before: 15 gaps of 101-164 ms, one every 2.0 s)
- no periodic gap remains.

An earlier run on the same final build with the CPU sampler active during
streaming (20 s) gave 24.89 fps with 8 gaps of 60-207 ms that were not on a 2 s
grid (one matched a screen-motion/rate-switch event in the log); the clean rerun
above gave 25.00 fps with max gap 49 ms.

The whole UI stays responsive during the scans because the scans no longer run
on the UI thread; the frame gaps above are UI ticks and none is longer than
49 ms.

CPU while streaming with the buffer on (20 s sample, final build): Synapsis
62.2%, ffmpeg 3.4% of one core (total 65.6%; Round 22: 60.4% + 3.2%).

Idle with the buffer on (locked GDI fallback, 25 s sample, final build):
`verification/round23-gdi-idle.txt`: Synapsis 8.8% + ffmpeg 5.5% = 14.2% of one
core, under 15%. The capture/encode path is unchanged, so the Round 22 DXGI
figures (7.1% idle, 22.0% motion at 1080p60) remain valid. DXGI was not re-run:
the screen was locked when tested (`ddagrab` probe returned no frame).

## Checks on the final build

- `cargo test --release`: 131 passed, 0 failed; three new tests in
  `app::bg_scan`: `background_scan_runs_off_thread_and_returns_one_result`,
  `stale_scan_is_dropped_and_reported`,
  `worker_disconnect_is_reported_once_and_not_retried`.
- `--self-check`: 34 passed, 0 failed.
- `--watch-check`: 3 passed, 0 failed.
- `--probe-devices`: exit 0.
- `--handle-loop-check`: 300/300 pushes, handles 149 -> 149.
