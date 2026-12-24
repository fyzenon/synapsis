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
use std::time::{Duration, Instant};

use crate::driver::platform::{self, ChromaSdkApp, RazerAppProcess};

/// A scan still in flight after this long is treated as lost and reported; the
/// next 2 s request starts a fresh scan.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(10);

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
    /// True when the companion-app lists were refreshed in this scan. A process-only scan
    /// leaves them untouched and must not clear the stored lists.
    pub companion: bool,
}

/// Something the UI thread should handle from the background scan.
pub enum ScanEvent {
    /// A finished scan (Ok) or a scan that panicked/failed (Err message).
    Result(Result<ScanResult, String>),
    /// The worker stopped or a scan was lost; the UI logs this once.
    Warning(String),
}

/// The scan itself: the same calls as the old UI scan, in the same order.
fn scan_now(companion: bool) -> ScanResult {
    let (names, fullscreen) = crate::driver::DriverEngine::collect_process_scan();
    // The Chroma SDK app check lists the modules of every process and costs about 100 ms.
    // It runs only on companion scans; process scans stay cheap for idle CPU.
    let (razer, chroma) = if companion {
        (platform::detect_razer_apps(), platform::detect_chroma_sdk_apps())
    } else {
        (Vec::new(), Vec::new())
    };
    ScanResult { names, fullscreen, razer, chroma, companion }
}

/// True when `sig` differs from the last remembered signature (and remembers it).
fn remembered_changed(last: &mut Option<String>, sig: String) -> bool {
    if last.as_deref() == Some(sig.as_str()) {
        false
    } else {
        *last = Some(sig);
        true
    }
}

/// One worker thread that runs `scan_now` on request. Dropping the value
/// closes the request channel and the thread ends.
pub struct BgScan {
    tx: Sender<bool>,
    rx: Receiver<Result<ScanResult, String>>,
    in_flight: bool,
    started_at: Option<Instant>,
    alive: bool,
    reported_dead: bool,
    pending: Vec<ScanEvent>,
}

impl BgScan {
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let (tx, req_rx) = std::sync::mpsc::channel::<bool>();
        let (res_tx, rx) = std::sync::mpsc::channel::<Result<ScanResult, String>>();
        let spawned = std::thread::Builder::new()
            .name("synapsis-bg-scan".into())
            .spawn(move || {
                let mut last_names: Option<String> = None;
                let mut last_comp: Option<String> = None;
                while let Ok(companion) = req_rx.recv() {
                    let res = std::panic::catch_unwind(|| scan_now(companion))
                        .map_err(|_| "the background scan stopped with an internal error".to_string());
                    let wake = match &res {
                        Ok(scan) => {
                            // Wake the UI only when something changed. An identical result waits
                            // in the channel until the UI's next scheduled frame polls it, so a
                            // quiet idle window does not repaint after every scan.
                            let names = format!("{:?}|{:?}", scan.names, scan.fullscreen);
                            let mut changed = remembered_changed(&mut last_names, names);
                            if scan.companion {
                                let comp = format!("{:?}|{:?}", scan.razer, scan.chroma);
                                changed |= remembered_changed(&mut last_comp, comp);
                            }
                            changed
                        }
                        _ => true,
                    };
                    if res_tx.send(res).is_err() {
                        break;
                    }
                    if wake {
                        ctx.request_repaint();
                    }
                }
            });
        let mut pending = Vec::new();
        let alive = match spawned {
            Ok(_) => true,
            Err(e) => {
                pending.push(ScanEvent::Warning(format!(
                    "the scan thread did not start ({e}); periodic process scans are off"
                )));
                false
            }
        };
        Self { tx, rx, in_flight: false, started_at: None, alive, reported_dead: false, pending }
    }

    /// Ask for a scan. Returns true when the request was queued; false when a scan is still in
    /// flight (the caller keeps its due time) or the worker is stopped. A scan in flight
    /// longer than SCAN_TIMEOUT is dropped with a warning and a new one starts; a stopped
    /// worker is reported once and not retried.
    pub fn request(&mut self, companion: bool) -> bool {
        if self.in_flight {
            let stale = self
                .started_at
                .map(|t| t.elapsed() > SCAN_TIMEOUT)
                .unwrap_or(false);
            if !stale {
                return false;
            }
            self.in_flight = false;
            self.started_at = None;
            self.pending.push(ScanEvent::Warning(format!(
                "a process scan took longer than {} s and was dropped; the next scan starts fresh",
                SCAN_TIMEOUT.as_secs()
            )));
        }
        if !self.alive {
            return false;
        }
        self.in_flight = true;
        self.started_at = Some(Instant::now());
        if self.tx.send(companion).is_err() {
            self.in_flight = false;
            self.started_at = None;
            self.alive = false;
            if !self.reported_dead {
                self.reported_dead = true;
                self.pending.push(ScanEvent::Warning(
                    "the scan worker stopped; periodic process scans are paused until Synapsis restarts".into(),
                ));
            }
            return false;
        }
        true
    }

    /// Take finished scans and warnings since the last call (usually zero or one).
    pub fn poll(&mut self) -> Vec<ScanEvent> {
        let mut out = std::mem::take(&mut self.pending);
        loop {
            match self.rx.try_recv() {
                Ok(r) => {
                    self.in_flight = false;
                    self.started_at = None;
                    out.push(ScanEvent::Result(r));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.in_flight = false;
                    self.started_at = None;
                    self.alive = false;
                    if !self.reported_dead {
                        self.reported_dead = true;
                        out.push(ScanEvent::Warning(
                            "the scan worker stopped; periodic process scans are paused until Synapsis restarts".into(),
                        ));
                    }
                    break;
                }
            }
        }
        out
    }

    pub fn in_flight(&self) -> bool {
        self.in_flight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    fn warning_count(events: &[ScanEvent]) -> usize {
        events.iter().filter(|e| matches!(e, ScanEvent::Warning(_))).count()
    }

    #[test]
    fn background_scan_runs_off_thread_and_returns_one_result() {
        let mut bg = BgScan::start(eframe::egui::Context::default());
        bg.request(false);
        assert!(bg.in_flight());
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut results = Vec::new();
        while Instant::now() < deadline && results.is_empty() {
            for ev in bg.poll() {
                if let ScanEvent::Result(r) = ev {
                    results.push(r);
                }
            }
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
            // Linux process names are normalized to the .exe form used by game rules.
            let want = if me.ends_with(".exe") { me.clone() } else { format!("{me}.exe") };
            assert!(
                scan.names.iter().any(|n| n.to_ascii_lowercase() == want),
                "this process ({want}) must be in the scanned process list"
            );
        }
        // The worker is ready for the next request.
        bg.request(false);
        assert!(bg.in_flight());
    }

    #[test]
    fn identical_results_are_remembered_and_do_not_wake_twice() {
        let mut last: Option<String> = None;
        assert!(remembered_changed(&mut last, "a".into()), "first result is new");
        assert!(!remembered_changed(&mut last, "a".into()), "same result does not wake the UI");
        assert!(remembered_changed(&mut last, "b".into()), "changed result wakes the UI");
        assert!(!remembered_changed(&mut last, "b".into()));
    }

    #[test]
    fn stale_scan_is_dropped_and_reported() {
        let (tx, _req_rx) = channel::<bool>();
        let (_res_tx, rx) = channel::<Result<ScanResult, String>>();
        let old = Instant::now() - SCAN_TIMEOUT - Duration::from_millis(1);
        let mut bg = BgScan {
            tx,
            rx,
            in_flight: true,
            started_at: Some(old),
            alive: true,
            reported_dead: false,
            pending: Vec::new(),
        };
        bg.request(false);
        assert!(bg.in_flight(), "a fresh request replaces the stale one");
        let events = bg.poll();
        assert_eq!(warning_count(&events), 1, "the dropped scan is reported");
    }

    #[test]
    fn worker_disconnect_is_reported_once_and_not_retried() {
        let (tx, _req_rx) = channel::<bool>();
        let (res_tx, rx) = channel::<Result<ScanResult, String>>();
        drop(res_tx);
        let mut bg = BgScan {
            tx,
            rx,
            in_flight: true,
            started_at: Some(Instant::now()),
            alive: true,
            reported_dead: false,
            pending: Vec::new(),
        };
        let first = bg.poll();
        assert_eq!(warning_count(&first), 1);
        assert!(!bg.in_flight());
        assert!(bg.poll().is_empty(), "the stop is reported only once");
        bg.request(false);
        assert!(!bg.in_flight(), "a stopped worker is not retried");
        assert!(bg.poll().is_empty());
    }
}
