# Round 23 - visualizer stall fixed (2 s scan moved to a background thread)

Final build: `dist/synapsis.exe`, 12,537,344 bytes, SHA-256
`37ffe842136c92dbd63162939bdf6c995dc4a0d8f3b3bdad17e5d05f390e6b7b`.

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

## Result

Setup: final build, replay buffer on, wired Kraken V4, tone loop on the default
playback endpoint, Visualizer page. The PC was locked, so the buffer ran its GDI
fallback (log: `capture backend GDI software fallback (gdigrab, CPU scale)`).

Visualizer frames (raw TX timestamps in `verification/round23-frames-tx.log`,
analysis in `verification/round23-visualizer.txt`), measured from 5 s after the
visualizer started:

- **2069 TX frames over 82.720 s = 25.00 fps**
- gap: min 34 ms, median 39 ms, mean 40.00 ms, 95th percentile 45 ms, **max 49 ms**
- gaps over 55 ms: **0** (before: 15 gaps of 101-164 ms, one every 2.0 s)
- no periodic gap remains.

The whole UI stays responsive during the scans because the scans no longer run
on the UI thread; the frame gaps above are UI ticks and none is longer than
49 ms.

CPU while streaming with the buffer on (20 s sample): Synapsis 61.1%, ffmpeg
3.1% of one core (total 64.2%; Round 22: 60.4% + 3.2%).

Idle with the buffer on (locked GDI fallback, 25 s sample):
`verification/round23-gdi-idle.txt`: Synapsis 8.6% + ffmpeg 5.0% = 13.6% of one
core, under 15%. The capture/encode path is unchanged, so the Round 22 DXGI
figures (7.1% idle, 22.0% motion at 1080p60) remain valid. DXGI was not re-run:
the screen was locked when tested (`ddagrab` probe returned no frame).

## Checks on the final build

- `cargo test --release`: 129 passed, 0 failed; new test
  `background_scan_runs_off_thread_and_returns_one_result` requests a scan from
  the worker, gets one result containing this process, and confirms the worker
  takes the next request.
- `--self-check`: 34 passed, 0 failed.
- `--watch-check`: 3 passed, 0 failed.
- `--probe-devices`: exit 0.
- `--handle-loop-check`: 300/300 pushes, handles 149 -> 149.
