//! Round 21: internal panic guard for daily use.
//!
//! A panic in a background helper (clip engine reader, tray, hotplug watch, loopback
//! capture, live macro) or inside one of the guarded update steps (clip engine tick,
//! Chroma Connect bridge, HID stream and hotplug refresh) must not take the window
//! down. The panic hook writes one `Internal panic ...` line to `synapsis.log`; the
//! guards catch the unwind, return a safe fallback and queue a short recovery notice
//! that the next UI frame logs and shows as an error toast. The app keeps running.
//!
//! Check hook (not a feature): `SYNAPSIS_PANIC_HOOK=clip|bridge|hid|hid-thread` makes
//! the matching guarded step panic once, so recovery can be proven without a real bug.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static LOG_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static PENDING: OnceLock<Mutex<Vec<Recovery>>> = OnceLock::new();
static HOOK_FIRED: AtomicBool = AtomicBool::new(false);

/// One recovered internal error, shown as a short notice on the next UI frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub area: String,
    pub message: String,
}

fn pending() -> &'static Mutex<Vec<Recovery>> {
    PENDING.get_or_init(|| Mutex::new(Vec::new()))
}

/// Append a line to `synapsis.log` without going through the driver engine (safe to call
/// from any thread, including inside the panic hook). The file is written only when the
/// Debug log switch is on (a path is installed); with the switch off nothing is created.
fn log_line(tag: &str, text: &str) {
    let Some(slot) = LOG_PATH.get() else { return };
    let path = match slot.lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    };
    let Some(path) = path else { return };
    let ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let line = format!("[{:02}:{:02}.{:03}] {} {}", ms / 60_000, (ms / 1000) % 60, ms % 1000, tag, text);
    crate::driver::append_rotated_log_line_with_cap(&path, &line, crate::driver::LOG_FILE_CAP_BYTES);
}

/// Append one background-worker line (tag INFO, WARN or DBG) to the debug log file at the
/// moment it happens, with the same timestamp format and size cap as the driver engine. Safe
/// to call from any worker thread. Does nothing when the Debug log switch is off (no path is
/// installed): no file is created or appended.
pub fn worker_log(tag: &str, text: &str) {
    log_line(tag, text);
}

/// Switch the log file used by the panic hook and the guards at runtime. `None` (Debug log
/// off) stops all file writes: no panic or recovery line creates synapsis.log.
pub fn set_log_file(log_path: Option<PathBuf>) {
    let slot = LOG_PATH.get_or_init(|| Mutex::new(None));
    match slot.lock() {
        Ok(mut g) => *g = log_path,
        Err(p) => *p.into_inner() = log_path,
    }
}

/// Install the process-wide panic hook and the log file used by the guards. Call once
/// before the GUI starts. `log_path` is `Some` only when the Debug log switch is on; with
/// `None` the hook prints to stderr and writes no file. The hook logs every panic (thread
/// name, place and message); the guards below then decide whether the app can continue.
pub fn install_hook(log_path: Option<PathBuf>) {
    let _ = START.set(Instant::now());
    set_log_file(log_path);
    panic::set_hook(Box::new(|info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown place".into());
        let msg = payload_message(info.payload());
        let line = format!("Internal panic on thread '{thread}' at {place}: {msg}");
        log_line("WARN", &line);
        // stderr goes to synapsis.log when Debug log is on (GUI launch) or to the terminal for checks.
        eprintln!("Synapsis: {line}");
    }));
}

fn payload_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

/// Shorten a panic message for the on-screen notice (one line, at most 140 characters).
pub fn short(message: &str) -> String {
    let one_line: String = message.chars().take(140).collect::<String>().replace(['\n', '\r'], " ");
    if message.chars().count() > 140 {
        format!("{one_line}...")
    } else {
        one_line
    }
}

/// Run `f`; if it panics, catch the unwind, log the recovery line and return the message.
pub fn guard<T>(area: &str, f: impl FnOnce() -> T) -> Result<T, String> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => Ok(v),
        Err(payload) => {
            let msg = payload_message(payload.as_ref());
            log_line("WARN", &format!("Recovered from an internal error in the {area}: {msg}. The app keeps running."));
            Err(msg)
        }
    }
}

/// Queue a recovery notice for the next UI frame (used by background threads).
pub fn push_recovery(area: &str, message: &str) {
    let rec = Recovery { area: area.to_string(), message: message.to_string() };
    match pending().lock() {
        Ok(mut g) => g.push(rec),
        Err(p) => p.into_inner().push(rec),
    }
}

/// Guard a background thread body: catch panics, queue a recovery notice and return
/// `fallback` so the thread can finish cleanly.
pub fn guard_background<T>(area: &str, fallback: T, f: impl FnOnce() -> T) -> T {
    match guard(area, f) {
        Ok(v) => v,
        Err(msg) => {
            push_recovery(area, &msg);
            fallback
        }
    }
}

/// Recovery notices queued since the last call (UI drains these each frame).
pub fn take_recoveries() -> Vec<Recovery> {
    match pending().lock() {
        Ok(mut g) => std::mem::take(&mut *g),
        Err(p) => std::mem::take(&mut *p.into_inner()),
    }
}

/// Check hook only: when `SYNAPSIS_PANIC_HOOK` equals `area`, panic once per process.
pub fn maybe_panic(area: &str) {
    static HOOK: OnceLock<Option<String>> = OnceLock::new();
    let hook = HOOK.get_or_init(|| std::env::var("SYNAPSIS_PANIC_HOOK").ok().map(|s| s.trim().to_ascii_lowercase()));
    if hook.as_deref() == Some(area) && !HOOK_FIRED.swap(true, Ordering::SeqCst) {
        panic!("check hook: injected panic in {area} (SYNAPSIS_PANIC_HOOK)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_catches_panic_and_returns_message() {
        let res = guard("unit test area", || -> u32 { panic!("boom from unit test") });
        assert_eq!(res, Err("boom from unit test".to_string()));
        // The guard must not poison later calls.
        assert_eq!(guard("unit test area", || 5), Ok(5));
    }

    #[test]
    fn background_guard_queues_recovery_notice() {
        let _ = take_recoveries();
        let v = guard_background("unit test thread", 7u32, || -> u32 { panic!("thread boom") });
        assert_eq!(v, 7);
        let recs = take_recoveries();
        assert!(recs.iter().any(|r| r.area == "unit test thread" && r.message == "thread boom"), "{recs:?}");
    }

    #[test]
    fn maybe_panic_does_nothing_without_matching_hook() {
        maybe_panic("no-such-hook-area-in-unit-test");
        assert!(short(&"x".repeat(200)).ends_with("..."));
        assert!(short("plain").eq("plain"));
    }
}
