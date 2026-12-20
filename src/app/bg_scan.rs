//! Round 23: background process and companion-app scan.
//!
//! Every 2 s the UI ran the process snapshot, the foreground fullscreen check,
//! the Razer app check and the Chroma SDK app check (which lists the modules of
//! every running process) on the UI thread. That froze the whole app for
//! 100-165 ms every 2 s and cost the visualizer its 25 fps. The same calls now
//! run on one worker thread (`synapsis-bg-scan`); the UI sends a request and
//! applies the finished result with the same code as before. What the scan
//! finds does not change.

use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use crate::driver::platform::{self, ChromaSdkApp, RazerAppProcess};

/// Raw result of one scan, collected off the UI thread.
pub struct ScanResult {
    /// Process names from the process snapshot (`list_processes`).
    pub names: Vec<String>,
    /// Foreground fullscreen process from the same snapshot.
    pub fullscreen: Option<String>,
    /// Razer Synapse / Chroma / Cortex apps running (read-only).
    pub razer: Vec<RazerAppProcess>,
    /// Third-party Chroma SDK apps that control lighting now.
    pub chroma: Vec<ChromaSdkApp>,
}

/// The scan itself: the same calls as the old UI scan, in the same order.
fn scan_now() -> ScanResult {
    let (names, fullscreen) = crate::driver::DriverEngine::collect_process_scan();
    let razer = platform::detect_razer_apps();
    let chroma = platform::detect_chroma_sdk_apps();
    ScanResult { names, fullscreen, razer, chroma }
}

/// One worker thread that runs `scan_now` on request. Dropping the value
/// closes the request channel and the thread ends.
pub struct BgScan {
    tx: Sender<()>,
    rx: Receiver<Result<ScanResult, String>>,
    in_flight: bool,
    alive: bool,
}

impl BgScan {
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let (tx, req_rx) = std::sync::mpsc::channel::<()>();
        let (res_tx, rx) = std::sync::mpsc::channel::<Result<ScanResult, String>>();
        let spawned = std::thread::Builder::new()
            .name("synapsis-bg-scan".into())
            .spawn(move || {
                while req_rx.recv().is_ok() {
                    let res = std::panic::catch_unwind(scan_now)
                        .map_err(|_| "the background scan stopped with an internal error".to_string());
                    if res_tx.send(res).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        let alive = match spawned {
            Ok(_) => true,
            Err(e) => {
                eprintln!("Synapsis: background scan thread did not start: {e}");
                false
            }
        };
        Self { tx, rx, in_flight: false, alive }
    }

    /// Ask the worker for a new scan unless one is already running.
    pub fn request(&mut self) {
        if self.in_flight || !self.alive {
            return;
        }
        self.in_flight = true;
        if self.tx.send(()).is_err() {
            self.in_flight = false;
            self.alive = false;
        }
    }

    /// Take finished scans since the last call (usually zero or one).
    pub fn poll(&mut self) -> Vec<Result<ScanResult, String>> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(r) => {
                    self.in_flight = false;
                    out.push(r);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.in_flight = false;
                    self.alive = false;
                    break;
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub fn in_flight(&self) -> bool {
        self.in_flight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn background_scan_runs_off_thread_and_returns_one_result() {
        let mut bg = BgScan::start(eframe::egui::Context::default());
        bg.request();
        assert!(bg.in_flight());
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut results = Vec::new();
        while Instant::now() < deadline && results.is_empty() {
            results = bg.poll();
            if results.is_empty() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(results.len(), 1, "one scan result expected");
        let scan = results.pop().unwrap().expect("scan result");
        assert!(!bg.in_flight());
        let me = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()));
        if let Some(me) = me {
            assert!(
                scan.names.iter().any(|n| n.to_ascii_lowercase() == me),
                "this process ({me}) must be in the scanned process list"
            );
        }
        // The worker is ready for the next request.
        bg.request();
        assert!(bg.in_flight());
    }
}
