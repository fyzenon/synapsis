//! Synapsis Color On Click for Logitech 0x8070 lighting zones (G502 HERO).
//!
//! Firmware check on the real G502 HERO (HID++ 2.0, feature COLOR_LED_EFFECTS 0x8070 index 2,
//! ping protocol 0x04): two zones (1 = DPI indicator, 2 = logo), each listing four effects
//! 0x0000 Off, 0x0001 Solid, 0x000A Breathing and 0x0003 Cycle; RGB_EFFECTS 0x8071 is not
//! present. There is no click-triggered effect, no per-click reactive mode and the mouse sends
//! no click reports over HID++. So Synapsis reads mouse button down and up with Windows raw
//! input (read-only, never blocks or injects), sets each zone with a Solid effect to the
//! click colour in live RAM (setZoneEffect, persistence 0), fades the colour back to the stored
//! zone lighting, and restores the stored zone effect with read-back. No onboard profile is
//! written by the click effect.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::core::lighting::rd_press_colour;
use crate::core::model::{MouseZoneEffect, MouseZoneLighting, Rgb};
use crate::driver::brands::{
    logitech_get_zone_raw, logitech_set_zone_raw, LogitechLightingZone,
};

/// Interval between fade frames: 25 writes per second.
pub const MOUSE_CLICK_INTERVAL: Duration = Duration::from_millis(40);
/// Bound of the worker event ring.
const MAX_EVENTS: usize = 512;

/// One mouse lighting zone driven by Color On Click.
#[derive(Clone, Debug, PartialEq)]
pub struct ClickZone {
    pub zone_index: u8,
    /// Effect-list index of the Solid (0x0001) effect on this zone.
    pub solid_idx: u8,
    /// Effect-list index of the stored base effect (Off, Solid, Breathing or Cycle).
    pub base_idx: u8,
    /// Stored zone lighting restored after the fade.
    pub base: MouseZoneLighting,
}

/// Everything the click worker needs.
#[derive(Clone, Debug, PartialEq)]
pub struct ClickJob {
    pub path: String,
    pub device_index: u8,
    pub feature_index: u8,
    pub zones: Vec<ClickZone>,
    pub colour: Rgb,
    pub fade_ms: u32,
}

/// Log line from the click worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClickEvent {
    Info(String),
    Warn(String),
    /// Debug-file-only detail (click down/up and fade frames); not added to the window log ring.
    Debug(String),
}

/// Build the Color On Click zones for a Logitech mouse from its probed 0x8070 zones and the
/// saved zone lighting. A zone is included only when the firmware lists the Solid effect and
/// the stored base effect is available on that zone. Empty means Color On Click is not offered
/// (the UI shows a note instead of a dead control).
pub fn click_zones(probed: &[LogitechLightingZone], saved: &[MouseZoneLighting]) -> Vec<ClickZone> {
    let mut out = Vec::new();
    for z in probed {
        let Some(solid_pos) = z.effects.iter().position(|id| *id == MouseZoneEffect::Static.id()) else { continue };
        let base = saved.get(z.index as usize).cloned().unwrap_or_else(|| z.current.clone().unwrap_or_default());
        let Some(base_pos) = z.effects.iter().position(|id| *id == base.effect.id()) else { continue };
        out.push(ClickZone { zone_index: z.index, solid_idx: solid_pos as u8, base_idx: base_pos as u8, base });
    }
    out
}

fn button_name(button: u8) -> &'static str {
    match button {
        0 => "left",
        1 => "right",
        2 => "middle",
        3 => "back",
        4 => "forward",
        _ => "other",
    }
}

type Events = Arc<Mutex<VecDeque<ClickEvent>>>;

fn emit(events: &Events, ev: ClickEvent) {
    // Write the line to the debug log file at once from this worker thread, so the file is
    // complete even while the window is hidden in the tray and no UI frame runs. With Debug
    // log off, worker_log does nothing. The event ring feeds the window log and status when
    // the UI next drains it; the line is not written to the file a second time.
    match &ev {
        ClickEvent::Info(m) => crate::crash::worker_log("INFO", m),
        ClickEvent::Warn(m) => crate::crash::worker_log("WARN", m),
        ClickEvent::Debug(m) => crate::crash::worker_log("DBG", m),
    }
    if let Ok(mut g) = events.lock() {
        g.push_back(ev);
        while g.len() > MAX_EVENTS {
            g.pop_front();
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ButtonEvent {
    button: u8,
    down: bool,
    at: Instant,
}

/// Shared button state between the raw input thread and the click worker.
pub struct ClickState {
    enabled: AtomicBool,
    queue: Mutex<VecDeque<ButtonEvent>>,
    waker: Mutex<Option<mpsc::Sender<Cmd>>>,
}

impl ClickState {
    fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            queue: Mutex::new(VecDeque::new()),
            waker: Mutex::new(None),
        }
    }

    fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
        if !on {
            if let Ok(mut q) = self.queue.lock() {
                q.clear();
            }
        }
    }

    fn set_waker(&self, tx: mpsc::Sender<Cmd>) {
        if let Ok(mut g) = self.waker.lock() {
            *g = Some(tx);
        }
    }

    /// Record one mouse button event from raw input (read-only listener). Only button down
    /// and up matter; movement is ignored. Events are ignored while Color On Click is off.
    pub fn note_button(&self, button: u8, down: bool) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        {
            let mut q = match self.queue.lock() {
                Ok(q) => q,
                Err(p) => p.into_inner(),
            };
            q.push_back(ButtonEvent { button, down, at: Instant::now() });
            while q.len() > 64 {
                q.pop_front();
            }
        }
        let tx = self.waker.lock().ok().and_then(|g| g.clone());
        if let Some(tx) = tx {
            let _ = tx.send(Cmd::Click);
        }
    }

    fn take_events(&self) -> Vec<ButtonEvent> {
        let mut q = match self.queue.lock() {
            Ok(q) => q,
            Err(p) => p.into_inner(),
        };
        q.drain(..).collect()
    }
}

enum Cmd {
    Set(Option<ClickJob>),
    Click,
    Stop(mpsc::Sender<()>),
}

/// Owner of the Color On Click worker. The app sets the desired job when the switch, colour,
/// fade time or stored zone lighting changes; the worker thread exists only while a job is set.
pub struct Controller {
    tx: Option<mpsc::Sender<Cmd>>,
    events: Events,
    current: Option<ClickJob>,
    frames: Arc<AtomicU64>,
    active: Arc<AtomicBool>,
    clicks: Arc<AtomicU64>,
    state: Arc<ClickState>,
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
            active: Arc::new(AtomicBool::new(false)),
            clicks: Arc::new(AtomicU64::new(0)),
            state: Arc::new(ClickState::new()),
            worker: None,
        }
    }

    /// Shared button state for the raw input listener.
    pub fn click_handle(&self) -> Arc<ClickState> {
        self.state.clone()
    }

    /// Ask for this click effect (Some) or none (None). With None the worker restores the
    /// stored zone lighting, sends its last lines and stops its thread.
    pub fn set_job(&mut self, job: Option<ClickJob>) {
        // A job is only "already set" when its worker is still alive. If the worker thread
        // stopped (for example after an internal error), the same job restarts a fresh worker
        // instead of returning early and sticking.
        if job == self.current && (job.is_none() || self.worker_alive()) {
            return;
        }
        if job.is_none() {
            self.state.set_enabled(false);
            self.stop_worker();
            self.current = None;
            return;
        }
        if self.tx.is_none() || !self.worker_alive() {
            self.stop_worker();
            self.start_worker();
        }
        self.state.set_enabled(true);
        let send_failed = match &self.tx {
            Some(tx) => tx.send(Cmd::Set(job.clone())).is_err(),
            None => true,
        };
        if send_failed {
            // The worker channel closed. Drop the dead worker and clear `current` so the next
            // call starts a fresh worker instead of returning early as if this job were live.
            self.stop_worker();
            self.current = None;
            emit(&self.events, ClickEvent::Warn(
                "Color On Click: the worker stopped; Synapsis restarts it on the next update. The mouse keeps its stored lighting.".into(),
            ));
            return;
        }
        self.current = job;
    }

    /// True when the Color On Click worker thread is running and its channel is open.
    pub fn worker_alive(&self) -> bool {
        self.tx.is_some() && self.worker.as_ref().map(|h| !h.is_finished()).unwrap_or(false)
    }

    fn start_worker(&mut self) {
        let (tx, rx) = mpsc::channel();
        let events = self.events.clone();
        let frames = self.frames.clone();
        let active = self.active.clone();
        let clicks = self.clicks.clone();
        let state = self.state.clone();
        self.state.set_waker(tx.clone());
        let events_panic = events.clone();
        let active_panic = active.clone();
        let spawned = std::thread::Builder::new().name("synapsis-mouse-click".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                worker(rx, events, frames, active, clicks, state)
            }));
            if result.is_err() {
                active_panic.store(false, Ordering::Relaxed);
                if let Ok(mut g) = events_panic.lock() {
                    g.push_back(ClickEvent::Warn(
                        "Color On Click worker stopped after an internal error; Synapsis restarts it. The mouse keeps its stored lighting.".into(),
                    ));
                }
            }
        });
        match spawned {
            Ok(handle) => {
                self.tx = Some(tx);
                self.worker = Some(handle);
            }
            Err(e) => {
                emit(&self.events, ClickEvent::Warn(format!(
                    "Color On Click could not start its worker thread: {e}. The mouse keeps its stored lighting."
                )));
            }
        }
    }

    fn stop_worker(&mut self) {
        if let Some(tx) = self.tx.take() {
            let (ack_tx, ack_rx) = mpsc::channel();
            if tx.send(Cmd::Stop(ack_tx)).is_ok() {
                let _ = ack_rx.recv_timeout(Duration::from_millis(1500));
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.active.store(false, Ordering::Relaxed);
    }

    /// True while a fade is writing colours to the mouse zones.
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    /// Fade frames written since start (every frame writes all driven zones).
    pub fn frames_sent(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Clicks lit since the switch was turned on.
    pub fn clicks(&self) -> u64 {
        self.clicks.load(Ordering::Relaxed)
    }

    /// Take the log lines the worker produced since the last call.
    pub fn poll_events(&mut self) -> Vec<ClickEvent> {
        let mut g = match self.events.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.drain(..).collect()
    }

    pub fn shutdown(&mut self) {
        self.set_job(None);
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Restore every driven zone to its stored lighting (live RAM) and read it back.
fn restore_zones(job: &ClickJob, events: &Events) -> bool {
    let mut all_ok = true;
    for z in &job.zones {
        if let Err(e) = logitech_set_zone_raw(&job.path, job.device_index, job.feature_index, z.zone_index, z.base_idx, &z.base) {
            all_ok = false;
            emit(events, ClickEvent::Warn(format!("Color On Click: zone {} restore failed: {e}", z.zone_index)));
            continue;
        }
        match logitech_get_zone_raw(&job.path, job.device_index, job.feature_index, z.zone_index) {
            Ok(back) if back[0] == z.zone_index && back[1] == z.base_idx => {
                let detail = if z.base.effect == MouseZoneEffect::Static {
                    if back[2..5] == z.base.color[..] {
                        format!("colour RGB ({}, {}, {}) read back", z.base.color[0], z.base.color[1], z.base.color[2])
                    } else {
                        format!("colour reported RGB ({}, {}, {})", back[2], back[3], back[4])
                    }
                } else {
                    format!("{} read back", z.base.effect.label())
                };
                emit(events, ClickEvent::Debug(format!(
                    "Color On Click: zone {} restored to {} ({detail}, read-back ok).",
                    z.zone_index,
                    z.base.effect.label()
                )));
            }
            Ok(back) => {
                all_ok = false;
                emit(events, ClickEvent::Warn(format!(
                    "Color On Click: zone {} restore read-back mismatch (effect index {}, wanted {}).",
                    z.zone_index, back[1], z.base_idx
                )));
            }
            Err(e) => {
                all_ok = false;
                emit(events, ClickEvent::Warn(format!("Color On Click: zone {} restore read-back failed: {e}", z.zone_index)));
            }
        }
    }
    all_ok
}

fn worker(
    rx: mpsc::Receiver<Cmd>,
    events: Events,
    frames: Arc<AtomicU64>,
    active: Arc<AtomicBool>,
    clicks: Arc<AtomicU64>,
    state: Arc<ClickState>,
) {
    let mut job: Option<ClickJob> = None;
    let mut fade_start: Option<Instant> = None;
    let mut modified = false;
    let mut click_frames: u64 = 0;
    let mut last_step: i32 = -1;
    let mut next_due = Instant::now();
    loop {
        let now = Instant::now();
        let wait = if fade_start.is_some() {
            Some(next_due.saturating_duration_since(now).max(Duration::from_millis(1)))
        } else {
            None
        };
        let msg = match wait {
            None => match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => {
                    if modified {
                        if let Some(j) = &job {
                            restore_zones(j, &events);
                        }
                    }
                    active.store(false, Ordering::Relaxed);
                    return;
                }
            },
            Some(d) => match rx.recv_timeout(d) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    if modified {
                        if let Some(j) = &job {
                            restore_zones(j, &events);
                        }
                    }
                    active.store(false, Ordering::Relaxed);
                    return;
                }
            },
        };
        if let Some(cmd) = msg {
            match cmd {
                Cmd::Stop(ack) => {
                    if modified {
                        if let Some(j) = &job {
                            restore_zones(j, &events);
                        }
                    }
                    active.store(false, Ordering::Relaxed);
                    let _ = ack.send(());
                    return;
                }
                Cmd::Set(new_job) => {
                    if job != new_job {
                        if modified {
                            if let Some(old) = &job {
                                restore_zones(old, &events);
                            }
                            modified = false;
                        }
                        fade_start = None;
                        last_step = -1;
                        active.store(false, Ordering::Relaxed);
                        next_due = Instant::now();
                        job = new_job;
                    }
                }
                Cmd::Click => {}
            }
        }
        // Raw input button events: a button down starts (or restarts) the highlight fade.
        for ev in state.take_events() {
            let name = button_name(ev.button);
            if ev.down {
                match &job {
                    Some(j) if !j.zones.is_empty() => {
                        emit(&events, ClickEvent::Debug(format!(
                            "Color On Click: mouse {name} button down -> Synapsis lights {} mouse zone(s) with RGB ({}, {}, {}) and fades back over {} ms (HID++ 0x8070, live RAM).",
                            j.zones.len(), j.colour[0], j.colour[1], j.colour[2], j.fade_ms
                        )));
                        fade_start = Some(ev.at);
                        click_frames = 0;
                        last_step = -1;
                        next_due = Instant::now();
                        clicks.fetch_add(1, Ordering::Relaxed);
                    }
                    _ => emit(&events, ClickEvent::Debug(format!("Color On Click: mouse {name} button down ignored (Color On Click has no target)."))),
                }
            } else {
                emit(&events, ClickEvent::Debug(format!("Color On Click: mouse {name} button up.")));
            }
        }
        let Some(j) = &job else {
            fade_start = None;
            active.store(false, Ordering::Relaxed);
            continue;
        };
        let Some(start) = fade_start else { continue };
        let now = Instant::now();
        if now < next_due {
            continue;
        }
        let fade_ms = j.fade_ms.clamp(100, 5000) as f32;
        let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        if elapsed_ms >= fade_ms {
            let ok = restore_zones(j, &events);
            emit(&events, ClickEvent::Debug(format!(
                "Color On Click: fade finished after {click_frames} frames in {:.2} s; stored zone lighting restored ({}).",
                elapsed_ms / 1000.0,
                if ok { "read-back ok" } else { "read-back reported a problem" }
            )));
            fade_start = None;
            modified = false;
            active.store(false, Ordering::Relaxed);
            continue;
        }
        let intensity = 1.0 - elapsed_ms / fade_ms;
        let mut wrote_all = true;
        let mut first_colour: Option<Rgb> = None;
        for z in &j.zones {
            let base_display: Rgb = if z.base.effect == MouseZoneEffect::Off { [0, 0, 0] } else { z.base.color };
            let c = rd_press_colour(base_display, j.colour, intensity);
            if first_colour.is_none() {
                first_colour = Some(c);
            }
            let l = MouseZoneLighting { effect: MouseZoneEffect::Static, color: c, ..z.base.clone() };
            if let Err(e) = logitech_set_zone_raw(&j.path, j.device_index, j.feature_index, z.zone_index, z.solid_idx, &l) {
                wrote_all = false;
                emit(&events, ClickEvent::Warn(format!("Color On Click paused: zone {} write failed: {e}", z.zone_index)));
            }
        }
        if wrote_all {
            modified = true;
            active.store(true, Ordering::Relaxed);
            click_frames += 1;
            frames.fetch_add(1, Ordering::Relaxed);
            // One debug line per quarter of the fade shows the colour actually written.
            let step = (intensity * 4.0).floor() as i32;
            if step != last_step {
                last_step = step;
                if let Some(c) = first_colour {
                    let z0 = j.zones.first().map(|z| z.zone_index).unwrap_or(0);
                    emit(&events, ClickEvent::Debug(format!(
                        "Color On Click: frame {click_frames} -> zone {z0} solid RGB ({}, {}, {}) at {:.0}% (fade step {step}/4).",
                        c[0], c[1], c[2], intensity * 100.0
                    )));
                }
            }
        }
        let after = Instant::now();
        next_due = if next_due + MOUSE_CLICK_INTERVAL > after { next_due + MOUSE_CLICK_INTERVAL } else { after + MOUSE_CLICK_INTERVAL };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probed_zone(index: u8, effects: &[u16]) -> LogitechLightingZone {
        LogitechLightingZone {
            index,
            location: index as u16 + 1,
            effects: effects.to_vec(),
            current: Some(MouseZoneLighting { effect: MouseZoneEffect::Static, color: [1, 2, 3], ..Default::default() }),
        }
    }

    #[test]
    fn click_zones_follow_firmware_effects_and_saved_base() {
        let effects = [0x0000, 0x0001, 0x000A, 0x0003];
        let probed = vec![probed_zone(0, &effects), probed_zone(1, &effects)];
        let saved = vec![
            MouseZoneLighting { effect: MouseZoneEffect::Static, color: [68, 240, 138], ..Default::default() },
            MouseZoneLighting { effect: MouseZoneEffect::Breathing, color: [10, 20, 30], period_ms: 4000, intensity: 80 },
        ];
        let zones = click_zones(&probed, &saved);
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].solid_idx, 1, "Solid is effect index 1 in the probed list");
        assert_eq!(zones[0].base_idx, 1);
        assert_eq!(zones[0].base.color, [68, 240, 138]);
        assert_eq!(zones[1].base_idx, 2, "Breathing is effect index 2");
        assert_eq!(zones[1].base.effect, MouseZoneEffect::Breathing);
        // A zone without a Solid effect is skipped (no dead control).
        let no_solid = vec![probed_zone(0, &[0x0000, 0x000A])];
        assert!(click_zones(&no_solid, &saved).is_empty());
        // A saved base effect the firmware does not list falls back to no base entry (skipped).
        let bad_saved = vec![MouseZoneLighting { effect: MouseZoneEffect::Cycle, ..Default::default() }];
        let probe_no_cycle = vec![probed_zone(0, &[0x0000, 0x0001])];
        assert!(click_zones(&probe_no_cycle, &bad_saved).is_empty());
    }

    #[test]
    fn controller_without_a_job_never_starts_a_worker() {
        let mut c = Controller::new();
        c.set_job(None);
        assert!(!c.is_active());
        assert_eq!(c.frames_sent(), 0);
        assert_eq!(c.clicks(), 0);
        c.state.note_button(0, true);
        assert!(c.state.take_events().is_empty(), "events are ignored while Color On Click is off");
        c.shutdown();
    }

    #[test]
    fn interval_is_25_writes_per_second() {
        assert_eq!(MOUSE_CLICK_INTERVAL.as_millis(), 40);
    }
}
