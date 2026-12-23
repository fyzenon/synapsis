//! Synapsis-rendered RedDragon per-key animation over EVision live colours (0x12 / 0x13).
//!
//! The keyboard stores only static per-key colours (mode 20); its own animated modes are
//! whole-keyboard effects with one header colour and one global speed. For Breathing, Fade,
//! Wave and Spectrum on the per-key page, this worker thread renders 128-entry live colour
//! frames at 25 fps and writes them with command 0x12 (RAM only). The keyboard drops live
//! colours after a short idle time and goes back to its stored lighting, so frames are re-sent
//! every 40 ms and command 0x13 ends the live colours when the animation stops.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::core::lighting::rd_live_frame;
use crate::core::model::{RdBrushAnim, Rgb};
use crate::driver::brands::{reddragon_end_live, reddragon_write_live_frame};

/// Interval between live colour frames: 25 frames per second.
pub const RD_LIVE_INTERVAL: Duration = Duration::from_millis(40);
/// Wait before Synapsis tries a failed live write again (unplugged keyboard, busy device).
const RD_LIVE_RETRY: Duration = Duration::from_secs(2);

/// Everything the worker needs for one animation stream. `live_to_led[i]` is the flash LED
/// slot (row * 21 + column) lit by live entry i, or 255 when entry i is not a keyboard key.
#[derive(Clone, Debug, PartialEq)]
pub struct RdLiveJob {
    pub path: String,
    pub live_to_led: Vec<u8>,
    pub led_pos: Vec<f32>,
    pub keys: Vec<Rgb>,
    pub anim: RdBrushAnim,
    pub speed: u8,
    pub offset: u8,
}

/// Log line from the animation worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RdLiveEvent {
    Info(String),
    Warn(String),
}

enum Cmd {
    Set(Option<RdLiveJob>),
    Stop(mpsc::Sender<()>),
}

/// Owner of the RedDragon live animation worker. The app sets the desired job every frame;
/// the worker only runs while an animation is chosen.
pub struct Controller {
    tx: Option<mpsc::Sender<Cmd>>,
    events_tx: mpsc::Sender<RdLiveEvent>,
    events_rx: mpsc::Receiver<RdLiveEvent>,
    current: Option<RdLiveJob>,
    frames: Arc<AtomicU64>,
    streaming: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        let (events_tx, events_rx) = mpsc::channel();
        Self {
            tx: None,
            events_tx,
            events_rx,
            current: None,
            frames: Arc::new(AtomicU64::new(0)),
            streaming: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    /// Ask for this animation stream (Some) or none (None). Sending the same job again does
    /// nothing; a change of painted colours or sliders updates the running stream in place.
    pub fn set_job(&mut self, job: Option<RdLiveJob>) {
        if job == self.current {
            return;
        }
        if job.is_some() && self.tx.is_none() {
            self.start_worker();
        }
        if let Some(tx) = &self.tx {
            if tx.send(Cmd::Set(job.clone())).is_err() {
                // The worker ended; forget it so a later job can start a fresh one.
                self.tx = None;
                self.streaming.store(false, Ordering::Relaxed);
            }
        }
        self.current = job;
    }

    fn start_worker(&mut self) {
        let (tx, rx) = mpsc::channel();
        let events = self.events_tx.clone();
        let frames = self.frames.clone();
        let streaming = self.streaming.clone();
        match std::thread::Builder::new().name("synapsis-rd-live".into()).spawn(move || worker(rx, events, frames, streaming)) {
            Ok(handle) => {
                self.tx = Some(tx);
                self.worker = Some(handle);
            }
            Err(e) => {
                let _ = self.events_tx.send(RdLiveEvent::Warn(format!(
                    "RedDragon live animation could not start its worker thread: {e}. The keyboard stays on its stored lighting."
                )));
            }
        }
    }

    /// True while the worker is writing live colour frames to the keyboard.
    pub fn is_streaming(&self) -> bool {
        self.streaming.load(Ordering::Relaxed)
    }

    /// Frames written since the current animation stream started.
    pub fn frames_sent(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Take the log lines the worker produced since the last call.
    pub fn poll_events(&mut self) -> Vec<RdLiveEvent> {
        self.events_rx.try_iter().collect()
    }

    /// End live colours on the keyboard (command 0x13), stop the worker and wait for it.
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let (ack_tx, ack_rx) = mpsc::channel();
            if tx.send(Cmd::Stop(ack_tx)).is_ok() {
                let _ = ack_rx.recv_timeout(Duration::from_millis(1500));
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.current = None;
        self.streaming.store(false, Ordering::Relaxed);
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn stop_live(job: &RdLiveJob, live_on: &mut bool, sent: &mut u64, started: Instant, tx: &mpsc::Sender<RdLiveEvent>, streaming: &AtomicBool, reason: &str) {
    if *live_on {
        let _ = reddragon_end_live(&job.path);
        *live_on = false;
        streaming.store(false, Ordering::Relaxed);
        let elapsed = started.elapsed().as_secs_f32();
        let _ = tx.send(RdLiveEvent::Info(format!(
            "RedDragon live animation stopped ({reason}) after {sent} frames in {elapsed:.1} s; command 0x13 sent, the keyboard shows its stored lighting again."
        )));
    }
    *sent = 0;
}

fn worker(rx: mpsc::Receiver<Cmd>, tx: mpsc::Sender<RdLiveEvent>, frames: Arc<AtomicU64>, streaming: Arc<AtomicBool>) {
    let mut job: Option<RdLiveJob> = None;
    let mut live_on = false;
    let mut failed_once = false;
    let mut retry_at: Option<Instant> = None;
    let mut origin = Instant::now();
    let mut t_base = 0f32;
    let mut next_due = Instant::now();
    let mut sent: u64 = 0;
    let mut live_started = Instant::now();
    loop {
        let now = Instant::now();
        let waiting_retry = retry_at.map(|r| r > now).unwrap_or(false);
        let wait = if job.is_some() && !waiting_retry {
            next_due.saturating_duration_since(now).min(Duration::from_millis(200))
        } else {
            Duration::from_millis(200)
        };
        match rx.recv_timeout(wait) {
            Ok(Cmd::Stop(ack)) => {
                if let Some(j) = &job {
                    stop_live(j, &mut live_on, &mut sent, live_started, &tx, &streaming, "application closed");
                }
                streaming.store(false, Ordering::Relaxed);
                let _ = ack.send(());
                return;
            }
            Ok(Cmd::Set(new_job)) => {
                if job == new_job {
                    continue;
                }
                let same_stream = matches!((&job, &new_job), (Some(a), Some(b)) if a.path == b.path && a.anim == b.anim);
                if let Some(old) = &job {
                    if !same_stream {
                        stop_live(old, &mut live_on, &mut sent, live_started, &tx, &streaming, "the animation or keyboard changed");
                    } else {
                        // Same animation and keyboard: keep the phase running while the painted
                        // colours or the sliders change.
                        t_base += origin.elapsed().as_secs_f32();
                        origin = Instant::now();
                    }
                }
                match new_job {
                    None => {
                        job = None;
                        live_on = false;
                        failed_once = false;
                        retry_at = None;
                    }
                    Some(nj) => {
                        if job.is_none() || !same_stream {
                            origin = Instant::now();
                            t_base = 0.0;
                        }
                        job = Some(nj);
                        failed_once = false;
                        retry_at = None;
                        next_due = Instant::now();
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(j) = &job {
                    stop_live(j, &mut live_on, &mut sent, live_started, &tx, &streaming, "controller closed");
                }
                return;
            }
        }
        let Some(j) = &job else { continue };
        let now = Instant::now();
        if retry_at.map(|r| now < r).unwrap_or(false) || now < next_due {
            continue;
        }
        let t = t_base + origin.elapsed().as_secs_f32();
        let frame = rd_live_frame(&j.keys, &j.live_to_led, &j.led_pos, j.anim, j.speed, j.offset, t);
        match reddragon_write_live_frame(&j.path, &frame) {
            Ok(()) => {
                if !live_on {
                    live_on = true;
                    live_started = Instant::now();
                    streaming.store(true, Ordering::Relaxed);
                    let _ = tx.send(RdLiveEvent::Info(format!(
                        "RedDragon live animation started: {} drawn by Synapsis at 25 fps (EVision live colours 0x12, RAM only, 128 entries). The keyboard's stored mode 20 colours are not changed.",
                        j.anim.label()
                    )));
                }
                sent += 1;
                frames.store(sent, Ordering::Relaxed);
                if failed_once {
                    failed_once = false;
                    let _ = tx.send(RdLiveEvent::Info("RedDragon live animation resumed: the keyboard answers live colour frames again.".into()));
                }
                let after = Instant::now();
                next_due = if next_due + RD_LIVE_INTERVAL > after { next_due + RD_LIVE_INTERVAL } else { after + RD_LIVE_INTERVAL };
            }
            Err(e) => {
                if live_on {
                    let _ = reddragon_end_live(&j.path);
                    live_on = false;
                    streaming.store(false, Ordering::Relaxed);
                }
                if !failed_once {
                    failed_once = true;
                    let _ = tx.send(RdLiveEvent::Warn(format!(
                        "RedDragon live animation paused: {e} The keyboard stays on its stored lighting; Synapsis retries every 2 s while this animation is chosen."
                    )));
                }
                retry_at = Some(Instant::now() + RD_LIVE_RETRY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_without_a_job_never_starts_a_worker() {
        let mut c = Controller::new();
        c.set_job(None);
        assert!(!c.is_streaming());
        assert_eq!(c.frames_sent(), 0);
        assert!(c.poll_events().is_empty());
        c.shutdown();
        assert!(!c.is_streaming());
    }

    #[test]
    fn live_interval_is_25_fps() {
        assert_eq!(RD_LIVE_INTERVAL.as_millis(), 40);
    }
}
