//! Synapsis-rendered RedDragon per-key lighting over EVision live colours (0x12 / 0x13):
//! brush animation (Breathing, Fade, Wave, Spectrum) and Color On Key Press.
//!
//! The keyboard stores only static per-key colours (mode 20); its own animated modes are
//! whole-keyboard effects with one header colour and one global speed, and it has no
//! key-press reactive effect and sends no key events over the vendor interface. For the
//! Synapsis brush animations this worker thread renders 128-entry live colour frames at
//! 25 fps and writes them with command 0x12 (RAM only). For Color On Key Press the base
//! frame is the painted (or animated) look with the pressed keys blended toward the press
//! colour; raw input events from `raw_input` record key down and key up in `PressState`.
//! With Static and no key lit, no frames are sent and the worker sleeps (zero wakeups).
//! Command 0x13 ends the live colours when the stream stops.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::core::lighting::{rd_live_frame, rd_press_overlay};
use crate::core::model::{RdBrushAnim, Rgb};
use crate::driver::brands::{reddragon_end_live, reddragon_write_live_frame};

/// Interval between live colour frames: 25 frames per second.
pub const RD_LIVE_INTERVAL: Duration = Duration::from_millis(40);
/// Wait before Synapsis tries a failed live write again (unplugged keyboard, busy device).
const RD_LIVE_RETRY: Duration = Duration::from_secs(2);
/// Bound of the worker event ring drained by the app (key presses while hidden cannot grow it).
const MAX_EVENTS: usize = 512;

/// One keyboard scan code: set 1 make code, E0 extended prefix, E1 Pause prefix.
pub type PressScan = (u16, bool, bool);

/// Color On Key Press settings sent with a job.
#[derive(Clone, Debug, PartialEq)]
pub struct RdPressCfg {
    pub colour: Rgb,
    pub fade_ms: u32,
}

/// One scan-code entry: scan code -> (live colour entry index, short key label).
#[derive(Clone, Debug, PartialEq)]
pub struct PressScanEntry {
    pub scan: PressScan,
    pub live: u8,
    pub label: &'static str,
}

/// Everything the worker needs for one live stream. `live_to_led[i]` is the flash LED
/// slot (row * 21 + column) lit by live entry i, or 255 when entry i is not a keyboard key.
/// `press` is Some when Color On Key Press is ON; `scan_map` maps scan codes to live entries.
#[derive(Clone, Debug, PartialEq)]
pub struct RdLiveJob {
    pub path: String,
    pub live_to_led: Vec<u8>,
    pub led_pos: Vec<f32>,
    pub keys: Vec<Rgb>,
    pub anim: RdBrushAnim,
    pub speed: u8,
    pub offset: u8,
    pub press: Option<RdPressCfg>,
    pub scan_map: Vec<PressScanEntry>,
}

/// Log line from the live worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RdLiveEvent {
    Info(String),
    Warn(String),
    /// Debug-file-only detail (key down/up transitions); not added to the window log ring.
    Debug(String),
}

enum Cmd {
    Set(Option<RdLiveJob>),
    Key,
    Stop(mpsc::Sender<()>),
}

type Events = Arc<Mutex<VecDeque<RdLiveEvent>>>;

fn emit(events: &Events, ev: RdLiveEvent) {
    // Write the line to the debug log file at once from this worker thread, so the file is
    // complete even while the window is hidden in the tray and no UI frame runs. With Debug
    // log off, worker_log does nothing. The event ring feeds the window log and status when
    // the UI next drains it; the line is not written to the file a second time.
    match &ev {
        RdLiveEvent::Info(m) => crate::crash::worker_log("INFO", m),
        RdLiveEvent::Warn(m) => crate::crash::worker_log("WARN", m),
        RdLiveEvent::Debug(m) => crate::crash::worker_log("DBG", m),
    }
    if let Ok(mut g) = events.lock() {
        g.push_back(ev);
        while g.len() > MAX_EVENTS {
            g.pop_front();
        }
    }
}

struct PressKey {
    /// When the key went down (not used for the fade; kept for debug detail).
    #[allow(dead_code)]
    down_at: Instant,
    /// None while the key is held; Some when it was released and the fade started.
    released_at: Option<Instant>,
    label: &'static str,
}

struct PressInner {
    enabled: bool,
    scan_map: Vec<PressScanEntry>,
    keys: HashMap<u8, PressKey>,
}

/// Shared key-press state between the raw input thread and the live worker. The raw input
/// callback calls `note_key` on key down and key up; the worker reads the active highlights.
pub struct PressState {
    inner: Mutex<PressInner>,
    waker: Mutex<Option<mpsc::Sender<Cmd>>>,
}

/// Snapshot of one lit key for debug transition logging.
#[derive(Clone, Debug, PartialEq)]
struct PressSnapshot {
    live: u8,
    label: &'static str,
    held: bool,
    intensity: f32,
}

impl PressState {
    fn new() -> Self {
        Self {
            inner: Mutex::new(PressInner { enabled: false, scan_map: Vec::new(), keys: HashMap::new() }),
            waker: Mutex::new(None),
        }
    }

    fn configure(&self, enabled: bool, scan_map: &[PressScanEntry]) {
        let mut g = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.enabled = enabled;
        if !enabled {
            g.keys.clear();
        }
        g.scan_map = if enabled { scan_map.to_vec() } else { Vec::new() };
    }

    fn set_waker(&self, tx: mpsc::Sender<Cmd>) {
        if let Ok(mut g) = self.waker.lock() {
            *g = Some(tx);
        }
    }

    /// Record one keyboard key event from raw input (read-only listener). Key down lights the
    /// key; key up starts its fade. Auto-repeat key-down events while the key is held are
    /// ignored. Events for keys that are not on the per-key layout are ignored.
    pub fn note_key(&self, scan: PressScan, down: bool) {
        let mut wake = false;
        {
            let mut g = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if g.enabled {
                // Copy the entry out so the key map can be borrowed mutably below.
                let found = g.scan_map.iter().find(|e| e.scan == scan).map(|e| (e.live, e.label));
                if let Some((live, label)) = found {
                    let now = Instant::now();
                    if down {
                        match g.keys.get_mut(&live) {
                            Some(k) if k.released_at.is_none() => {}
                            Some(k) => {
                                k.down_at = now;
                                k.released_at = None;
                                k.label = label;
                                wake = true;
                            }
                            None => {
                                g.keys.insert(live, PressKey { down_at: now, released_at: None, label });
                                wake = true;
                            }
                        }
                    } else if let Some(k) = g.keys.get_mut(&live) {
                        if k.released_at.is_none() {
                            k.released_at = Some(now);
                            wake = true;
                        }
                    }
                }
            }
        }
        if wake {
            let tx = self.waker.lock().ok().and_then(|g| g.clone());
            if let Some(tx) = tx {
                let _ = tx.send(Cmd::Key);
            }
        }
    }

    /// Number of keys currently lit or fading (shown on the keyboard page).
    pub fn lit_keys(&self) -> usize {
        match self.inner.lock() {
            Ok(g) => g.keys.len(),
            Err(p) => p.into_inner().keys.len(),
        }
    }

    /// Active highlights for one frame and a snapshot for transition logging. Keys whose fade
    /// finished are removed here.
    fn collect(&self, now: Instant, fade_ms: u32) -> (Vec<(u8, f32)>, Vec<PressSnapshot>) {
        let fade = fade_ms.clamp(100, 5000) as f32 / 1000.0;
        let mut active = Vec::new();
        let mut snap = Vec::new();
        let mut g = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.keys.retain(|live, k| {
            let intensity = match k.released_at {
                None => 1.0,
                Some(rel) => {
                    let elapsed = now.saturating_duration_since(rel).as_secs_f32();
                    if elapsed >= fade {
                        return false;
                    }
                    1.0 - elapsed / fade
                }
            };
            active.push((*live, intensity));
            snap.push(PressSnapshot { live: *live, label: k.label, held: k.released_at.is_none(), intensity });
            true
        });
        (active, snap)
    }
}

/// Owner of the RedDragon live worker. The app sets the desired job every frame; the worker
/// runs only while an animation is chosen or Color On Key Press is on.
pub struct Controller {
    tx: Option<mpsc::Sender<Cmd>>,
    events: Events,
    current: Option<RdLiveJob>,
    frames: Arc<AtomicU64>,
    streaming: Arc<AtomicBool>,
    press: Arc<PressState>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self {
            tx: None,
            events: Arc::new(Mutex::new(VecDeque::new())),
            current: None,
            frames: Arc::new(AtomicU64::new(0)),
            streaming: Arc::new(AtomicBool::new(false)),
            press: Arc::new(PressState::new()),
            worker: None,
        }
    }

    /// Shared key-press state for the raw input listener.
    pub fn press_handle(&self) -> Arc<PressState> {
        self.press.clone()
    }

    /// Ask for this live stream (Some) or none (None). Sending the same job again does
    /// nothing; a change of painted colours or sliders updates the running stream in place.
    pub fn set_job(&mut self, job: Option<RdLiveJob>) {
        if job == self.current {
            return;
        }
        if job.is_some() && self.tx.is_none() {
            self.start_worker();
        }
        // Raw input sees the Color On Key Press switch and scan map at once, before the
        // worker processes the job change.
        match &job {
            Some(j) => self.press.configure(j.press.is_some(), &j.scan_map),
            None => self.press.configure(false, &[]),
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
        let events = self.events.clone();
        let frames = self.frames.clone();
        let streaming = self.streaming.clone();
        let press = self.press.clone();
        self.press.set_waker(tx.clone());
        match std::thread::Builder::new().name("synapsis-rd-live".into()).spawn(move || worker(rx, events, frames, streaming, press)) {
            Ok(handle) => {
                self.tx = Some(tx);
                self.worker = Some(handle);
            }
            Err(e) => {
                emit(&self.events, RdLiveEvent::Warn(format!(
                    "RedDragon live animation could not start its worker thread: {e}. The keyboard stays on its stored lighting."
                )));
            }
        }
    }

    /// True while the worker is writing live colour frames to the keyboard.
    pub fn is_streaming(&self) -> bool {
        self.streaming.load(Ordering::Relaxed)
    }

    /// Frames written since the current live stream started.
    pub fn frames_sent(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Keys currently lit or fading by Color On Key Press.
    pub fn lit_keys(&self) -> usize {
        self.press.lit_keys()
    }

    /// Take the log lines the worker produced since the last call.
    pub fn poll_events(&mut self) -> Vec<RdLiveEvent> {
        let mut g = match self.events.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.drain(..).collect()
    }

    /// End live colours on the keyboard (command 0x13), stop the worker and wait for it.
    pub fn shutdown(&mut self) {
        self.press.configure(false, &[]);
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

fn stop_live(
    job: &RdLiveJob,
    live_on: &mut bool,
    sent: &mut u64,
    live_started: Instant,
    events: &Events,
    streaming: &AtomicBool,
    reason: &str,
) {
    if *live_on {
        let _ = reddragon_end_live(&job.path);
        *live_on = false;
        streaming.store(false, Ordering::Relaxed);
        let elapsed = live_started.elapsed().as_secs_f32();
        let line = if job.anim.is_synapsis() {
            format!("RedDragon live animation stopped ({reason}) after {sent} frames in {elapsed:.1} s; command 0x13 sent, the keyboard shows its stored lighting again.")
        } else {
            format!("RedDragon Color On Key Press stopped ({reason}) after {sent} frames in {elapsed:.1} s; command 0x13 sent, the keyboard shows its stored lighting again.")
        };
        emit(events, RdLiveEvent::Info(line));
    }
    *sent = 0;
}

fn worker(
    rx: mpsc::Receiver<Cmd>,
    events: Events,
    frames: Arc<AtomicU64>,
    streaming: Arc<AtomicBool>,
    press: Arc<PressState>,
) {
    let mut job: Option<RdLiveJob> = None;
    let mut live_on = false;
    let mut failed_once = false;
    let mut retry_at: Option<Instant> = None;
    let mut origin = Instant::now();
    let mut t_base = 0f32;
    let mut next_due = Instant::now();
    let mut sent: u64 = 0;
    let mut live_started = Instant::now();
    let mut last_snap: Vec<PressSnapshot> = Vec::new();
    loop {
        let now = Instant::now();
        let waiting_retry = retry_at.map(|r| r > now).unwrap_or(false);
        // Wait plan:
        // - no job: block until a command arrives (no wakeups while inactive)
        // - retry pending: sleep until retry_at (at most 2 s) or a command
        // - animation or a running live stream: sleep until the next 40 ms frame is due
        // - Color On Key Press with a Static base and nothing lit: block until a key press
        let wait: Option<Duration> = match &job {
            None => None,
            Some(j) => {
                if waiting_retry {
                    Some(retry_at.unwrap().saturating_duration_since(now).min(RD_LIVE_RETRY).max(Duration::from_millis(1)))
                } else if j.anim.is_synapsis() || live_on {
                    Some(next_due.saturating_duration_since(now).max(Duration::from_millis(1)))
                } else {
                    None
                }
            }
        };
        let msg = match wait {
            None => match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => {
                    if let Some(j) = &job {
                        stop_live(j, &mut live_on, &mut sent, live_started, &events, &streaming, "controller closed");
                    }
                    return;
                }
            },
            Some(d) => match rx.recv_timeout(d) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some(j) = &job {
                        stop_live(j, &mut live_on, &mut sent, live_started, &events, &streaming, "controller closed");
                    }
                    return;
                }
            },
        };
        if let Some(cmd) = msg {
            match cmd {
                Cmd::Stop(ack) => {
                    if let Some(j) = &job {
                        stop_live(j, &mut live_on, &mut sent, live_started, &events, &streaming, "application closed");
                    }
                    streaming.store(false, Ordering::Relaxed);
                    let _ = ack.send(());
                    return;
                }
                Cmd::Set(new_job) => {
                    if job != new_job {
                        let same_stream = match (&job, &new_job) {
                            (Some(a), Some(b)) => {
                                a.path == b.path
                                    && a.anim == b.anim
                                    && (a.anim.is_synapsis() || (a.press.is_some() && b.press.is_some()))
                            }
                            _ => false,
                        };
                        if let Some(old) = &job {
                            if !same_stream {
                                let reason = if old.anim.is_synapsis() {
                                    "the animation or keyboard changed"
                                } else {
                                    "Color On Key Press turned off or the keyboard changed"
                                };
                                stop_live(old, &mut live_on, &mut sent, live_started, &events, &streaming, reason);
                            } else if job != new_job {
                                // Same stream: keep the phase running while colours or sliders change.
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
                                last_snap.clear();
                            }
                            Some(nj) => {
                                if job.is_none() || !same_stream {
                                    origin = Instant::now();
                                    t_base = 0.0;
                                    last_snap.clear();
                                    next_due = Instant::now();
                                }
                                job = Some(nj);
                                failed_once = false;
                                retry_at = None;
                            }
                        }
                    }
                }
                Cmd::Key => {}
            }
        }
        let Some(j) = &job else { continue };
        let now = Instant::now();

        // Color On Key Press: active highlights plus debug lines for key down / key up.
        let (active, snap) = match &j.press {
            Some(cfg) => {
                let (active, snap) = press.collect(now, cfg.fade_ms);
                for s in &snap {
                    let before = last_snap.iter().find(|p| p.live == s.live);
                    match before {
                        None => emit(&events, RdLiveEvent::Debug(format!(
                            "Color On Key Press: key {} down -> EVision live entry {} = RGB ({}, {}, {}) (key lit at 100%); it stays lit while held and fades over {} ms after key up.",
                            s.label, s.live, cfg.colour[0], cfg.colour[1], cfg.colour[2], cfg.fade_ms
                        ))),
                        Some(b) if b.held && !s.held => emit(&events, RdLiveEvent::Debug(format!(
                            "Color On Key Press: key {} up -> fading back to its painted colour over {} ms (now {:.0}%).",
                            s.label, cfg.fade_ms, s.intensity * 100.0
                        ))),
                        Some(b) if !b.held && s.held => emit(&events, RdLiveEvent::Debug(format!(
                            "Color On Key Press: key {} down again -> lit at 100%.",
                            s.label
                        ))),
                        _ => {}
                    }
                }
                for b in &last_snap {
                    if b.held && !snap.iter().any(|s| s.live == b.live) {
                        emit(&events, RdLiveEvent::Debug(format!(
                            "Color On Key Press: key {} up -> fading back to its painted colour over {} ms.",
                            b.label, cfg.fade_ms
                        )));
                    }
                }
                last_snap = snap;
                (active, last_snap.clone())
            }
            None => (Vec::new(), Vec::new()),
        };
        let _ = snap;
        let need_frames = j.anim.is_synapsis() || !active.is_empty();
        if !need_frames {
            if live_on {
                let reason = if j.anim.is_synapsis() {
                    "the animation or keyboard changed"
                } else {
                    "the highlighted keys finished fading"
                };
                stop_live(j, &mut live_on, &mut sent, live_started, &events, &streaming, reason);
            }
            continue;
        }
        if retry_at.map(|r| now < r).unwrap_or(false) || now < next_due {
            continue;
        }
        let t = t_base + origin.elapsed().as_secs_f32();
        let mut frame = rd_live_frame(&j.keys, &j.live_to_led, &j.led_pos, j.anim, j.speed, j.offset, t);
        if let Some(cfg) = &j.press {
            if !active.is_empty() {
                rd_press_overlay(&mut frame, &active, cfg.colour);
            }
        }
        match reddragon_write_live_frame(&j.path, &frame) {
            Ok(()) => {
                if !live_on {
                    live_on = true;
                    live_started = Instant::now();
                    streaming.store(true, Ordering::Relaxed);
                    if j.anim.is_synapsis() {
                        let extra = if j.press.is_some() { " Color On Key Press overlay is also on." } else { "" };
                        emit(&events, RdLiveEvent::Info(format!(
                            "RedDragon live animation started: {} drawn by Synapsis at 25 fps (EVision live colours 0x12, RAM only, 128 entries). The keyboard's stored mode 20 colours are not changed.{extra}",
                            j.anim.label()
                        )));
                    } else if let Some(cfg) = &j.press {
                        emit(&events, RdLiveEvent::Info(format!(
                            "RedDragon Color On Key Press started: pressed keys are lit by Synapsis at 25 fps (EVision live colours 0x12, RAM only, 128 entries) with RGB ({}, {}, {}), fading over {} ms after key up. The keyboard's stored mode 20 colours are not changed.",
                            cfg.colour[0], cfg.colour[1], cfg.colour[2], cfg.fade_ms
                        )));
                    }
                }
                sent += 1;
                frames.store(sent, Ordering::Relaxed);
                if failed_once {
                    failed_once = false;
                    emit(&events, RdLiveEvent::Info("RedDragon live animation resumed: the keyboard answers live colour frames again.".into()));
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
                    emit(&events, RdLiveEvent::Warn(format!(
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

    fn entry(scan: PressScan, live: u8, label: &'static str) -> PressScanEntry {
        PressScanEntry { scan, live, label }
    }

    #[test]
    fn controller_without_a_job_never_starts_a_worker() {
        let mut c = Controller::new();
        c.set_job(None);
        assert!(!c.is_streaming());
        assert_eq!(c.frames_sent(), 0);
        assert_eq!(c.lit_keys(), 0);
        assert!(c.poll_events().is_empty());
        c.shutdown();
        assert!(!c.is_streaming());
    }

    #[test]
    fn live_interval_is_25_fps() {
        assert_eq!(RD_LIVE_INTERVAL.as_millis(), 40);
    }

    #[test]
    fn press_state_lights_on_key_down_and_fades_after_key_up() {
        let press = PressState::new();
        press.configure(true, &[entry((0x20, false, false), 7, "D"), entry((0x1C, true, false), 9, "Keypad Enter")]);
        let t0 = Instant::now();
        press.note_key((0x20, false, false), true);
        assert_eq!(press.lit_keys(), 1, "key down lights the key");
        let (active, snap) = press.collect(t0, 1000);
        assert_eq!(active, vec![(7, 1.0)]);
        assert!(snap[0].held && snap[0].label == "D");
        // Auto-repeat key down while held does not restart or add anything.
        press.note_key((0x20, false, false), true);
        assert_eq!(press.lit_keys(), 1);
        // Unknown keys and keys not on the layout are ignored.
        press.note_key((0x99, false, false), true);
        assert_eq!(press.lit_keys(), 1);
        // Key up starts the fade.
        press.note_key((0x20, false, false), false);
        let (active, snap) = press.collect(t0 + Duration::from_millis(250), 1000);
        assert_eq!(active.len(), 1);
        assert!((active[0].1 - 0.75).abs() < 0.01, "25% faded: {:?}", active);
        assert!(!snap[0].held);
        // After the fade time the key is removed and no highlight remains.
        let (active, snap) = press.collect(t0 + Duration::from_millis(1001), 1000);
        assert!(active.is_empty());
        assert!(snap.is_empty());
        assert_eq!(press.lit_keys(), 0);
        // Extended scan codes are distinct: E0 1C is Keypad Enter, 1C is Enter.
        press.note_key((0x1C, true, false), true);
        let (active, _) = press.collect(t0, 500);
        assert_eq!(active, vec![(9, 1.0)]);
    }

    #[test]
    fn press_state_ignores_events_when_off_and_clears_on_off() {
        let press = PressState::new();
        press.configure(true, &[entry((0x20, false, false), 7, "D")]);
        press.note_key((0x20, false, false), true);
        assert_eq!(press.lit_keys(), 1);
        // Turning the switch off clears lit keys.
        press.configure(false, &[]);
        assert_eq!(press.lit_keys(), 0);
        press.note_key((0x20, false, false), true);
        assert_eq!(press.lit_keys(), 0, "no events are recorded while Color On Key Press is off");
    }
}
