//! Driver layer: safety guard, command engine, simulated transport and guarded live HID.

pub mod protocol;
pub mod openrazer_facts;
pub mod audio_endpoints;
pub mod thx;
pub mod chroma_bridge;
pub mod brands;
pub mod mouse_click;
pub mod raw_input;
pub mod rd_live;

#[cfg(windows)]
#[path = "platform_windows.rs"]
pub mod platform;
#[cfg(target_os = "linux")]
#[path = "platform_linux.rs"]
pub mod platform;
#[cfg(all(not(windows), not(target_os = "linux")))]
#[path = "platform_stub.rs"]
pub mod platform;

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use platform::{HidInterface, ProcessInfo};
pub use protocol::*;

use crate::core::lighting::quick_frame;
use crate::core::macro_engine::{parse_keystroke, MacroButton, MacroDef, MacroEventKind};
use crate::core::model::*;
use crate::core::state::{game_process_names, AppData};

pub const MAX_LOG_ENTRIES: usize = 400;
/// Size cap for `synapsis.log`, its one rotated file `synapsis.log.1`, and the per-frame stream
/// log `synapsis-frames.log` / `.1`: 2 MiB each.
pub const LOG_FILE_CAP_BYTES: u64 = 2 * 1024 * 1024;
/// During a live stream the main log gets a compact summary line at this interval; full
/// per-frame hex lines go to `synapsis-frames.log` so they cannot rotate errors out of the main log.
pub const STREAM_SUMMARY_INTERVAL: Duration = Duration::from_secs(5);
const STREAM_FRAME_LOG_PREFIX: &str = "Kraken stream frame #";
/// Round 22: visualizer per-frame TX/RX lines also go to `synapsis-frames.log`,
/// so a 25 fps visualizer no longer rewrites the main `synapsis.log` 50 times/s.
const VISUALIZER_FRAME_LOG_PREFIX: &str = "Visualizer frame";

/// `<name>.1` next to the log file: the single rotated backup kept for a capped log.
fn rotated_log_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".1");
    path.with_file_name(name)
}

/// Sibling file for per-frame stream hex lines: `synapsis.log` -> `synapsis-frames.log`.
fn frames_log_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("synapsis");
    path.with_file_name(format!("{stem}-frames.log"))
}

pub(crate) fn append_rotated_log_line_with_cap(path: &Path, line: &str, cap: u64) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let current = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let line_bytes = line.len() as u64 + 1;
    if current > 0 && current + line_bytes > cap {
        let backup = rotated_log_path(path);
        let _ = std::fs::remove_file(&backup);
        // Copy the bytes to .1 and truncate the current file in place. Keeping the same current
        // file means the long-lived stdout/stderr handle from console.rs still writes into the
        // capped main log after rotation, not into the backup. If the copy fails, try a rename,
        // then truncate, so the file can never grow without limit.
        let copied = match (
            std::fs::File::open(path),
            OpenOptions::new().create(true).write(true).truncate(true).open(&backup),
        ) {
            (Ok(mut src), Ok(mut dst)) => std::io::copy(&mut src, &mut dst).is_ok(),
            _ => false,
        };
        if copied {
            if let Ok(file) = OpenOptions::new().write(true).open(path) {
                let _ = file.set_len(0);
            }
        } else if std::fs::rename(path, &backup).is_err() {
            if let Ok(file) = OpenOptions::new().write(true).open(path) {
                let _ = file.set_len(0);
            }
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Check hook (not a feature): `SYNAPSIS_STREAM_FAIL_FRAME=<n>` makes the next write of stream
/// frame #n fail once with a transport error, so live recovery can be proved without unplugging
/// hardware. The value is consumed after it fires, so the next push works normally.
fn stream_fail_hook(label: &str) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    static HOOK: OnceLock<Mutex<Option<u64>>> = OnceLock::new();
    let hook = HOOK.get_or_init(|| {
        let frame = std::env::var("SYNAPSIS_STREAM_FAIL_FRAME")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok());
        Mutex::new(frame)
    });
    let mut guard = hook.lock().ok()?;
    let frame = (*guard)?;
    if label.starts_with(&format!("{STREAM_FRAME_LOG_PREFIX}{frame} ")) {
        *guard = None;
        return Some(format!(
            "Check hook SYNAPSIS_STREAM_FAIL_FRAME forced a send error on frame #{frame}"
        ));
    }
    None
}
pub const SYNAPSE_PROCESS_NAMES: [&str; 5] = [
    "razerappengine.exe",
    "razer synapse.exe",
    "razersynapse.exe",
    "razer central.exe",
    "razerservice.exe",
];

/// Shell and Synapsis processes that can own a fullscreen window but are not games.
pub const FULLSCREEN_IGNORED_PROCESSES: [&str; 10] = [
    "explorer.exe",
    "synapsis.exe",
    "dwm.exe",
    "shellhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "lockapp.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
];

pub fn is_ignored_fullscreen_process(name: &str) -> bool {
    FULLSCREEN_IGNORED_PROCESSES.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Collect running games from a process-name list. Enabled linked games and known Call of Duty
/// executables count by name. A foreground fullscreen process (when given and not a shell or
/// Synapsis process) is added to `fullscreen_latch` and counts as a running game until its
/// process leaves the list, so alt-tabbing to Synapsis does not clear the block while the game
/// keeps running. Shared by `apply_detection` and the live macro guard.
pub fn running_game_processes(
    names: &[String],
    foreground_fullscreen: Option<&str>,
    fullscreen_latch: &mut Vec<String>,
    data: &AppData,
) -> Vec<String> {
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    fullscreen_latch.retain(|g| lower.iter().any(|p| p == g));
    if let Some(fg) = foreground_fullscreen {
        let fg = fg.to_ascii_lowercase();
        if !fg.is_empty()
            && !is_ignored_fullscreen_process(&fg)
            && !fullscreen_latch.iter().any(|g| g == &fg)
        {
            fullscreen_latch.push(fg);
        }
    }
    let game_names = game_process_names(&data.linked_games);
    let mut games: Vec<String> = lower
        .iter()
        .filter(|p| game_names.iter().any(|g| p.eq_ignore_ascii_case(g)))
        .cloned()
        .collect();
    for fg in fullscreen_latch.iter() {
        if !games.iter().any(|g| g == fg) {
            games.push(fg.clone());
        }
    }
    games
}

// ---------------------------------------------------------------------------
// Safety guard
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockReason {
    SimulationOnly,
    NotArmed,
    TransportUnavailable,
    SynapseRunning,
    GameRunning(String),
    AudioGuard,
    MissingInterface,
}

impl BlockReason {
    pub fn label(&self) -> String {
        match self {
            Self::SimulationOnly => "Live HID writes are off.".into(),
            Self::NotArmed => "Live HID writes are off.".into(),
            Self::TransportUnavailable => "Live HID transport is available on Windows only.".into(),
            Self::SynapseRunning => "Razer Synapse is running.".into(),
            Self::GameRunning(p) => format!("A game process is running ({p}) and Pause writes in games is ON."),
            Self::AudioGuard => "Audio Guard is ON. Synapsis does not write to audio devices while it is enabled.".into(),
            Self::MissingInterface => "No live HID interface is selected for this device.".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Tx,
    Rx,
    Ok,
    Warn,
    Error,
}

impl LogLevel {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Error => "ERR",
        }
    }
    pub fn color(&self) -> [u8; 3] {
        match self {
            Self::Info => [148, 163, 184],
            Self::Tx => [45, 212, 239],
            Self::Rx => [162, 104, 255],
            Self::Ok => [116, 240, 150],
            Self::Warn => [255, 196, 80],
            Self::Error => [255, 104, 112],
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub seq: u64,
    pub elapsed: String,
    pub level: LogLevel,
    pub text: String,
    pub hex: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineMode {
    Simulated,
    LiveArmed,
}

#[derive(Clone, Debug)]
pub struct SafetyState {
    pub sim_mode: bool,
    pub armed: bool,
    pub synapse_seen: Vec<String>,
    pub game_seen: Vec<String>,
    /// Fullscreen processes seen in the foreground. Kept while the process keeps running.
    pub fullscreen_seen: Vec<String>,
    pub processes_scanned: bool,
}

impl Default for SafetyState {
    fn default() -> Self {
        // Live mode is the normal operating mode. Arm/disarm exists for simulations and tests.
        Self {
            sim_mode: false,
            armed: true,
            synapse_seen: Vec::new(),
            game_seen: Vec::new(),
            fullscreen_seen: Vec::new(),
            processes_scanned: false,
        }
    }
}

impl SafetyState {
    pub fn mode(&self) -> EngineMode {
        if self.sim_mode || !self.armed {
            EngineMode::Simulated
        } else {
            EngineMode::LiveArmed
        }
    }

    /// Enter live mode: hardware writes go to detected Razer devices.
    pub fn arm(&mut self) -> Result<(), String> {
        if !platform::live_transport_supported() {
            return Err("Live HID transport is not available on this platform.".into());
        }
        self.armed = true;
        self.sim_mode = false;
        Ok(())
    }

    /// Turn on the simulator (unit tests and --self-check only; there is no UI path to it).
    pub fn disarm(&mut self) {
        self.armed = false;
        self.sim_mode = true;
    }
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub firmware: (u8, u8, u8, u8),
    pub serial: String,
    pub device_mode: u8,
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

pub struct DriverEngine {
    pub safety: SafetyState,
    pub logs: VecDeque<LogEntry>,
    pub tx_override: TransactionPolicy,
    pub interfaces: Vec<HidInterface>,
    /// Lower-case process names from the last scan.
    pub processes: Vec<String>,
    pub pid_of_synapse: Vec<String>,
    pub pid_of_games: Vec<String>,
    macro_cancel: Arc<AtomicBool>,
    macro_running: Arc<AtomicBool>,
    /// First error from the live macro worker thread, shown once by the app and then cleared.
    macro_error: Arc<std::sync::Mutex<Option<String>>>,
    started: Instant,
    seq: u64,
    kraken_seq: u8,
    /// One held HID handle for wired Kraken 64-byte lighting. The wired 0x056B drops host
    /// lighting control when its handle closes, so the handle stays open for the session.
    kraken_session: Option<platform::KrakenSession>,
    /// Device path whose wired lighting session already ran the start-up sequence
    /// (connect 0x02, Force Chroma 0xE8, brightness 0xC1).
    kraken_lighting_armed: Option<String>,
    /// Colour frame + static-effect pair to repeat after the takeover animation.
    kraken_lighting_retry: Option<KrakenLightingRetry>,
    /// Active animated-effect frame stream on the held wired Kraken session.
    kraken_stream: Option<KrakenStream>,
    /// Optional append-only log file in the app data folder.
    log_file: Option<PathBuf>,
}

/// Colour frame and static-effect command repeated 1.5 s after a lighting push on a wired
/// Kraken V4 session, because the takeover animation drops the first effect. Always holds the
/// newest frame and effect pair.
#[derive(Clone, Debug)]
pub struct KrakenLightingRetry {
    iface: HidInterface,
    spec: DeviceSpec,
    frame: [u8; 64],
    effect: [u8; 64],
    due: Instant,
}

/// Interval between streamed LED frames: 25 frames per second.
pub const KRAKEN_STREAM_INTERVAL: Duration = Duration::from_millis(40);

/// A software animation stream for one live wired Kraken session. Every animated effect
/// (including Wave) is rendered by the app to direct 9-LED frames and written on the held
/// session at a fixed interval; Off and Static are one frame.
#[derive(Clone, Debug)]
pub struct KrakenStream {
    iface: HidInterface,
    spec: DeviceSpec,
    effect: EffectSpec,
    brightness: u8,
    started: Instant,
    next_due: Instant,
    /// Frames sent after the push frame (frame #0 is the push itself).
    frames_sent: u64,
    /// When the last compact stream summary was written to the main log, and the frame count at
    /// that point.
    last_summary_log: Instant,
    last_summary_frames: u64,
}

/// True for effects that must be streamed frame by frame on a Kraken V4. Off and Static are
/// one frame; every animated effect, including Wave, is streamed from app frames so it moves.
fn k64_effect_streams(kind: EffectKind) -> bool {
    !matches!(kind, EffectKind::Off | EffectKind::Static)
}

/// Public view of the Kraken 64-byte supported PID list for UI pages.
pub fn k64_pid_supported_pub(pid: u16) -> bool {
    k64_pid_supported(pid)
}

/// True for the wired models in the Kraken 64-byte family (0x0567, 0x056B, 0x0587).
fn k64_uses_wired_session(pid: u16) -> bool {
    k64_pid_supported(pid) && k64_wireless_flag(pid) == 0
}

impl Default for DriverEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DriverEngine {
    pub fn new() -> Self {
        Self {
            safety: SafetyState::default(),
            logs: VecDeque::new(),
            tx_override: TransactionPolicy::Auto,
            interfaces: Vec::new(),
            processes: Vec::new(),
            pid_of_synapse: Vec::new(),
            pid_of_games: Vec::new(),
            macro_cancel: Arc::new(AtomicBool::new(false)),
            macro_running: Arc::new(AtomicBool::new(false)),
            macro_error: Arc::new(std::sync::Mutex::new(None)),
            started: Instant::now(),
            seq: 0,
            kraken_seq: 0,
            kraken_session: None,
            kraken_lighting_armed: None,
            kraken_lighting_retry: None,
            kraken_stream: None,
            log_file: None,
        }
    }

    /// Append log lines to a file in the app data folder so the exact frames and replies can
    /// be read outside the window. Only called when the Debug log switch is on.
    pub fn set_log_file(&mut self, path: PathBuf) {
        self.log_file = Some(path);
    }

    /// Stop all file logging (Debug log switch off). No file is created or appended after this.
    pub fn clear_log_file(&mut self) {
        self.log_file = None;
    }

    /// Write one line to the debug log file only: not to the in-memory report ring. Used for
    /// high-rate debug details (key down/up, click fade writes) that would flood the window
    /// log. Does nothing when Debug log is off.
    pub fn debug_log(&self, text: &str) {
        self.append_log_file("DBG", text, false);
    }

    /// Add a line a background worker already wrote to the debug log file (crash::worker_log)
    /// to the in-memory log ring only. The file already has the line from the moment it
    /// happened, so it is not written a second time; this keeps the window log complete when
    /// the UI next drains the worker event ring.
    pub fn log_from_worker(&mut self, level: LogLevel, text: impl Into<String>) {
        self.seq += 1;
        let entry = LogEntry {
            seq: self.seq,
            elapsed: self.elapsed_label(),
            level,
            text: text.into(),
            hex: None,
        };
        self.logs.push_back(entry);
        while self.logs.len() > MAX_LOG_ENTRIES {
            self.logs.pop_front();
        }
    }

    fn append_log_file(&self, tag: &str, text: &str, stream_frame: bool) {
        let Some(path) = &self.log_file else { return };
        // Full stream TX/RX frame lines go to their own capped file; the main log keeps starts,
        // stops, errors, hotplug events and a compact stream summary every few seconds.
        let frames_path;
        let target: &Path = if stream_frame {
            frames_path = frames_log_path(path);
            &frames_path
        } else {
            path
        };
        let line = format!("[{}] {} {}", self.elapsed_label(), tag, text);
        append_rotated_log_line_with_cap(target, &line, LOG_FILE_CAP_BYTES);
    }

    /// Elapsed time since engine start, with milliseconds so frame timing can be read from
    /// the log: MM:SS.mmm.
    pub fn elapsed_label(&self) -> String {
        let ms = self.started.elapsed().as_millis() as u64;
        format!("{:02}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
    }

    fn push_log_entry(&mut self, level: LogLevel, text: String, hex: Option<String>) {
        let stream_frame = matches!(&level, LogLevel::Tx | LogLevel::Rx)
            && (text.starts_with(STREAM_FRAME_LOG_PREFIX) || text.starts_with(VISUALIZER_FRAME_LOG_PREFIX));
        self.seq += 1;
        let entry = LogEntry {
            seq: self.seq,
            elapsed: self.elapsed_label(),
            level,
            text,
            hex,
        };
        let tag = entry.level.tag();
        let line = entry.text.clone();
        self.logs.push_back(entry);
        self.append_log_file(tag, &line, stream_frame);
        while self.logs.len() > MAX_LOG_ENTRIES {
            self.logs.pop_front();
        }
    }

    pub fn log(&mut self, level: LogLevel, text: impl Into<String>) {
        self.push_log_entry(level, text.into(), None);
    }

    pub fn log_report(&mut self, level: LogLevel, text: impl Into<String>, report: &RazerReport) {
        self.push_log_entry(level, text.into(), Some(hex_dump(&report.to_bytes())));
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
    }

    /// Apply a read-only SetupAPI enumeration result.
    pub fn set_interfaces(&mut self, interfaces: Vec<HidInterface>) {
        let razer = interfaces.iter().filter(|i| i.vendor_id == 0x1532).count();
        let total = interfaces.len();
        // Drop software-created Logitech G HUB virtual endpoints so each physical device is
        // listed once with its real HID interfaces.
        let interfaces: Vec<HidInterface> = interfaces.into_iter().filter(|i| !crate::driver::brands::is_ignored_interface(i)).collect();
        self.interfaces = interfaces;
        self.log(
            LogLevel::Info,
            format!("HID scan (read-only, no handles opened): {total} interfaces, {razer} Razer."),
        );
    }

    /// Scan HID interfaces through SetupAPI. Never opens device handles.
    pub fn rescan_interfaces(&mut self) {
        match platform::scan_hid_interfaces() {
            Ok(list) => self.set_interfaces(list),
            Err(err) => self.log(LogLevel::Warn, format!("HID scan failed: {err}")),
        }
    }

    /// Read-only HID scan with no report-log line. Used by the hotplug fallback poll so a
    /// steady device set does not fill the report log.
    pub fn scan_interfaces_silent(&mut self) {
        if let Ok(list) = platform::scan_hid_interfaces() {
            self.interfaces = list.into_iter().filter(|i| !crate::driver::brands::is_ignored_interface(i)).collect();
        }
    }

    /// Keep the report-collection capabilities already read for interfaces that are still
    /// present. A fresh SetupAPI scan has no caps (usage page and report lengths are zero), so
    /// a device-change event that changes no interface path must not wipe them.
    pub fn preserve_interface_caps(&mut self, prior: &[HidInterface]) {
        for iface in &mut self.interfaces {
            if let Some(old) = prior.iter().find(|p| p.device_path == iface.device_path) {
                iface.usage_page = old.usage_page;
                iface.usage = old.usage;
                iface.input_report_len = old.input_report_len;
                iface.output_report_len = old.output_report_len;
                iface.feature_report_len = old.feature_report_len;
            }
        }
    }

    /// Query HID report caps for every supported brand through a zero-access metadata
    /// handle. No report is read or written. Used to pick the right collection. For non-Razer
    /// brands the real HID product string replaces a generic Windows friendly name.
    pub fn describe_interfaces(&mut self) {
        for iface in &mut self.interfaces {
            if !crate::driver::brands::is_supported_vendor(iface.vendor_id) {
                continue;
            }
            if let Some(caps) = platform::hid_caps(&iface.device_path) {
                iface.usage_page = caps.usage_page;
                iface.usage = caps.usage;
                iface.input_report_len = caps.input_report_len;
                iface.output_report_len = caps.output_report_len;
                iface.feature_report_len = caps.feature_report_len;
            }
            if iface.vendor_id != 0x1532 && iface.vendor_id != 0x068E {
                if let Some(name) = platform::hid_product_name(&iface.device_path) {
                    let generic = iface.product.to_ascii_lowercase();
                    if generic.is_empty() || generic.starts_with("hid-compliant") || generic.starts_with("usb input") || generic.starts_with("hid keyboard") || generic.starts_with("hid mouse") || generic.starts_with("usb composite") || generic.contains("generic") {
                        iface.product = name;
                    }
                }
            }
        }
        // Filter again after the HID product string replaced generic Windows names, so
        // software-created virtual endpoints are hidden even when their PID is new.
        self.interfaces.retain(|i| !crate::driver::brands::is_ignored_interface(i));
    }

    /// Read the process list and the foreground fullscreen window from one snapshot.
    /// Used by `refresh_processes` and by the background scan worker.
    pub fn collect_process_scan() -> (Vec<String>, Option<String>) {
        let procs = platform::list_processes();
        let fullscreen = platform::foreground_fullscreen_process(&procs);
        (procs.iter().map(|p| p.name.clone()).collect(), fullscreen)
    }

    /// Refresh the process list, the foreground fullscreen window and the guard observations.
    pub fn refresh_processes(&mut self, data: &AppData) {
        let (names, fullscreen) = Self::collect_process_scan();
        self.apply_detection(names, fullscreen, data);
    }

    pub fn apply_processes(&mut self, names: Vec<String>, data: &AppData) {
        self.apply_detection(names, None, data);
    }

    /// Update guard observations from a process list plus an optional foreground fullscreen
    /// process. Fullscreen foreground apps (except shell and Synapsis) and linked/known game
    /// processes count as a running game for the Audio Guard endpoint block and pause switch.
    /// A fullscreen process stays latched while its process keeps running, so alt-tabbing to
    /// Synapsis does not clear the block.
    pub fn apply_detection(&mut self, names: Vec<String>, foreground_fullscreen: Option<String>, data: &AppData) {
        let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
        let synapse: Vec<String> = SYNAPSE_PROCESS_NAMES
            .iter()
            .filter(|n| lower.iter().any(|p| p == *n))
            .map(|n| n.to_string())
            .collect();
        let games = running_game_processes(
            &names,
            foreground_fullscreen.as_deref(),
            &mut self.safety.fullscreen_seen,
            data,
        );
        if !synapse.is_empty() && self.safety.synapse_seen.is_empty() {
            self.log(
                LogLevel::Info,
                format!("Razer Synapse processes detected: {}. This does not block Synapsis.", synapse.join(", ")),
            );
        }
        if !games.is_empty() && self.safety.game_seen.is_empty() {
            if data.settings.block_during_games {
                self.log(
                    LogLevel::Warn,
                    format!("Game or fullscreen app detected: {}. Pause in games is ON: live writes pause.", games.join(", ")),
                );
            } else {
                self.log(
                    LogLevel::Info,
                    format!("Game or fullscreen app detected: {}. Pause in games is OFF: live writes continue; audio endpoints stay closed.", games.join(", ")),
                );
            }
        }
        self.safety.synapse_seen = synapse;
        self.safety.game_seen = games;
        self.safety.processes_scanned = true;
        self.processes = lower;
        self.pid_of_synapse = self.safety.synapse_seen.clone();
        self.pid_of_games = self.safety.game_seen.clone();
    }

    pub fn synapse_running(&self) -> bool {
        !self.safety.synapse_seen.is_empty()
    }

    pub fn game_running(&self) -> Option<&str> {
        self.safety.game_seen.first().map(|s| s.as_str())
    }

    /// Returns why a live write is blocked, or None when it may proceed.
    /// Read-only checks; no OS state is changed here.
    pub fn block_reason(&self, spec: Option<&DeviceSpec>, data: &AppData) -> Option<BlockReason> {
        if self.safety.sim_mode || !self.safety.armed {
            return Some(BlockReason::SimulationOnly);
        }
        if !platform::live_transport_supported() {
            return Some(BlockReason::TransportUnavailable);
        }
        // Optional pause-in-games switch (off by default).
        if data.settings.block_during_games {
            if let Some(game) = self.game_running() {
                return Some(BlockReason::GameRunning(game.to_string()));
            }
        }
        // Optional audio HID block switch (off by default).
        if data.settings.audio_guard {
            if let Some(spec) = spec {
                if audio_like_spec(spec) {
                    return Some(BlockReason::AudioGuard);
                }
            }
        }
        None
    }

    /// Returns why Windows audio-endpoint access is blocked, or None when it may proceed.
    /// Endpoints stay closed while a linked game, known Call of Duty process, or fullscreen foreground app runs and while Audio Guard is ON.
    pub fn audio_endpoint_block(&self, data: &AppData) -> Option<String> {
        if let Some(game) = self.game_running() {
            return Some(format!("Audio endpoints stay closed while detected game or fullscreen app '{game}' runs."));
        }
        if data.settings.audio_guard {
            return Some("Audio Guard is ON. Turn it off in Settings to change Windows audio endpoints.".into());
        }
        None
    }

    pub fn tx_for(&self, pid: u16) -> u8 {
        match self.tx_override {
            TransactionPolicy::Auto => auto_transaction_id(pid),
            TransactionPolicy::Fixed(tx) => tx,
        }
    }

    /// Transaction id for polling commands: the OpenRazer poll switch tx unless overridden.
    fn poll_tx_for(&self, spec: &DeviceSpec) -> u8 {
        if self.tx_override == TransactionPolicy::Auto {
            if let Some(pf) = device_facts(spec).and_then(|f| f.poll) {
                return pf.tx;
            }
        }
        self.tx_for(spec.pid)
    }

    /// Transaction id for DPI commands: the OpenRazer DPI write switch tx unless overridden.
    fn dpi_tx_for(&self, spec: &DeviceSpec) -> u8 {
        if self.tx_override == TransactionPolicy::Auto {
            if let Some(f) = device_facts(spec) {
                if f.dpi_tx != 0 {
                    return f.dpi_tx;
                }
            }
        }
        self.tx_for(spec.pid)
    }

    /// Send one report through the guarded pipeline.
    /// `interface` is the live HID path (unused in simulation).
    pub fn send_report(
        &mut self,
        label: &str,
        report: RazerReport,
        interface: Option<&HidInterface>,
        spec: Option<&DeviceSpec>,
        data: &AppData,
    ) -> Result<RazerReport, String> {
        let mode = self.safety.mode();
        if mode == EngineMode::LiveArmed {
            if let Some(reason) = self.block_reason(spec, data) {
                self.log(LogLevel::Warn, format!("{label}: blocked - {}", reason.label()));
                return Err(reason.label());
            }
        }
        let request_bytes = report.to_bytes();
        self.log_report(LogLevel::Tx, format!("{label} [{}]", mode_label(mode)), &report);

        let response = match mode {
            EngineMode::Simulated => self.simulate_response(&report, spec, data),
            EngineMode::LiveArmed => {
                let iface = interface.ok_or_else(|| {
                    let msg = BlockReason::MissingInterface.label();
                    self.log(LogLevel::Error, format!("{label}: {msg}"));
                    msg
                })?;
                if iface.vendor_id != 0x1532 {
                    let msg = format!("Refused write: interface is not Razer (VID 0x{:04X}).", iface.vendor_id);
                    self.log(LogLevel::Error, format!("{label}: {msg}"));
                    return Err(msg);
                }
                if let Some(target) = spec {
                    if target.pid != 0 && iface.product_id != target.pid {
                        let msg = format!(
                            "Refused write: selected interface PID 0x{:04X} does not match target PID 0x{:04X}.",
                            iface.product_id, target.pid
                        );
                        self.log(LogLevel::Error, format!("{label}: {msg}"));
                        return Err(msg);
                    }
                }
                match platform::hid_exchange(&iface.device_path, &request_bytes) {
                    Ok(bytes) => {
                        let resp = RazerReport::from_bytes(&bytes);
                        if !resp.crc_valid() {
                            let msg = "Response CRC did not match.".to_string();
                            self.log_report(LogLevel::Error, format!("{label}: {msg}"), &resp);
                            return Err(msg);
                        }
                        resp
                    }
                    Err(err) => {
                        self.log(LogLevel::Error, format!("{label}: {err}"));
                        return Err(err);
                    }
                }
            }
        };

        let level = if response.status == STATUS_SUCCESS { LogLevel::Rx } else { LogLevel::Error };
        self.log_report(
            level,
            format!(
                "{label} -> {} (class 0x{:02X}, id 0x{:02X}, {} bytes)",
                status_name(response.status),
                response.command_class,
                response.command_id,
                response.data_size
            ),
            &response,
        );
        if response.status != STATUS_SUCCESS {
            return Err(format!(
                "Device replied {} (0x{:02X}) for {label}.",
                status_name(response.status),
                response.status
            ));
        }
        Ok(response)
    }

    fn simulate_response(&self, report: &RazerReport, spec: Option<&DeviceSpec>, data: &AppData) -> RazerReport {
        let mut args: Vec<u8> = Vec::new();
        match (report.command_class, report.command_id) {
            (0x00, 0x81) => args.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]),
            (0x00, 0x82) => {
                let pid = spec.map(|s| s.pid).unwrap_or(0);
                let serial = format!("SYNAPSIS-SIM-{pid:04X}");
                args.extend_from_slice(serial.as_bytes());
            }
            (0x00, 0x84) => args.extend_from_slice(&[0x03, 0x00]),
            (0x00, 0x85) | (0x00, 0xC0) => {
                // Polling-rate reads answer with the polling rate saved in the active profile.
                let high = report.command_id == 0xC0;
                let hz = spec
                    .map(|s| simulated_device_settings(data, s).performance.polling_rate)
                    .unwrap_or(1000);
                if high {
                    args.extend_from_slice(&[0x00, polling_code_for_sim(hz, true)]);
                } else {
                    args.push(polling_code_for_sim(hz, false));
                }
            }
            (0x04, 0x85) => {
                let var = report.arguments[0];
                let perf = spec
                    .map(|s| simulated_device_settings(data, s).performance)
                    .unwrap_or_default();
                let active = perf.active_dpi_stage.min(perf.dpi_stages.len().saturating_sub(1));
                let dpi = perf.dpi_stages.get(active).copied().unwrap_or(1600).clamp(100, 50_000) as u16;
                args.extend_from_slice(&[var, (dpi >> 8) as u8, dpi as u8, (dpi >> 8) as u8, dpi as u8, 0, 0]);
            }
            (0x04, 0x86) => {
                let var = report.arguments[0];
                let perf = spec
                    .map(|s| simulated_device_settings(data, s).performance)
                    .unwrap_or_default();
                let active = perf.active_dpi_stage.min(perf.dpi_stages.len().saturating_sub(1));
                args.extend_from_slice(&[var, (active + 1) as u8, perf.dpi_stages.len() as u8]);
                for (i, dpi) in perf.dpi_stages.iter().enumerate() {
                    let value = (*dpi).clamp(100, 50_000) as u16;
                    args.push(i as u8);
                    args.extend_from_slice(&value.to_be_bytes());
                    args.extend_from_slice(&value.to_be_bytes());
                    args.extend_from_slice(&[0, 0]);
                }
            }
            (0x07, 0x80) => args.extend_from_slice(&[0x00, 76]),
            (0x07, 0x84) => args.extend_from_slice(&[0x00, 0x00]),
            (0x07, 0x83) => args.extend_from_slice(&[0x01, 0x2C]),
            (0x03, 0x80) => args.extend_from_slice(&[0x01, 0x01]),
            (0x03, 0x83) => args.extend_from_slice(&[0x64]),
            (0x0F, 0x84) => args.extend_from_slice(&[0x64]),
            _ => {}
        }
        RazerReport::response(report.transaction_id, report.command_class, report.command_id, &args)
            .unwrap_or_else(|_| RazerReport::response(report.transaction_id, 0, 0, &[]).unwrap())
    }

    // -----------------------------------------------------------------------
    // High-level guarded operations
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // 64-byte report-0x02 family (Kraken V4 and related models)
    // -----------------------------------------------------------------------

    fn k64_next_seq(&mut self) -> u8 {
        let seq = self.kraken_seq & 0x1F;
        self.kraken_seq = (self.kraken_seq + 1) & 0x1F;
        seq
    }

    fn k64_check_interface<'a>(spec: &DeviceSpec, interface: Option<&'a HidInterface>) -> Result<&'a HidInterface, String> {
        let iface = interface.ok_or_else(|| BlockReason::MissingInterface.label())?;
        if iface.vendor_id != 0x1532 {
            return Err(format!("Refused write: interface is not Razer (VID 0x{:04X}).", iface.vendor_id));
        }
        if spec.pid != 0 && iface.product_id != spec.pid {
            return Err(format!(
                "Refused write: selected interface PID 0x{:04X} does not match target PID 0x{:04X}.",
                iface.product_id, spec.pid
            ));
        }
        if iface.usage_page == 0 {
            return Err("HID collection capabilities were not read. Click Rescan HID and try again.".into());
        }
        if iface.usage_page != K64_VENDOR_USAGE_PAGE || (iface.usage != 0 && iface.usage != K64_VENDOR_USAGE) {
            return Err(format!(
                "Wrong HID collection selected (usage page 0x{:04X}, usage 0x{:04X}). Choose usage page 0xFF14, usage 1 in the device Info tab.",
                iface.usage_page, iface.usage
            ));
        }
        Ok(iface)
    }

    /// One held HID handle for wired Kraken lighting. Opening a handle per report makes the
    /// wired 0x056B drop host lighting control, so the same handle is reused for the session.
    fn k64_session_for(&mut self, iface: &HidInterface) -> Result<&mut platform::KrakenSession, String> {
        let same = self
            .kraken_session
            .as_ref()
            .map(|s| s.device_path() == iface.device_path)
            .unwrap_or(false);
        if !same {
            self.k64_reset_session();
            let session = platform::kraken_v4_session_open(&iface.device_path)?;
            self.log(LogLevel::Info, format!("Kraken session: opened and held {}", iface.device_path));
            self.kraken_session = Some(session);
        }
        Ok(self.kraken_session.as_mut().expect("session was just opened"))
    }

    /// Close the held Kraken handle and forget its lighting control state.
    pub fn k64_reset_session(&mut self) {
        if let Some(session) = self.kraken_session.take() {
            let path = session.device_path().to_string();
            drop(session);
            self.log(LogLevel::Info, format!("Kraken session: closed {path}"));
        }
        self.kraken_lighting_armed = None;
        self.kraken_lighting_retry = None;
        if let Some(stream) = self.kraken_stream.take() {
            let elapsed = stream.started.elapsed().as_secs_f32();
            self.log(
                LogLevel::Info,
                format!(
                    "Kraken stream stopped after {} frames in {:.3} s: held Kraken session closed.",
                    stream.frames_sent, elapsed
                ),
            );
        }
    }

    /// Stop the active Kraken frame stream, if any, and write the frame count and duration to
    /// the log. Called when the effect changes, the user leaves the lighting page, a guard
    /// blocks writes, or the app closes.
    pub fn stop_kraken_stream(&mut self, reason: &str) {
        let Some(stream) = self.kraken_stream.take() else { return };
        let elapsed = stream.started.elapsed().as_secs_f32();
        let fps = if elapsed > 0.0 { stream.frames_sent as f32 / elapsed } else { 0.0 };
        self.log(
            LogLevel::Info,
            format!(
                "Kraken stream stopped after {} frames in {:.3} s ({:.1} fps average): {reason}.",
                stream.frames_sent, elapsed, fps
            ),
        );
    }

    /// Stop the active stream only when it belongs to the given device. A push or edit for a
    /// different device (for example the 0x056C dongle while the wired 0x056B streams) leaves
    /// the running stream alone.
    pub fn stop_kraken_stream_for(&mut self, pid: u16, device_path: Option<&str>, reason: &str) {
        let matches = self
            .kraken_stream
            .as_ref()
            .map(|s| s.spec.pid == pid && device_path.map(|p| p == s.iface.device_path).unwrap_or(false))
            .unwrap_or(false);
        if matches {
            self.stop_kraken_stream(reason);
        }
    }

    /// True while an animated effect is streaming to a live wired Kraken device.
    pub fn kraken_stream_active(&self) -> bool {
        self.kraken_stream.is_some()
    }

    /// Effect name and frames sent for the active stream when it belongs to this device.
    pub fn kraken_stream_status_for(&self, pid: u16, device_path: Option<&str>) -> Option<String> {
        let stream = self.kraken_stream.as_ref()?;
        if stream.spec.pid != pid || device_path.map(|p| p != stream.iface.device_path).unwrap_or(true) {
            return None;
        }
        Some(format!(
            "Streaming {} at 25 fps on the held session ({} frames sent since the push).",
            stream.effect.kind.label(),
            stream.frames_sent
        ))
    }

    /// Reset the held session only when the failure belongs to the held interface (or no
    /// interface is known). A failure on another device, such as the unlinked 0x056C dongle,
    /// leaves the healthy wired session open.
    fn k64_reset_session_on_error(&mut self, interface: Option<&HidInterface>) {
        match (interface, self.kraken_session.as_ref()) {
            (Some(iface), Some(session)) if session.device_path() != iface.device_path => {}
            (Some(_), None) => {}
            _ => self.k64_reset_session(),
        }
    }

    /// True while a wired Kraken HID session handle is held open.
    pub fn k64_session_active(&self) -> bool {
        self.kraken_session.is_some()
    }

    /// Path of the held wired Kraken session, if any.
    pub fn k64_session_path(&self) -> Option<&str> {
        self.kraken_session.as_ref().map(|s| s.device_path())
    }

    /// Close the held Kraken handle when its interface left the live device list.
    pub fn k64_prune_session(&mut self, present_paths: &[String]) {
        let stale = self
            .kraken_session
            .as_ref()
            .map(|s| !present_paths.iter().any(|p| p == s.device_path()))
            .unwrap_or(false);
        if stale {
            self.k64_reset_session();
        }
    }

    fn k64_live_tx_line(label: &str, frame: &[u8; 64], iface: &HidInterface) -> String {
        format!(
            "{label} [Kraken 64-byte live] report_id=0x{:02x} size=64 endpoint={} usage=0x{:04x}:0x{:04x} seq=0x{:02x} data_size=0x{:02x} class=0x{:02x} id=0x{:02x} checksum=0x{:02x} frame={}",
            frame[0], iface.device_path, iface.usage_page, iface.usage, frame[2], frame[6], frame[7], frame[8], frame[62], hex_compact(frame)
        )
    }

    fn k64_simulated_tx_line(label: &str, frame: &[u8; 64]) -> String {
        format!(
            "{label} [Kraken 64-byte simulated] report_id=0x{:02x} size=64 seq=0x{:02x} data_size=0x{:02x} class=0x{:02x} id=0x{:02x} checksum=0x{:02x} frame={}",
            frame[0], frame[2], frame[6], frame[7], frame[8], frame[62], hex_compact(frame)
        )
    }

    fn k64_send_frame(
        &mut self,
        label: &str,
        frame: [u8; 64],
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        data: &AppData,
        wait_command: Option<u8>,
    ) -> Result<Vec<u8>, String> {
        let mode = self.safety.mode();
        if mode == EngineMode::LiveArmed {
            if let Some(reason) = self.block_reason(Some(spec), data) {
                self.log(LogLevel::Warn, format!("{label}: blocked - {}", reason.label()));
                return Err(reason.label());
            }
        }
        if mode == EngineMode::Simulated {
            self.log(LogLevel::Tx, Self::k64_simulated_tx_line(label, &frame));
            let out = match wait_command {
                Some(0x02) => vec![1, 0, 0, 0],
                Some(0x00) => format!("SYN-{:04X}-SIM000", spec.pid).into_bytes(),
                Some(0x21) => vec![76],
                Some(0x2A) => vec![0],
                Some(K64_CMD_GET_EQ_PRESET) => vec![K64_EQ_GAME],
                Some(K64_CMD_GET_EQ_BANDS) => vec![1, 2, 1, 0xFE, 0, 2, 3, 1, 1, 0xFF],
                Some(K64_CMD_GET_MIC_EQ) => vec![K64_MIC_EQ_BOOST],
                Some(K64_CMD_GET_SIDETONE_ENABLE) => vec![0],
                Some(K64_CMD_GET_SIDETONE_LEVEL) => vec![8],
                Some(K64_CMD_GET_MIC_MUTE) => vec![0],
                Some(K64_CMD_GET_GAME_CHAT) => vec![10],
                Some(K64_CMD_GET_WIRELESS_TIMEOUT) => vec![0],
                Some(K64_CMD_SET_WIRELESS_TIMEOUT) => vec![0],
                Some(K64_CMD_GET_SPEAKER_EQ_STATUS) => vec![1],
                Some(K64_CMD_GET_LINK) => vec![0],
                Some(K64_CMD_GET_CHROMA) => vec![1],
                Some(K64_CMD_GET_BRIGHTNESS) => vec![255],
                _ => Vec::new(),
            };
            return Ok(out);
        }
        let iface = Self::k64_check_interface(spec, interface)?;
        let seq = frame[2] & 0x1F;
        let flag = frame[9];
        let wired_session = k64_uses_wired_session(spec.pid);
        if wired_session {
            if let Err(err) = self.k64_session_for(iface) {
                let mapped = k64_transport_error(flag, err);
                self.log(LogLevel::Error, format!("{label}: {mapped}"));
                return Err(mapped);
            }
        }
        self.log(LogLevel::Tx, Self::k64_live_tx_line(label, &frame, iface));
        match wait_command {
            Some(cmd) => {
                let exchange_res = if wired_session {
                    match self.k64_session_for(iface) {
                        Ok(session) => session.exchange(&frame, seq, flag, cmd),
                        Err(err) => Err(err),
                    }
                } else {
                    platform::kraken_v4_exchange(&iface.device_path, &frame, seq, flag, cmd)
                };
                let raw = match exchange_res {
                    Ok(raw) => raw,
                    Err(err) => {
                        let mapped = k64_transport_error(flag, err);
                        if wired_session {
                            self.k64_reset_session();
                        }
                        self.log(LogLevel::Error, format!("{label}: {mapped}"));
                        return Err(mapped);
                    }
                };
                let reply = match k64_parse_reply(&raw, seq, flag, cmd) {
                    Some(reply) => reply,
                    None => {
                        self.log(LogLevel::Rx, format!("{label} -> unexpected reply: {}", hex_compact(&raw)));
                        return Err("Unexpected Kraken 64-byte reply.".to_string());
                    }
                };
                self.log(
                    LogLevel::Rx,
                    format!(
                        "{label} -> {} data byte(s): {} reply={}",
                        reply.len(),
                        hex_compact(&reply[..reply.len().min(16)]),
                        hex_compact(&raw)
                    ),
                );
                Ok(reply)
            }
            None => {
                let hook_error = if wired_session { stream_fail_hook(label) } else { None };
                let write_res = if let Some(err) = hook_error {
                    Err(err)
                } else if wired_session {
                    match self.k64_session_for(iface) {
                        Ok(session) => session.send(&frame),
                        Err(err) => Err(err),
                    }
                } else {
                    platform::kraken_v4_send(&iface.device_path, &frame)
                };
                match write_res {
                    Ok(()) => {
                        self.log(LogLevel::Rx, format!("{label} -> 64-byte output report written (no reply expected)."));
                        Ok(Vec::new())
                    }
                    Err(err) => {
                        if wired_session {
                            self.k64_reset_session();
                        }
                        let mapped = k64_transport_error(flag, err);
                        self.log(LogLevel::Error, format!("{label}: {mapped}"));
                        Err(mapped)
                    }
                }
            }
        }
    }

    fn k64_query(
        &mut self,
        label: &str,
        command: u8,
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        data: &AppData,
    ) -> Result<Vec<u8>, String> {
        let seq = self.k64_next_seq();
        let frame = k64_command_frame(seq, k64_wireless_flag(spec.pid), command);
        self.k64_send_frame(label, frame, interface, spec, data, Some(command))
    }

    fn k64_send(
        &mut self,
        label: &str,
        frame: [u8; 64],
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        data: &AppData,
    ) -> Result<(), String> {
        self.k64_send_frame(label, frame, interface, spec, data, None).map(|_| ())
    }

    /// Send a Kraken V4 set command and require a status-0x02 acceptance reply from the headset.
    fn k64_send_set_frame(
        &mut self,
        label: &str,
        frame: [u8; 64],
        command: u8,
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        data: &AppData,
    ) -> Result<(), String> {
        let mode = self.safety.mode();
        if mode == EngineMode::LiveArmed {
            if let Some(reason) = self.block_reason(Some(spec), data) {
                self.log(LogLevel::Warn, format!("{label}: blocked - {}", reason.label()));
                return Err(reason.label());
            }
        }
        if mode == EngineMode::Simulated {
            self.log(LogLevel::Tx, Self::k64_simulated_tx_line(label, &frame));
            self.log(LogLevel::Rx, format!("{label} -> simulated reply accepted (status 0x02)."));
            return Ok(());
        }
        let iface = Self::k64_check_interface(spec, interface)?;
        let seq = frame[2] & 0x1F;
        let flag = frame[9];
        let wired_session = k64_uses_wired_session(spec.pid);
        if wired_session {
            if let Err(err) = self.k64_session_for(iface) {
                let mapped = k64_transport_error(flag, err);
                self.log(LogLevel::Error, format!("{label}: {mapped}"));
                return Err(mapped);
            }
        }
        self.log(LogLevel::Tx, Self::k64_live_tx_line(label, &frame, iface));
        let exchange_res = if wired_session {
            match self.k64_session_for(iface) {
                Ok(session) => session.exchange(&frame, seq, flag, command),
                Err(err) => Err(err),
            }
        } else {
            platform::kraken_v4_exchange(&iface.device_path, &frame, seq, flag, command)
        };
        let raw = match exchange_res {
            Ok(raw) => raw,
            Err(err) => {
                let mapped = k64_transport_error(flag, err);
                if wired_session {
                    self.k64_reset_session();
                }
                self.log(LogLevel::Error, format!("{label}: {mapped}"));
                return Err(mapped);
            }
        };
        if k64_parse_set_reply(&raw, seq, flag, command) {
            self.log(LogLevel::Rx, format!("{label} -> accepted (status 0x02). reply={}", hex_compact(&raw)));
            Ok(())
        } else {
            let status = raw[1];
            self.log(LogLevel::Rx, format!("{label} -> not accepted (status 0x{status:02x}). reply={}", hex_compact(&raw)));
            if status == 0x02 {
                Err(format!("{label}: the headset reply did not match the command (status 0x02)."))
            } else if flag == K64_WIRELESS_FLAG {
                Err(format!(
                    "{label}: the headset rejected the command through the wireless dongle (status 0x{status:02x})."
                ))
            } else {
                Err(format!("{label}: the headset rejected the command (status 0x{status:02x})."))
            }
        }
    }

    fn k64_set_value(
        &mut self,
        label: &str,
        command: u8,
        value: u8,
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        data: &AppData,
    ) -> Result<(), String> {
        let seq = self.k64_next_seq();
        let frame = k64_accessory_value_frame(seq, k64_wireless_flag(spec.pid), command, 0x01, value);
        self.k64_send_set_frame(label, frame, command, interface, spec, data)
    }

    /// Read Kraken V4 audio and microphone values with GET queries only (no SET command).
    /// The reply fields hold only values the headset actually returned; missing GETs go to
    /// `errors` and are named in the summary. On the 0x056C dongle the link check runs first.
    pub fn read_kraken64_audio(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<KrakenAudioReadback, String> {
        if !k64_pid_supported(spec.pid) {
            return Err("This model has no Kraken 64-byte audio protocol.".into());
        }
        let flag = k64_wireless_flag(spec.pid);
        if flag == K64_WIRELESS_FLAG {
            if let Err(err) = self.k64_query("Kraken link check (read audio)", 0x02, interface, spec, data) {
                if let Some(reason) = k64_audio_link_error(&err) {
                    self.log(LogLevel::Warn, format!("Kraken audio read: {reason}"));
                    return Err(reason.to_string());
                }
                return Err(err);
            }
        }
        let mut rb = KrakenAudioReadback::default();
        macro_rules! get {
            ($label:expr, $cmd:expr) => {
                match self.k64_query($label, $cmd, interface, spec, data) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        rb.errors.push(format!("0x{cmd:02X}: {e}", cmd = $cmd));
                        None
                    }
                }
            };
        }
        if let Some(v) = get!("Kraken read EQ preset", K64_CMD_GET_EQ_PRESET) {
            rb.eq_preset = v.first().copied();
        }
        if let Some(v) = get!("Kraken read EQ bands", K64_CMD_GET_EQ_BANDS) {
            rb.eq_bands = k64_decode_eq_bands(&v);
            if rb.eq_bands.is_none() {
                rb.errors.push("0x15: short EQ band reply".into());
            }
        }
        if let Some(v) = get!("Kraken read mic EQ preset", K64_CMD_GET_MIC_EQ) {
            rb.mic_eq_preset = v.first().copied();
        }
        if let Some(v) = get!("Kraken read headset mic mute", K64_CMD_GET_MIC_MUTE) {
            rb.mic_mute = v.first().map(|b| *b == 1);
        }
        if let Some(v) = get!("Kraken read sidetone enable", K64_CMD_GET_SIDETONE_ENABLE) {
            rb.sidetone_enabled = v.first().map(|b| *b != 0);
        }
        if let Some(v) = get!("Kraken read sidetone level", K64_CMD_GET_SIDETONE_LEVEL) {
            rb.sidetone_level = v.first().map(|b| (*b).min(15));
        }
        if let Some(v) = get!("Kraken read game/chat balance", K64_CMD_GET_GAME_CHAT) {
            rb.game_chat = v.first().map(|b| (*b).min(20));
        }
        // GET 0x2C returns the wireless power saving timeout in minutes; it answers on the
        // wired 0x056B link and through the 0x056C dongle alike. Read-only.
        match self.k64_query("Kraken read wireless timeout (GET 0x2C)", K64_CMD_GET_WIRELESS_TIMEOUT, interface, spec, data) {
            Ok(v) => match k64_decode_timeout_minutes(&v) {
                Some(m) => rb.wireless_timeout = Some(m),
                None => rb.errors.push(format!(
                    "0x2C: timeout value {} is outside 0 or 15..60 minutes",
                    v.first().map(|b| b.to_string()).unwrap_or_else(|| "none".into())
                )),
            },
            Err(e) => rb.errors.push(format!("0x2C: {e}")),
        }
        if let Some(v) = get!("Kraken read firmware speaker EQ status", K64_CMD_GET_SPEAKER_EQ_STATUS) {
            rb.speaker_eq_status = v.first().map(|b| *b != 0);
        }
        if rb.answered_count() == 0 {
            let first = rb.errors.first().cloned().unwrap_or_else(|| "No audio value answered.".into());
            return Err(format!("Headset audio read got no answer ({first})."));
        }
        let summary = rb.summary();
        self.log(LogLevel::Info, format!("Kraken audio read (GET only): {summary}"));
        Ok(rb)
    }

    /// Send real Kraken V4 audio settings: EQ preset or custom 10-band EQ, game/chat balance,
    /// microphone EQ preset, headset mic mute, sidetone enable and level. The wireless power
    /// saving timeout is not written here: it has its own write path (`set_kraken64_wireless_timeout`)
    /// so applying another setting never overwrites it. Live sends are checked with GET read-back.
    pub fn apply_kraken64_audio(
        &mut self,
        spec: &DeviceSpec,
        audio: &AudioSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        self.apply_kraken64_audio_inner(spec, audio, interface, data, true, true)
    }

    /// Playback-only variant: writes EQ and game/chat balance, then reads back. Microphone EQ,
    /// sidetone, headset mic mute and the wireless power saving timeout are never written. Used
    /// on startup, link change and hotplug restore so automatic actions do not change
    /// microphone state or the power saving timeout.
    pub fn apply_kraken64_audio_no_mic(
        &mut self,
        spec: &DeviceSpec,
        audio: &AudioSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        self.apply_kraken64_audio_inner(spec, audio, interface, data, true, false)
    }

    /// Microphone-only variant: writes the microphone EQ preset, sidetone enable/level and
    /// headset mic mute, then reads back. Playback EQ, game/chat balance and the wireless
    /// power saving timeout are never written, so the Mic tab Apply button cannot change
    /// playback settings.
    pub fn apply_kraken64_audio_mic_only(
        &mut self,
        spec: &DeviceSpec,
        audio: &AudioSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        self.apply_kraken64_audio_inner(spec, audio, interface, data, false, true)
    }

    fn apply_kraken64_audio_inner(
        &mut self,
        spec: &DeviceSpec,
        audio: &AudioSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
        write_playback: bool,
        write_mic: bool,
    ) -> Result<String, String> {
        if !k64_pid_supported(spec.pid) {
            return Err("This model has no Kraken 64-byte audio protocol.".into());
        }
        let flag = k64_wireless_flag(spec.pid);
        if flag == K64_WIRELESS_FLAG {
            // Link check before any audio command: with no headset linked to the dongle the
            // link check gets no reply, so report that state by name and send nothing else.
            if let Err(err) = self.k64_query("Kraken link check", 0x02, interface, spec, data) {
                if let Some(reason) = k64_audio_link_error(&err) {
                    self.log(LogLevel::Warn, format!("Kraken audio: {reason}"));
                    return Err(reason.to_string());
                }
                return Err(err);
            }
        }
        let mut reports = 0usize;
        let mut eq_label: Option<&str> = None;
        if write_playback {
            match audio.eq_preset {
                EqPreset::Custom => {
                    // 0x95 edits the ACTIVE preset (live-proven 2026-12-19): select Custom (0x93 0xFF)
                    // first, then write the 10-band curve (0x95), so the read-back returns this curve.
                    self.k64_set_value("Kraken EQ preset Custom", K64_CMD_SET_EQ_PRESET, K64_EQ_CUSTOM, interface, spec, data)?;
                    let bands: [i8; 10] = std::array::from_fn(|i| {
                        audio.eq_bands.get(i).copied().unwrap_or(0.0).round().clamp(-12.0, 12.0) as i8
                    });
                    let seq = self.k64_next_seq();
                    let frame = k64_eq_frame(seq, flag, &bands);
                    self.k64_send_set_frame("Kraken custom EQ", frame, K64_CMD_EDIT_EQ, interface, spec, data)?;
                    reports += 2;
                    eq_label = Some("Custom (10 bands)");
                }
                EqPreset::Game => {
                    self.k64_set_value("Kraken EQ preset Game", K64_CMD_SET_EQ_PRESET, K64_EQ_GAME, interface, spec, data)?;
                    reports += 1;
                    eq_label = Some("Game");
                }
                EqPreset::Music => {
                    self.k64_set_value("Kraken EQ preset Music", K64_CMD_SET_EQ_PRESET, K64_EQ_MUSIC, interface, spec, data)?;
                    reports += 1;
                    eq_label = Some("Music");
                }
                EqPreset::Movie => {
                    self.k64_set_value("Kraken EQ preset Movie", K64_CMD_SET_EQ_PRESET, K64_EQ_MOVIE, interface, spec, data)?;
                    reports += 1;
                    eq_label = Some("Movie");
                }
            }
        }
        let mut mic_label: Option<&str> = None;
        let mut mic_code: Option<u8> = None;
        let mut sidetone_level: Option<u8> = None;
        if write_mic {
            let (label, code) = match audio.mic_eq_mode {
                MicEqMode::MicBoost => ("Mic boost", K64_MIC_EQ_BOOST),
                MicEqMode::Broadcast => ("Broadcast", K64_MIC_EQ_BROADCAST),
                MicEqMode::Conference => ("Conference", K64_MIC_EQ_CONFERENCE),
            };
            mic_label = Some(label);
            mic_code = Some(code);
            self.k64_set_value("Kraken mic EQ preset", K64_CMD_SET_MIC_EQ, code, interface, spec, data)?;
            reports += 1;
            let level = ((audio.mic_sidetone_level.min(100) as u16 * 15 + 50) / 100) as u8;
            sidetone_level = Some(level);
            self.k64_set_value("Kraken sidetone level", K64_CMD_SET_SIDETONE_LEVEL, level, interface, spec, data)?;
            self.k64_set_value("Kraken sidetone enable", K64_CMD_SET_SIDETONE_ENABLE, u8::from(audio.mic_sidetone), interface, spec, data)?;
            reports += 2;
        }
        if write_playback {
            let balance = audio.game_chat_hw.min(20);
            self.k64_set_value("Kraken game/chat balance", K64_CMD_SET_GAME_CHAT, balance, interface, spec, data)?;
            reports += 1;
        }
        if write_mic {
            self.k64_set_value("Kraken headset mic mute", K64_CMD_SET_MIC_MUTE, u8::from(audio.mic_muted_hw), interface, spec, data)?;
            reports += 1;
        }
        let mut summary = if write_playback && write_mic {
            format!(
                "Audio sent ({reports} reports, 64-byte Kraken frame): EQ {}, game/chat {}/20, mic EQ {}, headset mic mute {}, sidetone {} at {}/15.",
                eq_label.unwrap_or(""),
                audio.game_chat_hw.min(20),
                mic_label.unwrap_or(""),
                if audio.mic_muted_hw { "on" } else { "off" },
                if audio.mic_sidetone { "on" } else { "off" },
                sidetone_level.unwrap_or(0)
            )
        } else if write_playback {
            format!(
                "Playback audio sent ({reports} reports, 64-byte Kraken frame): EQ {}, game/chat {}/20; microphone settings and the wireless power saving timeout were not written.",
                eq_label.unwrap_or(""),
                audio.game_chat_hw.min(20)
            )
        } else {
            format!(
                "Microphone audio sent ({reports} reports, 64-byte Kraken frame): mic EQ {}, headset mic mute {}, sidetone {} at {}/15; playback EQ, game/chat balance and the wireless power saving timeout were not written.",
                mic_label.unwrap_or(""),
                if audio.mic_muted_hw { "on" } else { "off" },
                if audio.mic_sidetone { "on" } else { "off" },
                sidetone_level.unwrap_or(0)
            )
        };
        if self.safety.mode() == EngineMode::LiveArmed {
            // Compare every written value with a GET read-back from the same headset.
            let rb = self.read_kraken64_audio(spec, interface, data)?;
            let mut mismatch: Vec<String> = Vec::new();
            if write_playback {
                let expected_preset = match audio.eq_preset {
                    EqPreset::Game => Some(K64_EQ_GAME),
                    EqPreset::Music => Some(K64_EQ_MUSIC),
                    EqPreset::Movie => Some(K64_EQ_MOVIE),
                    EqPreset::Custom => Some(K64_EQ_CUSTOM),
                };
                if let Some(exp) = expected_preset {
                    if rb.eq_preset != Some(exp) {
                        mismatch.push(format!("EQ preset read {:?}, expected 0x{exp:02X}", rb.eq_preset));
                    }
                }
                if audio.eq_preset == EqPreset::Custom {
                    let expected_bands: [f32; 10] = std::array::from_fn(|i| audio.eq_bands.get(i).copied().unwrap_or(0.0).round().clamp(-12.0, 12.0));
                    match rb.eq_bands {
                        Some(b) if b.iter().zip(expected_bands.iter()).all(|(x, y)| (x - y).abs() < 0.01) => {}
                        other => mismatch.push(format!("EQ bands read {other:?} do not match the sent curve")),
                    }
                }
                let balance = audio.game_chat_hw.min(20);
                if rb.game_chat != Some(balance) {
                    mismatch.push(format!("game/chat balance read {:?}, expected {balance}", rb.game_chat));
                }
            }
            if write_mic {
                let mic_code = mic_code.unwrap_or(0);
                let level = sidetone_level.unwrap_or(0);
                if rb.mic_eq_preset != Some(mic_code) {
                    mismatch.push(format!("mic EQ read {:?}, expected 0x{mic_code:02X}", rb.mic_eq_preset));
                }
                if rb.mic_mute != Some(audio.mic_muted_hw) {
                    mismatch.push(format!("headset mic mute read {:?}, expected {}", rb.mic_mute, audio.mic_muted_hw));
                }
                if rb.sidetone_enabled != Some(audio.mic_sidetone) {
                    mismatch.push(format!("sidetone enable read {:?}, expected {}", rb.sidetone_enabled, audio.mic_sidetone));
                }
                if rb.sidetone_level != Some(level) {
                    mismatch.push(format!("sidetone level read {:?}, expected {level}", rb.sidetone_level));
                }
            }
            if !mismatch.is_empty() {
                return Err(format!("Audio read-back mismatch after send: {}.", mismatch.join("; ")));
            }
            summary.push_str(&format!(" Read-back from headset: {}.", rb.summary()));
        }
        Ok(summary)
    }

    /// Read the wireless power saving (auto power off) timeout with GET 0x2C (read-only).
    /// Returns minutes: 0 = off, 15..=60. Answers on the wired 0x056B link and through the
    /// 0x056C dongle. On the dongle the link check runs first and maps a missing headset to
    /// the named no-linked-headset error.
    pub fn read_kraken64_wireless_timeout(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<u8, String> {
        if !k64_pid_supported(spec.pid) {
            return Err("This model has no Kraken 64-byte audio protocol.".into());
        }
        let flag = k64_wireless_flag(spec.pid);
        if flag == K64_WIRELESS_FLAG {
            if let Err(err) = self.k64_query("Kraken link check (wireless timeout read)", 0x02, interface, spec, data) {
                if let Some(reason) = k64_audio_link_error(&err) {
                    self.log(LogLevel::Warn, format!("Kraken wireless timeout read: {reason}"));
                    return Err(reason.to_string());
                }
                return Err(err);
            }
        }
        let v = self.k64_query(
            "Kraken read wireless power saving timeout (GET 0x2C)",
            K64_CMD_GET_WIRELESS_TIMEOUT,
            interface,
            spec,
            data,
        )?;
        match k64_decode_timeout_minutes(&v) {
            Some(m) => {
                let text = if m == 0 { "off".to_string() } else { format!("{m} min") };
                self.log(LogLevel::Info, format!("Kraken wireless power saving timeout read: {text} (GET 0x2C)."));
                Ok(m)
            }
            None => Err(format!(
                "GET 0x2C returned {}; expected 0 (off) or 15..60 minutes.",
                v.first().map(|b| format!("0x{b:02X}")).unwrap_or_else(|| "no byte".into())
            )),
        }
    }

    /// Write the wireless power saving (auto power off) timeout (minutes: 0 = off, 15..=60):
    /// SET 0xAC selector 0x00 payload `01 TO 00 00 00`, require the status 0x02 acceptance reply,
    /// then confirm the new value with a GET 0x2C read-back. Works on the wired 0x056B link and
    /// through the 0x056C dongle. Other apply paths never write this value.
    pub fn set_kraken64_wireless_timeout(
        &mut self,
        spec: &DeviceSpec,
        minutes: u8,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if !k64_pid_supported(spec.pid) {
            return Err("This model has no Kraken 64-byte audio protocol.".into());
        }
        let minutes = if minutes == 0 { 0 } else { minutes.clamp(15, 60) };
        let flag = k64_wireless_flag(spec.pid);
        if flag == K64_WIRELESS_FLAG {
            if let Err(err) = self.k64_query("Kraken link check (wireless timeout write)", 0x02, interface, spec, data) {
                if let Some(reason) = k64_audio_link_error(&err) {
                    self.log(LogLevel::Warn, format!("Kraken wireless timeout: {reason}"));
                    return Err(reason.to_string());
                }
                return Err(err);
            }
        }
        let seq = self.k64_next_seq();
        let frame = k64_accessory_value_frame(seq, flag, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, minutes);
        self.k64_send_set_frame(
            "Kraken wireless power saving timeout (SET 0xAC)",
            frame,
            K64_CMD_SET_WIRELESS_TIMEOUT,
            interface,
            spec,
            data,
        )?;
        let text = if minutes == 0 { "off".to_string() } else { format!("{minutes} min") };
        if self.safety.mode() == EngineMode::Simulated {
            return Ok(format!(
                "Wireless power saving timeout {text} accepted by SET 0xAC (simulated, no read-back sent)."
            ));
        }
        let read_back = self.k64_query(
            "Kraken verify wireless power saving timeout (GET 0x2C)",
            K64_CMD_GET_WIRELESS_TIMEOUT,
            interface,
            spec,
            data,
        )?;
        let got = k64_decode_timeout_minutes(&read_back);
        if got != Some(minutes) {
            let got_text = match got {
                Some(0) => "off".to_string(),
                Some(m) => format!("{m} min"),
                None => read_back
                    .first()
                    .map(|b| format!("0x{b:02X}"))
                    .unwrap_or_else(|| "no byte".into()),
            };
            return Err(format!(
                "Wireless power saving timeout read-back mismatch: SET 0xAC sent {text}, GET 0x2C returned {got_text}."
            ));
        }
        Ok(format!(
            "Wireless power saving timeout {text} accepted by SET 0xAC (status 0x02) and verified by GET 0x2C."
        ))
    }

    /// SET HID 0x9E firmware speaker EQ status and check it with GET 0x1E. Synapse calls this
    /// "setSpeakerPresetEQStatus" (FW EQ) and disables it while THX Spatial Audio is on.
    pub fn set_kraken64_speaker_eq_status(
        &mut self,
        spec: &DeviceSpec,
        enabled: bool,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if !k64_pid_supported(spec.pid) {
            return Err("This model has no Kraken 64-byte audio protocol.".into());
        }
        let flag = k64_wireless_flag(spec.pid);
        if flag == K64_WIRELESS_FLAG {
            if let Err(err) = self.k64_query("Kraken link check (speaker EQ status)", 0x02, interface, spec, data) {
                if let Some(reason) = k64_audio_link_error(&err) {
                    self.log(LogLevel::Warn, format!("Kraken speaker EQ status: {reason}"));
                    return Err(reason.to_string());
                }
                return Err(err);
            }
        }
        let seq = self.k64_next_seq();
        let frame = k64_speaker_eq_status_frame(seq, flag, enabled);
        self.k64_send_set_frame(
            "Kraken firmware speaker EQ status",
            frame,
            K64_CMD_SET_SPEAKER_EQ_STATUS,
            interface,
            spec,
            data,
        )?;
        if self.safety.mode() == EngineMode::Simulated {
            return Ok(format!(
                "Firmware speaker EQ status {} (HID 0x9E, simulated).",
                if enabled { "on" } else { "off" }
            ));
        }
        let v = self.k64_query("Kraken read firmware speaker EQ status", K64_CMD_GET_SPEAKER_EQ_STATUS, interface, spec, data)?;
        let got = v.first().copied();
        let expected = u8::from(enabled);
        if got != Some(expected) {
            return Err(format!(
                "Firmware speaker EQ status read-back mismatch: GET 0x1E returned {}, expected 0x{expected:02X}.",
                got.map(|b| format!("0x{b:02X}")).unwrap_or_else(|| "no byte".into())
            ));
        }
        Ok(format!(
            "Firmware speaker EQ status {} verified by GET 0x1E.",
            if enabled { "on" } else { "off" }
        ))
    }

    /// Lighting start-up sequence from the Kraken V4 product bundle: connect (0x02), take
    /// lighting control (Force Chroma 0xE8 0x01) and set ring brightness (0xC1). The wired
    /// 0x056B answers the colour frame without this step but shows no change, because the host
    /// does not own the ring yet. One held handle plus this step makes the first push stick.
    fn k64_arm_lighting(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
        brightness: u8,
    ) -> Result<usize, String> {
        let flag = k64_wireless_flag(spec.pid);
        let live = self.safety.mode() == EngineMode::LiveArmed;
        let seq = self.k64_next_seq();
        let connect = k64_connect_frame(seq, flag);
        self.k64_send_set_frame("Kraken connect (host session)", connect, 0x02, interface, spec, data)?;
        if live {
            std::thread::sleep(Duration::from_millis(50));
        }
        let seq = self.k64_next_seq();
        let force = k64_force_chroma_frame(seq, flag, true);
        self.k64_send_set_frame("Kraken take lighting control", force, 0xE8, interface, spec, data)?;
        let seq = self.k64_next_seq();
        let bright = k64_brightness_frame(seq, flag, brightness);
        self.k64_send_set_frame("Kraken brightness", bright, 0xC1, interface, spec, data)?;
        if let Some(iface) = interface {
            if k64_uses_wired_session(spec.pid) {
                self.kraken_lighting_armed = Some(iface.device_path.clone());
            }
        }
        Ok(3)
    }

    /// True when this push needs the start-up sequence. A wired 0x056B keeps one handle and is
    /// armed once per handle; the wireless dongle gets the sequence on every push.
    fn k64_lighting_needs_arm(&self, spec: &DeviceSpec, interface: Option<&HidInterface>) -> bool {
        if !k64_uses_wired_session(spec.pid) {
            return true;
        }
        match interface {
            Some(iface) => self.kraken_lighting_armed.as_deref() != Some(iface.device_path.as_str()),
            None => true,
        }
    }

    /// A takeover retry is only needed on the first colour-frame push after a new wired
    /// session opens (when the start-up sequence runs). Later pushes, including Static and
    /// Off, must send exactly one direct colour frame.
    fn k64_retry_after_push(uses_wired_session: bool, armed_now: bool) -> bool {
        uses_wired_session && armed_now
    }

    /// Repeat plan for the newest colour frame on a live wired Kraken lighting session. Every
    /// live wired frame push replaces the previous plan, so an older retry can never overwrite
    /// a newer colour, effect, off or Studio push. Off, Static and brightness pushes clear it.
    fn k64_lighting_retry_for(
        pid: u16,
        mode: EngineMode,
        interface: Option<&HidInterface>,
        spec: &DeviceSpec,
        frame: [u8; 64],
        effect: [u8; 64],
    ) -> Option<KrakenLightingRetry> {
        if !k64_uses_wired_session(pid) || mode != EngineMode::LiveArmed {
            return None;
        }
        let iface = interface?;
        Some(KrakenLightingRetry {
            iface: iface.clone(),
            spec: spec.clone(),
            frame,
            effect,
            due: Instant::now() + Duration::from_millis(1500),
        })
    }

    /// Send one LED colour frame through the confirmed Kraken V4 direct-frame path
    /// (class 0x0F, id 0x03, no checksum), then select the static effect (0xC0 0x01) so the
    /// firmware shows the frame. On a live wired session the pair is repeated after 1.5 s
    /// because the takeover animation drops the first effect; the repeat always holds the
    /// newest pair.
    fn k64_send_color_frame(
        &mut self,
        frame_label: &str,
        effect_label: &str,
        spec: &DeviceSpec,
        colors: &[Rgb],
        interface: Option<&HidInterface>,
        data: &AppData,
        arm_brightness: u8,
    ) -> Result<usize, String> {
        let flag = k64_wireless_flag(spec.pid);
        let mut reports = 0usize;
        let armed_now = self.k64_lighting_needs_arm(spec, interface);
        if armed_now {
            reports += self.k64_arm_lighting(spec, interface, data, arm_brightness)?;
        }
        let seq = self.k64_next_seq();
        let direct = k64_direct_frame(seq, flag, colors)?;
        self.k64_send(frame_label, direct, interface, spec, data)?;
        reports += 1;
        let seq = self.k64_next_seq();
        let effect = k64_mode_frame(seq, flag, 0x01);
        self.k64_send_set_frame(effect_label, effect, 0xC0, interface, spec, data)?;
        reports += 1;
        if Self::k64_retry_after_push(k64_uses_wired_session(spec.pid), armed_now) {
            // First push on a new wired session: repeat the pair once after the takeover
            // animation. Later Static/Off/frame pushes send exactly one colour frame.
            self.kraken_lighting_retry = Self::k64_lighting_retry_for(
                spec.pid,
                self.safety.mode(),
                interface,
                spec,
                direct,
                effect,
            );
        } else {
            // A newer push cancels any pending retry from the first push.
            self.kraken_lighting_retry = None;
        }
        Ok(reports)
    }

    /// Start streaming an animated effect on the held live wired session. Frame #0 (the
    /// push frame) is already sent; the timer loop sends frame #1 after one interval.
    fn k64_start_stream(
        &mut self,
        spec: &DeviceSpec,
        effect: &EffectSpec,
        brightness: u8,
        interface: Option<&HidInterface>,
    ) {
        let Some(iface) = interface.cloned() else { return };
        if !k64_uses_wired_session(spec.pid) || self.safety.mode() != EngineMode::LiveArmed {
            return;
        }
        let now = Instant::now();
        let n = spec.mesh_zones().clamp(1, 15);
        // The stream itself keeps the effect visible; no takeover retry is needed.
        self.kraken_lighting_retry = None;
        self.kraken_stream = Some(KrakenStream {
            iface: iface.clone(),
            spec: spec.clone(),
            effect: effect.clone(),
            brightness,
            started: now,
            next_due: now + KRAKEN_STREAM_INTERVAL,
            frames_sent: 0,
            last_summary_log: now,
            last_summary_frames: 0,
        });
        self.log(
            LogLevel::Info,
            format!(
                "Kraken stream started: {} at 25 fps ({} ms interval, {n} LEDs, brightness {}%). Frame #0 was the push frame; frame #1 is due at t={:.3} s. The stream runs on the held session until the effect changes or you leave the lighting page.",
                effect.kind.label(),
                KRAKEN_STREAM_INTERVAL.as_millis(),
                brightness,
                KRAKEN_STREAM_INTERVAL.as_secs_f32()
            ),
        );
    }

    /// Drive the animated-effect stream. Called once per UI frame. When a frame is due, the
    /// effect is rendered from its start time and written as a direct 9-LED frame on the held
    /// session; the frame label in the log carries the stream index and elapsed time.
    /// Returns `Some(message)` when a stream stops because of a session or send failure, so the
    /// caller can show the red error toast. The stream and the held session for that device are
    /// already stopped before this returns; the next push opens a fresh session and works.
    pub fn poll_kraken_stream(&mut self, data: &AppData) -> Option<String> {
        let stream = self.kraken_stream.as_ref()?;
        let now = Instant::now();
        if now < stream.next_due {
            return None;
        }
        let mut stream = self.kraken_stream.take().expect("stream checked above");
        if self.safety.mode() != EngineMode::LiveArmed {
            self.kraken_stream = Some(stream);
            self.stop_kraken_stream("live mode is off");
            return None;
        }
        if let Some(reason) = self.block_reason(Some(&stream.spec), data) {
            self.kraken_stream = Some(stream);
            self.stop_kraken_stream(&format!("writes blocked: {}", reason.label()));
            return None;
        }
        let same_session = self
            .kraken_session
            .as_ref()
            .map(|s| s.device_path() == stream.iface.device_path)
            .unwrap_or(false);
        if !same_session {
            self.kraken_stream = Some(stream);
            self.stop_kraken_stream("the held session is not open for this device");
            return Some("Kraken stream stopped: the held HID session is not open for this device. Push the effect again to restart it.".into());
        }
        let elapsed = stream.started.elapsed().as_secs_f32();
        let n = stream.spec.mesh_zones().clamp(1, 15);
        let frame = crate::core::lighting::quick_frame(&stream.spec, &stream.effect, stream.brightness, elapsed);
        let colors: Vec<Rgb> = (0..n).map(|i| frame.get(i).copied().unwrap_or([0, 0, 0])).collect();
        let flag = k64_wireless_flag(stream.spec.pid);
        let seq = self.k64_next_seq();
        let direct = match k64_direct_frame(seq, flag, &colors) {
            Ok(frame) => frame,
            Err(err) => {
                self.kraken_stream = Some(stream);
                self.stop_kraken_stream(&format!("frame build failed: {err}"));
                return Some(format!("Kraken stream stopped: frame build failed: {err}"));
            }
        };
        stream.frames_sent += 1;
        let label = format!(
            "{STREAM_FRAME_LOG_PREFIX}{} ({}) t={:.3}s",
            stream.frames_sent,
            stream.effect.kind.label(),
            elapsed
        );
        if let Err(err) = self.k64_send(&label, direct, Some(&stream.iface), &stream.spec, data) {
            let iface = stream.iface.clone();
            self.kraken_stream = Some(stream);
            self.stop_kraken_stream(&format!("send failed: {err}"));
            self.k64_reset_session_on_error(Some(&iface));
            return Some(format!("Kraken stream stopped: send failed: {err}. Push the effect again to restart it."));
        }
        // Drop any input report the device sent for this or an earlier direct frame so the
        // HID input queue stays empty for the next read command.
        if let Some(session) = self.kraken_session.as_ref() {
            let _ = session.drain_input();
        }
        // Fixed-rate schedule; if a frame took longer than one interval, resync instead of
        // sending a burst of late frames.
        stream.next_due += KRAKEN_STREAM_INTERVAL;
        if stream.next_due <= now {
            stream.next_due = now + KRAKEN_STREAM_INTERVAL;
        }
        // The main log keeps one compact summary line every few seconds; the full per-frame hex
        // lines are in synapsis-frames.log and cannot rotate errors out of the main log.
        let summary_elapsed = now.duration_since(stream.last_summary_log);
        if summary_elapsed >= STREAM_SUMMARY_INTERVAL {
            let delta_frames = stream.frames_sent.saturating_sub(stream.last_summary_frames);
            let secs = summary_elapsed.as_secs_f32();
            let fps = if secs > 0.0 { delta_frames as f32 / secs } else { 0.0 };
            self.log(
                LogLevel::Info,
                format!(
                    "Kraken stream summary: {} frames total, {delta_frames} in the last {:.1} s ({fps:.1} fps), {} at brightness {}%.",
                    stream.frames_sent, secs, stream.effect.kind.label(), stream.brightness
                ),
            );
            stream.last_summary_log = now;
            stream.last_summary_frames = stream.frames_sent;
        }
        self.kraken_stream = Some(stream);
        None
    }

    /// Repeat the colour frame and static-effect command 1.5 s after the first lighting push
    /// on a new wired session. Called once per UI frame; does nothing when no retry is due.
    pub fn poll_kraken_lighting_retry(&mut self, data: &AppData) {
        let due = match &self.kraken_lighting_retry {
            Some(retry) => retry.due,
            None => return,
        };
        if Instant::now() < due {
            return;
        }
        let Some(retry) = self.kraken_lighting_retry.take() else { return };
        let same_session = self
            .kraken_session
            .as_ref()
            .map(|s| s.device_path() == retry.iface.device_path)
            .unwrap_or(false);
        if !same_session {
            return;
        }
        self.log(
            LogLevel::Info,
            "Kraken lighting retry: repeating the colour frame and static effect after the takeover animation.",
        );
        if let Err(err) = self.k64_send("Kraken direct frame (retry)", retry.frame, Some(&retry.iface), &retry.spec, data) {
            self.log(LogLevel::Warn, format!("Kraken lighting retry failed: {err}"));
            self.k64_reset_session();
            return;
        }
        if let Err(err) = self.k64_send_set_frame(
            "Kraken static effect (retry)",
            retry.effect,
            0xC0,
            Some(&retry.iface),
            &retry.spec,
            data,
        ) {
            self.log(LogLevel::Warn, format!("Kraken lighting retry failed: {err}"));
            self.k64_reset_session();
        }
    }

    fn apply_kraken64_lighting(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let res = self.apply_kraken64_lighting_inner(spec, settings, interface, data);
        if res.is_err() {
            self.k64_reset_session_on_error(interface);
        }
        res
    }

    fn apply_kraken64_lighting_inner(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let lighting = &settings.lighting;
        let effect = &lighting.effect;
        let n = spec.mesh_zones().clamp(1, 15);
        let off = !lighting.enabled || effect.kind == EffectKind::Off;
        // A new lighting push for this device replaces or ends its current stream. A push to
        // another device (for example the dongle) leaves the wired stream running.
        let iface_path = interface.map(|i| i.device_path.as_str());
        self.stop_kraken_stream_for(spec.pid, iface_path, "a new lighting push replaced the effect");
        let colors: Vec<Rgb> = if off {
            vec![[0, 0, 0]; n]
        } else {
            let frame = quick_frame(spec, effect, lighting.brightness, 0.0);
            (0..n).map(|i| frame.get(i).copied().unwrap_or([0, 0, 0])).collect()
        };
        let reports = self.k64_send_color_frame(
            "Kraken direct frame",
            if off { "Kraken static effect (off)" } else { "Kraken static effect" },
            spec,
            &colors,
            interface,
            data,
            255,
        )?;
        if off {
            Ok(format!("Lighting off sent ({reports} reports, 64-byte Kraken frame)."))
        } else {
            let streams = k64_effect_streams(effect.kind)
                && k64_uses_wired_session(spec.pid)
                && self.safety.mode() == EngineMode::LiveArmed;
            if streams {
                self.k64_start_stream(spec, effect, lighting.brightness, interface);
                Ok(format!(
                    "{} effect sent with brightness {}% ({reports} reports, 64-byte Kraken frame). Streaming 25 fps on the held session until the effect changes or you leave the lighting page.",
                    effect.kind.label(),
                    lighting.brightness
                ))
            } else {
                Ok(format!(
                    "{} effect sent with brightness {}% ({reports} reports, 64-byte Kraken frame).",
                    effect.kind.label(),
                    lighting.brightness
                ))
            }
        }
    }

    fn apply_kraken64_colors(
        &mut self,
        spec: &DeviceSpec,
        colors: &[Rgb],
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let iface_path = interface.map(|i| i.device_path.as_str());
        self.stop_kraken_stream_for(spec.pid, iface_path, "a custom colour frame replaced the effect");
        let res: Result<String, String> = (|| {
            let reports = self.k64_send_color_frame(
                "Kraken custom frame",
                "Kraken static effect",
                spec,
                colors,
                interface,
                data,
                255,
            )?;
            Ok(format!(
                "Custom frame sent ({} LEDs, {reports} reports, 64-byte Kraken frame).",
                colors.len().min(15)
            ))
        })();
        if res.is_err() {
            self.k64_reset_session_on_error(interface);
        }
        res
    }

    /// Read the extended-matrix effect arguments and brightness back from the device
    /// (class 0x0F, GET 0x82 / 0x84). Returns (effect arguments, brightness value 0..255).
    fn read_back_extended_lighting(
        &mut self,
        spec: &DeviceSpec,
        l: &openrazer_facts::LightingFacts,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<(Vec<u8>, u8), String> {
        let tx = self.tx_for(spec.pid);
        let eff = self.send_report("Read back effect", get_effect_extended(tx, VARSTORE, l.led_id)?, interface, Some(spec), data)?;
        let bri = self.send_report("Read back brightness", get_brightness_extended(tx, VARSTORE, l.led_id)?, interface, Some(spec), data)?;
        let args = eff.response_args().to_vec();
        if args.get(2).is_none() {
            return Err(format!("{} effect read-back reply was too short.", spec.name));
        }
        let b = bri
            .response_args()
            .get(2)
            .copied()
            .ok_or_else(|| format!("{} brightness read-back reply was too short.", spec.name))?;
        Ok((args, b))
    }

    /// Verify an Ornata V3 lighting write by reading the effect arguments and brightness back.
    /// The effect reply is compared byte for byte with the arguments that were sent (varstore,
    /// LED, effect id, Static colours, Wave direction, Breathing colours), so a change the
    /// keyboard ignored is caught even when the effect id stayed the same. Only the values
    /// given as Some are compared. A write the keyboard acknowledged but did not apply is an
    /// error, not a success. Live test on a real Ornata V3: writes applied and read back
    /// correctly, also while the Razer Synapse services were running; a keyboard left in a
    /// stuck state (acknowledges writes, applies none) recovered after its USB device was
    /// restarted, which is the same reset as unplugging and replugging it.
    fn verify_ornata_lighting(
        &mut self,
        spec: &DeviceSpec,
        l: &openrazer_facts::LightingFacts,
        want_effect: Option<&EffectSpec>,
        want_value: Option<u8>,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let (got_args, got_value) = self.read_back_extended_lighting(spec, l, interface, data)?;
        let got_id = got_args.get(2).copied().unwrap_or(0xFF);
        let expected_args = want_effect.map(|e| extended_effect_args_for(spec, VARSTORE, l.led_id, e));
        let bad_effect = match &expected_args {
            Some(exp) => !ornata_effect_matches(exp, &got_args),
            None => false,
        };
        let bad_value = want_value.map(|w| w != got_value).unwrap_or(false);
        let effect_name = |id: u8| -> String {
            match id {
                0x00 => "Off".to_string(),
                0x01 => "Static".to_string(),
                0x02 => "Breathing".to_string(),
                0x03 => "Spectrum".to_string(),
                0x04 => "Wave".to_string(),
                other => format!("effect 0x{other:02X}"),
            }
        };
        let pct = |v: u8| -> u8 { ((v as u16 * 100 + 127) / 255) as u8 };
        let got_text = match (want_effect.is_some(), want_value.is_some()) {
            (true, true) => format!("{} at {}% brightness", effect_name(got_id), pct(got_value)),
            (true, false) => effect_name(got_id),
            _ => format!("{}% brightness", pct(got_value)),
        };
        if bad_effect || bad_value {
            let want_id = expected_args.as_ref().and_then(|a| a.get(2).copied());
            let want_text = match (want_id, want_value) {
                (Some(e), Some(v)) => format!("{} at {}% brightness", effect_name(e), pct(v)),
                (Some(e), None) => effect_name(e),
                (None, Some(v)) => format!("{}% brightness", pct(v)),
                (None, None) => String::new(),
            };
            // Same effect id but different bytes (a colour or wave direction the keyboard
            // ignored): show both argument lists so the mismatch is visible.
            let bytes_note = match &expected_args {
                Some(exp) if bad_effect && want_id == Some(got_id) => {
                    format!(" (effect bytes read back {}, sent {})", hex_args(&got_args), hex_args(exp))
                }
                _ => String::new(),
            };
            let msg = format!(
                "{} acknowledged the write, but did not apply it: read-back reports {} instead of {}{}. Unplug the keyboard's USB cable and plug it back in to reset its lighting controller, then try again.",
                spec.name, got_text, want_text, bytes_note
            );
            self.log(LogLevel::Warn, msg.clone());
            return Err(msg);
        }
        Ok(format!("Read-back confirms {got_text}."))
    }

    /// Push the active lighting effect, custom frames for software effects, and brightness.
    pub fn apply_lighting(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let kb_mouse = is_keyboard_or_mouse(spec);
        if kb_mouse {
            let l = confirmed_lighting(spec)?;
            let _ = l;
        } else if !spec.capabilities.lighting {
            return Err(format!("{} has no Chroma lighting capability in the catalog.", spec.name));
        }
        if let Some(reason) = self.block_reason(Some(spec), data) {
            if self.safety.mode() == EngineMode::LiveArmed {
                self.log(LogLevel::Warn, format!("Lighting write blocked: {}", reason.label()));
                return Err(reason.label());
            }
        }
        if k64_pid_supported(spec.pid) {
            return self.apply_kraken64_lighting(spec, settings, interface, data);
        }
        let tx = self.tx_for(spec.pid);
        let lighting = &settings.lighting;
        let effect = &lighting.effect;
        let mut sent = 0usize;

        if kb_mouse {
            // Facts path: send only commands that OpenRazer lists for this exact model.
            let f = device_facts(spec).ok_or_else(|| format!("No public OpenRazer lighting facts for {} in this build. Nothing was sent.", spec.name))?;
            let l = confirmed_lighting(spec)?;
            if !lighting.enabled || effect.kind == EffectKind::Off {
                if f.effects & openrazer_facts::FX_OFF == 0 {
                    return Err(format!("OpenRazer lists no lighting-off command for {}. No lighting command was sent.", spec.name));
                }
                let off = EffectSpec::preset(EffectKind::Off);
                let report = if l.extended {
                    set_effect_extended_for(spec, tx, VARSTORE, l.led_id, &off)?
                } else {
                    set_effect_standard(tx, &off)?
                };
                self.send_report("Lighting off", report, interface, Some(spec), data)?;
                sent += 1;
                if self.safety.mode() == EngineMode::LiveArmed && is_ornata_v3(spec) {
                    let rb = self.verify_ornata_lighting(spec, &l, Some(&off), None, interface, data)?;
                    return Ok(format!("Lighting off sent ({sent} report). {rb}"));
                }
                return Ok(format!("Lighting off sent ({sent} report)."));
            }
            let software_effect = effect.kind.is_software_rendered();
            let required = effect_bit(effect.kind);
            if f.effects & required == 0 {
                return Err(if software_effect {
                    format!("OpenRazer lists no static base colour command for software effects on {}. No lighting command was sent.", spec.name)
                } else {
                    format!("OpenRazer lists no {} effect command for {}. No lighting command was sent.", effect.kind.label(), spec.name)
                });
            }
            let (label, chosen) = if software_effect {
                // Per-key frames are not sent: use the effect's first colour as a static base.
                let base = EffectSpec {
                    kind: EffectKind::Static,
                    params: EffectParams {
                        color1: effect.params.color1,
                        ..effect.params.clone()
                    },
                };
                ("Static base for software effect", base)
            } else if l.extended {
                ("Extended matrix effect", effect.clone())
            } else {
                ("Standard matrix effect", effect.clone())
            };
            let report = if l.extended {
                set_effect_extended_for(spec, tx, VARSTORE, l.led_id, &chosen)?
            } else {
                set_effect_standard(tx, &chosen)?
            };
            self.send_report(label, report, interface, Some(spec), data)?;
            sent += 1;
            let value = ((lighting.brightness as u16 * 255) / 100).min(255) as u8;
            let brightness_report = if l.extended {
                set_brightness_extended(tx, VARSTORE, l.led_id, value)?
            } else {
                set_brightness_standard(tx, VARSTORE, BACKLIGHT_LED, value)?
            };
            self.send_report("Set brightness", brightness_report, interface, Some(spec), data)?;
            sent += 1;
            // Ornata V3: confirm the write by reading effect and brightness back; a write the
            // keyboard did not apply is reported as an error, never as success.
            let verified = if self.safety.mode() == EngineMode::LiveArmed && is_ornata_v3(spec) {
                Some(self.verify_ornata_lighting(spec, &l, Some(&chosen), Some(value), interface, data)?)
            } else {
                None
            };
            let suffix = verified.map(|v| format!(" {v}")).unwrap_or_default();
            return Ok(if software_effect {
                format!(
                    "{}: per-key frames are not sent to {}. Static base colour sent with brightness {}% ({sent} reports).{suffix}",
                    effect.kind.label(),
                    spec.name,
                    lighting.brightness
                )
            } else {
                format!("{} effect sent with brightness {}% ({sent} reports).{suffix}", effect.kind.label(), lighting.brightness)
            });
        }

        // Other categories (headsets, mousepads, accessories) keep the catalog path.
        let (var_store, led_id) = extended_target(spec);
        let use_extended = uses_extended_matrix(spec);

        if !lighting.enabled || effect.kind == EffectKind::Off {
            let report = if use_extended {
                set_effect_extended_for(spec, tx, var_store, led_id, &EffectSpec::preset(EffectKind::Off))?
            } else {
                set_effect_standard(tx, &EffectSpec::preset(EffectKind::Off))?
            };
            self.send_report("Lighting off", report, interface, Some(spec), data)?;
            sent += 1;
            return Ok(format!("Lighting off sent ({sent} report)."));
        }

        let software_effect = effect.kind.is_software_rendered();
        if software_effect || !use_extended {
            if software_effect && use_extended {
                self.send_report(
                    "Select custom frame effect",
                    set_effect_extended_for(spec, tx, 0, 0, effect)?,
                    interface,
                    Some(spec),
                    data,
                )?;
                let frame = quick_frame(spec, effect, 100, 0.0);
                let reports = custom_frame_reports(tx, spec, &frame)?;
                sent += 1;
                for (i, report) in reports.into_iter().enumerate() {
                    self.send_report(&format!("Custom frame row {i}"), report, interface, Some(spec), data)?;
                    sent += 1;
                }
            } else if software_effect {
                // Non per-key layouts get a static base colour from the custom effect.
                let base = EffectSpec {
                    kind: EffectKind::Static,
                    params: EffectParams {
                        color1: effect.params.color1,
                        ..effect.params.clone()
                    },
                };
                let report = if use_extended {
                    set_effect_extended_for(spec, tx, var_store, led_id, &base)?
                } else {
                    set_effect_standard(tx, &base)?
                };
                self.send_report("Static base for software effect", report, interface, Some(spec), data)?;
                sent += 1;
            } else {
                self.send_report("Standard matrix effect", set_effect_standard(tx, effect)?, interface, Some(spec), data)?;
                sent += 1;
            }
        } else {
            self.send_report("Extended matrix effect", set_effect_extended_for(spec, tx, var_store, led_id, effect)?, interface, Some(spec), data)?;
            sent += 1;
        }

        let value = ((lighting.brightness as u16 * 255) / 100).min(255) as u8;
        let brightness_report = if use_extended {
            set_brightness_extended(tx, var_store, led_id, value)?
        } else {
            set_brightness_standard(tx, VARSTORE, BACKLIGHT_LED, value)?
        };
        self.send_report("Set brightness", brightness_report, interface, Some(spec), data)?;
        sent += 1;
        Ok(format!(
            "{} effect sent with brightness {}% ({sent} reports).",
            effect.kind.label(),
            lighting.brightness
        ))
    }

    fn live_blocked(&mut self, spec: &DeviceSpec, data: &AppData, label: &str) -> Result<(), String> {
        if self.safety.mode() == EngineMode::LiveArmed {
            if let Some(reason) = self.block_reason(Some(spec), data) {
                self.log(LogLevel::Warn, format!("{label} blocked: {}", reason.label()));
                return Err(reason.label());
            }
        }
        Ok(())
    }

    /// Push an arbitrary LED frame as custom-frame reports (software-rendered looks).
    pub fn apply_custom_colors(
        &mut self,
        spec: &DeviceSpec,
        colors: &[Rgb],
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if !spec.capabilities.lighting {
            return Err(format!("{} has no Chroma lighting capability in the catalog.", spec.name));
        }
        if colors.is_empty() {
            return Err("No LED colours to send.".into());
        }
        self.live_blocked(spec, data, "Custom frame")?;
        if k64_pid_supported(spec.pid) {
            return self.apply_kraken64_colors(spec, colors, interface, data);
        }
        if is_keyboard_or_mouse(spec) {
            return Err(format!(
                "Per-key custom frames are not sent to {} in this build: the preview grid is not the model's real key map. Nothing was sent.",
                spec.name
            ));
        }
        let tx = self.tx_for(spec.pid);
        let (var_store, led_id) = extended_target(spec);
        let mut sent = 0usize;
        if uses_extended_matrix(spec) {
            let select = RazerReport::request(tx, 0x0F, 0x02, &[0x00, 0x00, 0x08])?;
            self.send_report("Select custom frame effect", select, interface, Some(spec), data)?;
            sent += 1;
        }
        let reports = custom_frame_reports(tx, spec, colors)?;
        let mut rows = 0usize;
        for report in reports {
            self.send_report(&format!("Custom frame {rows}"), report, interface, Some(spec), data)?;
            sent += 1;
            rows += 1;
        }
        let brightness = if uses_extended_matrix(spec) {
            set_brightness_extended(tx, var_store, led_id, 255)?
        } else {
            set_brightness_standard(tx, VARSTORE, BACKLIGHT_LED, 255)?
        };
        self.send_report("Set brightness", brightness, interface, Some(spec), data)?;
        sent += 1;
        Ok(format!("Custom frame sent ({} LEDs, {sent} reports).", colors.len()))
    }

    /// Composite the Chroma Studio stack and push it as custom frames.
    pub fn apply_studio(
        &mut self,
        spec: &DeviceSpec,
        studio: &Studio,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        self.apply_studio_at(spec, studio, 0.0, interface, data)
    }

    /// Push the composite Studio frame rendered at `time` seconds (used by the Studio
    /// playback range). Same confirmed custom-frame path as a static frame.
    pub fn apply_studio_at(
        &mut self,
        spec: &DeviceSpec,
        studio: &Studio,
        time: f32,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        let frame = crate::core::lighting::studio_frame(studio, spec, time);
        let msg = self.apply_custom_colors(spec, &frame, interface, data)?;
        Ok(format!("Studio frame at {time:.2} s: {msg}"))
    }

    /// Push one live LED frame on the held wired Kraken V4 session (direct 64-byte frame
    /// only, no takeover retry). Used by the Chroma Visualizer for audio-reactive frames.
    /// Returns the number of HID reports sent for this frame.
    pub fn stream_kraken_frame(
        &mut self,
        spec: &DeviceSpec,
        colors: &[Rgb],
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<usize, String> {
        if !k64_pid_supported(spec.pid) {
            return Err(format!(
                "{} is not a Kraken V4 model; the visualizer streams only to the wired Kraken V4.",
                spec.name
            ));
        }
        if !k64_uses_wired_session(spec.pid) {
            return Err("The wireless dongle does not take live streamed frames; connect the USB cable to the Kraken V4.".into());
        }
        self.live_blocked(spec, data, "Visualizer frame")?;
        let Some(iface) = interface else {
            return Err("No HID interface selected for the headset.".into());
        };
        let mut reports = 0usize;
        if self.k64_lighting_needs_arm(spec, Some(iface)) {
            reports += self.k64_arm_lighting(spec, Some(iface), data, 255)?;
        }
        let seq = self.k64_next_seq();
        let direct = k64_direct_frame(seq, 0, colors)?;
        self.k64_send("Visualizer frame", direct, Some(iface), spec, data)?;
        reports += 1;
        Ok(reports)
    }

    pub fn apply_brightness(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if k64_pid_supported(spec.pid) {
            self.live_blocked(spec, data, "Brightness")?;
            // A brightness push ends this device's active animation stream; push the effect
            // again to stream it at the new brightness.
            let iface_path = interface.map(|i| i.device_path.as_str());
            self.stop_kraken_stream_for(spec.pid, iface_path, "brightness changed");
            let value = ((settings.lighting.brightness as u16 * 255) / 100).min(255) as u8;
            let res: Result<String, String> = (|| {
                if self.k64_lighting_needs_arm(spec, interface) {
                    self.k64_arm_lighting(spec, interface, data, value)?;
                } else {
                    let seq = self.k64_next_seq();
                    let frame = k64_brightness_frame(seq, k64_wireless_flag(spec.pid), value);
                    self.k64_send_set_frame("Kraken brightness", frame, 0xC1, interface, spec, data)?;
                }
                if k64_uses_wired_session(spec.pid) {
                    // A brightness-only push replaces any pending colour frame repeat.
                    self.kraken_lighting_retry = None;
                }
                Ok(format!("Brightness {}% queued.", settings.lighting.brightness))
            })();
            if res.is_err() {
                self.k64_reset_session_on_error(interface);
            }
            return res;
        }
        let value = ((settings.lighting.brightness as u16 * 255) / 100).min(255) as u8;
        if is_keyboard_or_mouse(spec) {
            let l = confirmed_lighting(spec)?;
            let tx = self.tx_for(spec.pid);
            let report = if l.extended {
                set_brightness_extended(tx, VARSTORE, l.led_id, value)?
            } else {
                set_brightness_standard(tx, VARSTORE, BACKLIGHT_LED, value)?
            };
            self.send_report("Set brightness", report, interface, Some(spec), data)?;
            if self.safety.mode() == EngineMode::LiveArmed && is_ornata_v3(spec) {
                let rb = self.verify_ornata_lighting(spec, &l, None, Some(value), interface, data)?;
                return Ok(format!("Brightness {}% queued. {rb}", settings.lighting.brightness));
            }
            return Ok(format!("Brightness {}% queued.", settings.lighting.brightness));
        }
        let tx = self.tx_for(spec.pid);
        let (var_store, led_id) = extended_target(spec);
        let report = if uses_extended_matrix(spec) {
            set_brightness_extended(tx, var_store, led_id, value)?
        } else {
            set_brightness_standard(tx, VARSTORE, BACKLIGHT_LED, value)?
        };
        self.send_report("Set brightness", report, interface, Some(spec), data)?;
        Ok(format!("Brightness {}% queued.", settings.lighting.brightness))
    }

    /// Set only the Kraken V4 EQ preset and read that value back.
    pub fn set_kraken64_eq_preset(&mut self, spec: &DeviceSpec, value: u8, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        let label = match value { K64_EQ_GAME => "Kraken EQ preset Game", K64_EQ_MUSIC => "Kraken EQ preset Music", K64_EQ_MOVIE => "Kraken EQ preset Movie", K64_EQ_CUSTOM => "Kraken EQ preset Custom", _ => "Kraken EQ preset" };
        self.k64_set_value(label, K64_CMD_SET_EQ_PRESET, value, interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read EQ preset", K64_CMD_GET_EQ_PRESET, interface, spec, data)?;
            if rb.first().copied() != Some(value) {
                return Err(format!("EQ preset read-back mismatch: read {:?}, expected 0x{value:02X}.", rb.first()));
            }
        }
        Ok(format!("EQ preset 0x{value:02X} sent and read back."))
    }

    /// Set only the Kraken V4 custom 10-band EQ (selects Custom, sends the curve) and reads both back.
    pub fn set_kraken64_eq_bands(&mut self, spec: &DeviceSpec, bands: [i8; 10], interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        self.k64_set_value("Kraken EQ preset Custom", K64_CMD_SET_EQ_PRESET, K64_EQ_CUSTOM, interface, spec, data)?;
        let seq = self.k64_next_seq();
        let frame = k64_eq_frame(seq, k64_wireless_flag(spec.pid), &bands);
        self.k64_send_set_frame("Kraken custom EQ", frame, K64_CMD_EDIT_EQ, interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let preset = self.k64_query("Kraken read EQ preset", K64_CMD_GET_EQ_PRESET, interface, spec, data)?;
            if preset.first().copied() != Some(K64_EQ_CUSTOM) {
                return Err(format!("EQ preset read-back mismatch after custom curve: read {:?}, expected 0xFF.", preset.first()));
            }
            let raw = self.k64_query("Kraken read EQ bands", K64_CMD_GET_EQ_BANDS, interface, spec, data)?;
            let got = k64_decode_eq_bands(&raw).ok_or_else(|| "EQ band read-back returned a short reply.".to_string())?;
            let want: [f32; 10] = std::array::from_fn(|i| bands[i] as f32);
            if !got.iter().zip(want.iter()).all(|(a, b)| (a - b).abs() < 0.01) {
                return Err(format!("EQ band read-back mismatch: read {got:?}, expected {want:?}."));
            }
        }
        Ok("Custom EQ curve sent and read back.".into())
    }

    pub fn set_kraken64_game_chat(&mut self, spec: &DeviceSpec, balance: u8, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        let balance = balance.min(20);
        self.k64_set_value("Kraken game/chat balance", K64_CMD_SET_GAME_CHAT, balance, interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read game/chat balance", K64_CMD_GET_GAME_CHAT, interface, spec, data)?;
            if rb.first().map(|b| (*b).min(20)) != Some(balance) {
                return Err(format!("Game/chat balance read-back mismatch: read {:?}, expected {balance}.", rb.first()));
            }
        }
        Ok(format!("Game/chat balance {balance}/20 sent and read back."))
    }

    pub fn set_kraken64_mic_eq(&mut self, spec: &DeviceSpec, code: u8, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        self.k64_set_value("Kraken mic EQ preset", K64_CMD_SET_MIC_EQ, code, interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read mic EQ preset", K64_CMD_GET_MIC_EQ, interface, spec, data)?;
            if rb.first().copied() != Some(code) {
                return Err(format!("Mic EQ read-back mismatch: read {:?}, expected 0x{code:02X}.", rb.first()));
            }
        }
        Ok(format!("Mic EQ preset 0x{code:02X} sent and read back."))
    }

    pub fn set_kraken64_sidetone_enable(&mut self, spec: &DeviceSpec, on: bool, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        self.k64_set_value("Kraken sidetone enable", K64_CMD_SET_SIDETONE_ENABLE, u8::from(on), interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read sidetone enable", K64_CMD_GET_SIDETONE_ENABLE, interface, spec, data)?;
            if rb.first().map(|b| *b != 0) != Some(on) {
                return Err(format!("Sidetone enable read-back mismatch: read {:?}, expected {on}.", rb.first()));
            }
        }
        Ok(format!("Sidetone {} sent and read back.", if on { "on" } else { "off" }))
    }

    pub fn set_kraken64_sidetone_level(&mut self, spec: &DeviceSpec, percent: u8, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        let level = ((percent.min(100) as u16 * 15 + 50) / 100) as u8;
        self.k64_set_value("Kraken sidetone level", K64_CMD_SET_SIDETONE_LEVEL, level, interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read sidetone level", K64_CMD_GET_SIDETONE_LEVEL, interface, spec, data)?;
            if rb.first().map(|b| (*b).min(15)) != Some(level) {
                return Err(format!("Sidetone level read-back mismatch: read {:?}, expected {level}.", rb.first()));
            }
        }
        Ok(format!("Sidetone level {level}/15 sent and read back."))
    }

    pub fn set_kraken64_mic_mute(&mut self, spec: &DeviceSpec, muted: bool, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        self.k64_set_value("Kraken headset mic mute", K64_CMD_SET_MIC_MUTE, u8::from(muted), interface, spec, data)?;
        if self.safety.mode() == EngineMode::LiveArmed {
            let rb = self.k64_query("Kraken read headset mic mute", K64_CMD_GET_MIC_MUTE, interface, spec, data)?;
            if rb.first().map(|b| *b == 1) != Some(muted) {
                return Err(format!("Headset mic mute read-back mismatch: read {:?}, expected {muted}.", rb.first()));
            }
        }
        Ok(format!("Headset mic mute {} sent and read back.", if muted { "on" } else { "off" }))
    }

    /// Send only the lighting effect (no brightness command). Used when the effect or the
    /// lighting on/off state changes; a brightness-only change uses `apply_brightness`.
    pub fn apply_lighting_effect(&mut self, spec: &DeviceSpec, settings: &DeviceSettings, interface: Option<&HidInterface>, data: &AppData) -> Result<String, String> {
        let kb_mouse = is_keyboard_or_mouse(spec);
        if kb_mouse {
            confirmed_lighting(spec)?;
        } else if !spec.capabilities.lighting {
            return Err(format!("{} has no Chroma lighting capability in the catalog.", spec.name));
        }
        if self.safety.mode() == EngineMode::LiveArmed {
            if let Some(reason) = self.block_reason(Some(spec), data) {
                return Err(reason.label());
            }
        }
        let lighting = &settings.lighting;
        let effect = &lighting.effect;
        let off = !lighting.enabled || effect.kind == EffectKind::Off;
        if k64_pid_supported(spec.pid) {
            let iface_path = interface.map(|i| i.device_path.as_str());
            self.stop_kraken_stream_for(spec.pid, iface_path, "the effect changed");
            let n = spec.mesh_zones().clamp(1, 15);
            let colors: Vec<Rgb> = if off { vec![[0, 0, 0]; n] } else { let frame = quick_frame(spec, effect, lighting.brightness, 0.0); (0..n).map(|i| frame.get(i).copied().unwrap_or([0, 0, 0])).collect() };
            let res: Result<String, String> = (|| {
                let reports = self.k64_send_color_frame("Kraken direct frame", if off { "Kraken static effect (off)" } else { "Kraken static effect" }, spec, &colors, interface, data, 255)?;
                if off {
                    return Ok(format!("Lighting off sent ({reports} reports); brightness was not changed."));
                }
                let streams = k64_effect_streams(effect.kind) && k64_uses_wired_session(spec.pid) && self.safety.mode() == EngineMode::LiveArmed;
                if streams {
                    self.k64_start_stream(spec, effect, lighting.brightness, interface);
                    Ok(format!("{} effect sent ({reports} reports); streaming on the held session. Brightness was not changed.", effect.kind.label()))
                } else {
                    Ok(format!("{} effect sent ({reports} reports); brightness was not changed.", effect.kind.label()))
                }
            })();
            if res.is_err() {
                self.k64_reset_session_on_error(interface);
            }
            return res;
        }
        let tx = self.tx_for(spec.pid);
        let mut sent = 0usize;
        if kb_mouse {
            let f = device_facts(spec).ok_or_else(|| format!("No public OpenRazer lighting facts for {} in this build. Nothing was sent.", spec.name))?;
            let l = confirmed_lighting(spec)?;
            if off {
                if f.effects & openrazer_facts::FX_OFF == 0 {
                    return Err(format!("OpenRazer lists no lighting-off command for {}. No lighting command was sent.", spec.name));
                }
                let off_spec = EffectSpec::preset(EffectKind::Off);
                let report = if l.extended { set_effect_extended_for(spec, tx, VARSTORE, l.led_id, &off_spec)? } else { set_effect_standard(tx, &off_spec)? };
                self.send_report("Lighting off", report, interface, Some(spec), data)?;
                if self.safety.mode() == EngineMode::LiveArmed && is_ornata_v3(spec) {
                    let rb = self.verify_ornata_lighting(spec, &l, Some(&off_spec), None, interface, data)?;
                    return Ok(format!("Lighting off sent (1 report); brightness was not changed. {rb}"));
                }
                return Ok("Lighting off sent (1 report); brightness was not changed.".into());
            }
            let software_effect = effect.kind.is_software_rendered();
            let required = effect_bit(effect.kind);
            if f.effects & required == 0 {
                return Err(if software_effect {
                    format!("OpenRazer lists no static base colour command for software effects on {}. No lighting command was sent.", spec.name)
                } else {
                    format!("OpenRazer lists no {} effect command for {}. No lighting command was sent.", effect.kind.label(), spec.name)
                });
            }
            let (label, chosen) = if software_effect {
                let base = EffectSpec { kind: EffectKind::Static, params: EffectParams { color1: effect.params.color1, ..effect.params.clone() } };
                ("Static base for software effect", base)
            } else if l.extended { ("Extended matrix effect", effect.clone()) } else { ("Standard matrix effect", effect.clone()) };
            let report = if l.extended { set_effect_extended_for(spec, tx, VARSTORE, l.led_id, &chosen)? } else { set_effect_standard(tx, &chosen)? };
            self.send_report(label, report, interface, Some(spec), data)?;
            sent += 1;
            if self.safety.mode() == EngineMode::LiveArmed && is_ornata_v3(spec) {
                let rb = self.verify_ornata_lighting(spec, &l, Some(&chosen), None, interface, data)?;
                return Ok(format!("{} effect sent ({sent} report); brightness was not changed. {rb}", effect.kind.label()));
            }
            return Ok(format!("{} effect sent ({sent} report); brightness was not changed.", effect.kind.label()));
        }
        let (var_store, led_id) = extended_target(spec);
        let use_extended = uses_extended_matrix(spec);
        if off {
            let report = if use_extended { set_effect_extended_for(spec, tx, var_store, led_id, &EffectSpec::preset(EffectKind::Off))? } else { set_effect_standard(tx, &EffectSpec::preset(EffectKind::Off))? };
            self.send_report("Lighting off", report, interface, Some(spec), data)?;
            return Ok("Lighting off sent (1 report); brightness was not changed.".into());
        }
        let software_effect = effect.kind.is_software_rendered();
        if software_effect || !use_extended {
            if software_effect && use_extended {
                self.send_report("Select custom frame effect", set_effect_extended_for(spec, tx, 0, 0, effect)?, interface, Some(spec), data)?;
                let frame = quick_frame(spec, effect, 100, 0.0);
                for (i, report) in custom_frame_reports(tx, spec, &frame)?.into_iter().enumerate() {
                    self.send_report(&format!("Custom frame row {i}"), report, interface, Some(spec), data)?;
                    sent += 1;
                }
                sent += 1;
            } else if software_effect {
                let base = EffectSpec { kind: EffectKind::Static, params: EffectParams { color1: effect.params.color1, ..effect.params.clone() } };
                let report = if use_extended { set_effect_extended_for(spec, tx, var_store, led_id, &base)? } else { set_effect_standard(tx, &base)? };
                self.send_report("Static base for software effect", report, interface, Some(spec), data)?;
                sent += 1;
            } else {
                self.send_report("Standard matrix effect", set_effect_standard(tx, effect)?, interface, Some(spec), data)?;
                sent += 1;
            }
        } else {
            self.send_report("Extended matrix effect", set_effect_extended_for(spec, tx, var_store, led_id, effect)?, interface, Some(spec), data)?;
            sent += 1;
        }
        Ok(format!("{} effect sent ({sent} reports); brightness was not changed.", effect.kind.label()))
    }

    /// Send only the performance fields selected by the flags. Each field uses its own report
    /// and its own validation, so one changed setting never rewrites another setting.
    pub fn apply_performance_part(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
        do_dpi: bool,
        do_polling: bool,
        do_idle: bool,
        do_low_battery: bool,
    ) -> Result<String, String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 performance fields stay in the profile. This build sends no DPI, polling or power wire commands to it.".into());
        }
        let caps = &spec.capabilities;
        let perf = &settings.performance;
        let kb_mouse = is_keyboard_or_mouse(spec);
        let facts = if kb_mouse {
            match device_facts(spec) {
                Some(f) => Some(f),
                None => return Err(format!("No public OpenRazer performance facts for {} in this build. Nothing was sent.", spec.name)),
            }
        } else { None };
        if do_polling {
            if let Some(pf) = facts.and_then(|f| f.poll) {
                let _ = pf;
                let hz = perf.polling_rate;
                if !facts.map(|f| f.poll_rates.contains(&hz)).unwrap_or(false) {
                    let rates = facts.map(|f| f.poll_rates.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                    return Err(format!("{} Hz is not a polling rate that OpenRazer lists for {} (listed: {} Hz). Nothing was sent.", hz, spec.name, rates));
                }
            }
        }
        let mut sent = 0usize;
        let mut parts: Vec<String> = Vec::new();
        let dpi_ok = do_dpi && caps.dpi && (!kb_mouse || facts.map(|f| f.dpi).unwrap_or(false));
        if dpi_ok {
            let tx = self.dpi_tx_for(spec);
            let dpi_max = facts.map(|f| f.dpi_max as u32).filter(|m| *m >= 100).unwrap_or(50_000);
            let stages: Vec<u32> = if perf.dpi_stages.is_empty() { vec![800, 1600, 3200].into_iter().map(|d| d.min(dpi_max)).collect() } else { perf.dpi_stages.iter().map(|d| (*d).clamp(100, dpi_max)).collect() };
            let active_idx = perf.active_dpi_stage.min(stages.len() - 1);
            let active = stages[active_idx];
            let stages_ok = !kb_mouse || facts.map(|f| f.dpi_stages).unwrap_or(false);
            if stages_ok {
                self.send_report("Set DPI stages", set_dpi_stages(tx, VARSTORE, active_idx as u8 + 1, &stages)?, interface, Some(spec), data)?;
                sent += 1;
            }
            self.send_report("Set DPI", set_dpi(tx, VARSTORE, active as u16, active as u16)?, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("DPI {active} ({} stages)", stages.len()));
        }
        if do_polling {
            if let Some(pf) = facts.and_then(|f| f.poll) {
                let hz = perf.polling_rate;
                let tx = self.poll_tx_for(spec);
                let report = if pf.high { set_high_polling_rate(tx, hz)? } else { set_polling_rate(tx, hz)? };
                self.send_report("Set polling rate", report, interface, Some(spec), data)?;
                sent += 1;
                parts.push(format!("polling {hz} Hz"));
            } else if !kb_mouse && !caps.polling_rates.is_empty() {
                let tx = self.tx_for(spec.pid);
                let hz = perf.polling_rate;
                let report = if uses_high_polling(spec) { set_high_polling_rate(tx, hz)? } else { set_polling_rate(tx, hz)? };
                self.send_report("Set polling rate", report, interface, Some(spec), data)?;
                sent += 1;
                parts.push(format!("polling {hz} Hz"));
            }
        }
        let idle_ok = do_idle && if kb_mouse { facts.map(|f| f.idle_time).unwrap_or(false) } else { caps.wireless };
        if idle_ok {
            let tx = self.tx_for(spec.pid);
            self.send_report("Set idle time", set_idle_time(tx, perf.sleep_minutes.max(1) * 60)?, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("idle {} min", perf.sleep_minutes.max(1)));
        }
        let low_ok = do_low_battery && if kb_mouse { facts.map(|f| f.low_battery).unwrap_or(false) } else { caps.battery };
        if low_ok {
            let tx = self.tx_for(spec.pid);
            self.send_report("Set low battery threshold", set_low_battery_threshold(tx, perf.low_battery_threshold)?, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("low battery {}%", perf.low_battery_threshold));
        }
        if sent == 0 {
            return Err("This setting has no bus-writable command for this device.".into());
        }
        Ok(format!("Sent {} ({sent} report(s)).", parts.join(", ")))
    }

    /// Push DPI, polling rate and power changes. Other switches are stored per profile.
    pub fn apply_performance(
        &mut self,
        spec: &DeviceSpec,
        settings: &DeviceSettings,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 performance fields stay in the profile. This build sends no DPI, polling or power wire commands to it.".into());
        }
        let caps = &spec.capabilities;
        let perf = &settings.performance;
        let kb_mouse = is_keyboard_or_mouse(spec);
        let facts = if kb_mouse {
            match device_facts(spec) {
                Some(f) => Some(f),
                None => return Err(format!("No public OpenRazer performance facts for {} in this build. Nothing was sent.", spec.name)),
            }
        } else {
            None
        };
        // Validate the polling rate before any report leaves the app.
        if let Some(pf) = facts.and_then(|f| f.poll) {
            let hz = perf.polling_rate;
            let listed = facts.map(|f| f.poll_rates.contains(&hz)).unwrap_or(false);
            if !listed {
                let rates = facts
                    .map(|f| f.poll_rates.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                return Err(format!(
                    "{} Hz is not a polling rate that OpenRazer lists for {} (listed: {} Hz). Nothing was sent.",
                    hz, spec.name, rates
                ));
            }
            let _ = pf;
        }
        let mut sent = 0usize;
        let mut parts: Vec<String> = Vec::new();

        let dpi_ok = caps.dpi && (!kb_mouse || facts.map(|f| f.dpi).unwrap_or(false));
        if dpi_ok {
            let tx = self.dpi_tx_for(spec);
            let dpi_max = facts.map(|f| f.dpi_max as u32).filter(|m| *m >= 100).unwrap_or(50_000);
            let stages: Vec<u32> = if perf.dpi_stages.is_empty() {
                vec![800, 1600, 3200].into_iter().map(|d| d.min(dpi_max)).collect()
            } else {
                perf.dpi_stages.iter().map(|d| (*d).clamp(100, dpi_max)).collect()
            };
            let active_idx = perf.active_dpi_stage.min(stages.len() - 1);
            let active = stages[active_idx];
            let stages_ok = !kb_mouse || facts.map(|f| f.dpi_stages).unwrap_or(false);
            // Published facts: DPI writes use the active variable store, and the DPI-stages
            // command takes the active stage as a 1-based number (1 = first stage).
            if stages_ok {
                self.send_report(
                    "Set DPI stages",
                    set_dpi_stages(tx, VARSTORE, active_idx as u8 + 1, &stages)?,
                    interface,
                    Some(spec),
                    data,
                )?;
                sent += 1;
            }
            self.send_report("Set DPI", set_dpi(tx, VARSTORE, active as u16, active as u16)?, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("DPI {active} ({} stages)", stages.len()));
        }

        if let Some(pf) = facts.and_then(|f| f.poll) {
            let hz = perf.polling_rate;
            let tx = self.poll_tx_for(spec);
            let report = if pf.high {
                set_high_polling_rate(tx, hz)?
            } else {
                set_polling_rate(tx, hz)?
            };
            self.send_report("Set polling rate", report, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("polling {hz} Hz"));
        } else if !kb_mouse && !caps.polling_rates.is_empty() {
            let tx = self.tx_for(spec.pid);
            let hz = perf.polling_rate;
            let report = if uses_high_polling(spec) {
                set_high_polling_rate(tx, hz)?
            } else {
                set_polling_rate(tx, hz)?
            };
            self.send_report("Set polling rate", report, interface, Some(spec), data)?;
            sent += 1;
            parts.push(format!("polling {hz} Hz"));
        }

        let idle_ok = if kb_mouse { facts.map(|f| f.idle_time).unwrap_or(false) } else { caps.wireless };
        let low_ok = if kb_mouse { facts.map(|f| f.low_battery).unwrap_or(false) } else { caps.battery };
        if idle_ok {
            let tx = self.tx_for(spec.pid);
            self.send_report(
                "Set idle time",
                set_idle_time(tx, perf.sleep_minutes.max(1) * 60)?,
                interface,
                Some(spec),
                data,
            )?;
            sent += 1;
            if low_ok {
                self.send_report(
                    "Set low battery threshold",
                    set_low_battery_threshold(tx, perf.low_battery_threshold)?,
                    interface,
                    Some(spec),
                    data,
                )?;
                sent += 1;
            }
        }

        if sent == 0 {
            return Err("This device has no bus-writable performance fields in the catalog.".into());
        }
        Ok(format!("Sent {} ({} reports).", parts.join(", "), sent))
    }

    /// Push one key or button mapping. Controls without a published hardware
    /// slot stay profile-only and return an explanatory error for live writes.
    pub fn apply_mapping(
        &mut self,
        spec: &DeviceSpec,
        binding: &ControlBinding,
        profile_slot: u8,
        analog: bool,
        settings: &DeviceSettings,
        macro_slot: Option<u16>,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<String, String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 has no published button remap command in this build. The binding is saved in the profile.".into());
        }
        if binding.locked || binding.hardware_code == 0 {
            return Err(format!(
                "'{}' has no published wire remap slot. The binding is saved in the profile.",
                binding.label
            ));
        }
        if binding.action == MappingAction::Default {
            return Err("Default action keeps the factory binding. Saved in the profile.".into());
        }
        let tx = self.tx_for(spec.pid);
        let storage = profile_slot.clamp(1, 5);
        let report = if spec.category == DeviceCategory::Mouse {
            set_mouse_button_mapping(tx, storage, binding.hardware_code, binding.hypershift, &binding.action, macro_slot)?
        } else if analog && spec.capabilities.analog {
            let act = (settings.performance.actuation_mm * 10.0).round().clamp(1.0, 40.0) as u16;
            let rel = (settings.performance.reset_mm * 10.0).round().clamp(1.0, 40.0) as u16;
            set_key_remap_analog(
                tx,
                storage,
                binding.hardware_code,
                binding.hypershift,
                act,
                rel,
                &binding.action,
                macro_slot,
            )?
        } else {
            set_key_remap(
                tx,
                storage,
                binding.hardware_code,
                binding.hypershift,
                &binding.action,
                macro_slot,
            )?
        };
        self.send_report(
            &format!("Remap {}", binding.label),
            report,
            interface,
            Some(spec),
            data,
        )?;
        Ok(format!("Remap for '{}' sent.", binding.label))
    }

    /// Read the active DPI from a mouse (read-only query, class 0x04, id 0x85).
    pub fn read_dpi(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<(u16, u16), String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 has no published DPI read command in this build.".into());
        }
        if !spec.capabilities.dpi {
            return Err(format!("{} does not list DPI control in the catalog.", spec.name));
        }
        let tx = self.dpi_tx_for(spec);
        let resp = self.send_report("Get DPI", get_dpi(tx, NOSTORE)?, interface, Some(spec), data)?;
        parse_dpi_response(resp.response_args())
    }

    /// Read the stored DPI stages from a mouse (read-only query, class 0x04, id 0x86).
    pub fn read_dpi_stages(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<(Vec<u32>, usize), String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 has no published DPI read command in this build.".into());
        }
        if !spec.capabilities.dpi {
            return Err(format!("{} does not list DPI control in the catalog.", spec.name));
        }
        if is_keyboard_or_mouse(spec) && device_facts(spec).map(|f| !f.dpi_stages).unwrap_or(true) {
            return Err(format!("OpenRazer lists no DPI-stages command for {}. Nothing was sent.", spec.name));
        }
        let tx = self.dpi_tx_for(spec);
        let resp = self.send_report("Get DPI stages", get_dpi_stages(tx, VARSTORE)?, interface, Some(spec), data)?;
        parse_dpi_stages_response(resp.response_args())
    }

    /// Read the polling rate from a keyboard or mouse (read-only query).
    pub fn read_polling_rate(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<u16, String> {
        if k64_pid_supported(spec.pid) {
            return Err("Kraken V4 has no published polling-rate read command in this build.".into());
        }
        let mut high = uses_high_polling(spec);
        if is_keyboard_or_mouse(spec) {
            let Some(pf) = device_facts(spec).and_then(|f| f.poll) else {
                return Err(format!("OpenRazer lists no polling-rate command for {}. Nothing was read.", spec.name));
            };
            high = pf.high;
        } else if spec.capabilities.polling_rates.is_empty() {
            return Err(format!("{} does not list polling-rate control in the catalog.", spec.name));
        }
        let tx = self.poll_tx_for(spec);
        let (label, report) = if high {
            ("Get HyperPolling rate", get_high_polling_rate(tx)?)
        } else {
            ("Get polling rate", get_polling_rate(tx)?)
        };
        let resp = self.send_report(label, report, interface, Some(spec), data)?;
        parse_polling_rate_response(high, resp.response_args())
    }

    /// Read firmware, serial and device mode (simulated unless live is armed).
    pub fn query_info(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<DeviceInfo, String> {
        if k64_pid_supported(spec.pid) {
            let fw = self.k64_query("Get firmware (Kraken 64-byte)", 0x02, interface, spec, data)?;
            let firmware = (
                fw.first().copied().unwrap_or(0),
                fw.get(1).copied().unwrap_or(0),
                fw.get(2).copied().unwrap_or(0),
                fw.get(3).copied().unwrap_or(0),
            );
            let sr = self.k64_query("Get serial (Kraken 64-byte)", 0x00, interface, spec, data)?;
            let serial: String = sr
                .iter()
                .take(15)
                .map(|b| if (30..=126).contains(b) { *b as char } else { ' ' })
                .collect::<String>()
                .trim()
                .to_string();
            return Ok(DeviceInfo { firmware, serial, device_mode: 0 });
        }
        let tx = self.tx_for(spec.pid);
        let fw = self.send_report("Get firmware", get_firmware(tx)?, interface, Some(spec), data)?;
        let firmware = decode_firmware_response(fw.response_args()).unwrap_or((0, 0, 0, 0));
        let serial_resp = self.send_report("Get serial", get_serial(tx)?, interface, Some(spec), data)?;
        let serial = String::from_utf8_lossy(serial_resp.response_args())
            .trim_matches(char::from(0))
            .trim()
            .to_string();
        let mode_resp = match self.send_report("Get device mode", get_device_mode(tx)?, interface, Some(spec), data) {
            Ok(r) => r,
            Err(_) => RazerReport::response(tx, 0x00, 0x84, &[0x03, 0x00])?,
        };
        let device_mode = mode_resp.arguments[0];
        Ok(DeviceInfo { firmware, serial, device_mode })
    }

    pub fn query_battery(
        &mut self,
        spec: &DeviceSpec,
        interface: Option<&HidInterface>,
        data: &AppData,
    ) -> Result<(u8, bool), String> {
        if k64_pid_supported(spec.pid) {
            let lv = self.k64_query("Get battery (Kraken 64-byte)", 0x21, interface, spec, data)?;
            let pct = lv.first().copied().unwrap_or(0xFF);
            if pct > 100 {
                return Err(format!("Kraken V4 has no battery level to report (0x{pct:02X})."));
            }
            let charging = match self.k64_query("Get charging (Kraken 64-byte)", 0x2A, interface, spec, data) {
                Ok(c) => c.first().copied().unwrap_or(0) == 1,
                Err(_) => false,
            };
            return Ok((pct, charging));
        }
        let tx = self.tx_for(spec.pid);
        let level = self.send_report("Get battery", get_battery_level(tx)?, interface, Some(spec), data)?;
        let pct = level.arguments[1].min(100);
        let charging = match self.send_report("Get charging", get_charging_status(tx)?, interface, Some(spec), data) {
            Ok(r) => r.arguments[1] != 0,
            Err(_) => false,
        };
        Ok((pct, charging))
    }

    /// Request a full read-only handshake: firmware, serial, mode. Requires live arm.
    pub fn probe_battery_verbose(&mut self, spec: &DeviceSpec, interface: Option<&HidInterface>, data: &AppData) -> String {
        match self.query_battery(spec, interface, data) {
            Ok((pct, charging)) => format!("Battery {pct}%{}", if charging { ", charging" } else { "" }),
            Err(err) => format!("Battery read failed: {err}"),
        }
    }

    // -----------------------------------------------------------------------
    // Live macro playback
    // -----------------------------------------------------------------------

    /// Stop a running live macro and release any held keys or buttons.
    pub fn cancel_macro(&self) {
        self.macro_cancel.store(true, Ordering::SeqCst);
    }

    pub fn macro_running(&self) -> bool {
        self.macro_running.load(Ordering::SeqCst)
    }

    /// Take the live macro worker error (if one happened) so the app can show it once.
    pub fn take_macro_error(&self) -> Option<String> {
        self.macro_error.lock().ok().and_then(|mut g| g.take())
    }

    /// Start live macro playback on a worker thread. Always refused while a game, linked game,
    /// known Call of Duty process or fullscreen foreground app runs (whatever the "Pause writes
    /// in games" switch says), and refused unless live writes are armed. The worker re-checks
    /// the game guard before every event and stops if a game starts or the user cancels playback.
    pub fn play_macro_live(&mut self, macro_def: &MacroDef, data: &AppData) -> Result<(), String> {
        if self.macro_running() {
            return Err("A live macro is already running. Stop it or disarm live writes first.".into());
        }
        // Live macro input is always refused while a game runs, even with Pause writes in games OFF.
        if let Some(game) = self.game_running() {
            let reason = format!(
                "Live macro refused: a game is running ({game}). Live macro input is always blocked while a game, linked game, known Call of Duty process or fullscreen foreground app runs. Nothing was sent."
            );
            self.log(LogLevel::Warn, format!("Macro '{}' blocked: {reason}", macro_def.name));
            return Err(reason);
        }
        if let Some(reason) = self.block_reason(None, data) {
            self.log(LogLevel::Warn, format!("Macro '{}' blocked: {}", macro_def.name, reason.label()));
            return Err(reason.label());
        }
        let def = macro_def.clone();
        // Reject invalid key steps up front so the user gets a clear error and nothing is sent,
        // instead of the worker stopping silently halfway through.
        for (i, ev) in def.events.iter().enumerate() {
            if let Err(e) = validate_live_macro_event(&ev.kind) {
                let reason = format!(
                    "Live macro '{}' was not started: step {} has an invalid key {e}. Use a key name such as A, Enter, ArrowUp, F4, or a chord such as Ctrl+C. Nothing was sent.",
                    def.name,
                    i + 1
                );
                self.log(LogLevel::Warn, reason.clone());
                return Err(reason);
            }
        }
        // Repeat mode is honored: Play once runs one pass, Repeat N times runs repeat_count
        // passes. Hold to repeat and Toggle loop until cancelled (trigger release, trigger
        // press again or Stop live macro).
        let repeat_limit = def.repeat.repeats(def.repeat_count);
        let repeat_text = match repeat_limit {
            Some(n) => format!("{} x {n} pass(es)", def.repeat.label()),
            None => format!("{} until stopped", def.repeat.label()),
        };
        let guard_data = data.clone();
        self.macro_cancel.store(false, Ordering::SeqCst);
        self.macro_running.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.macro_error.lock() {
            *g = None;
        }
        let cancel = self.macro_cancel.clone();
        let running = self.macro_running.clone();
        let macro_error = self.macro_error.clone();
        self.log(
            LogLevel::Ok,
            format!(
                "Live macro '{}' started ({} events, {repeat_text}). It stops if a game starts, when the trigger ends for Hold to repeat, or when you press Stop live macro.",
                def.name,
                def.events.len(),
            ),
        );
        std::thread::Builder::new()
            .name("synapsis-live-macro".into())
            .spawn(move || {
            // Round 21: a panic in the live macro thread is caught, released and shown as a
            // short notice; the app keeps running.
            let _ = crate::crash::guard_background("live macro thread", (), move || {
            let mut held_keys: Vec<String> = Vec::new();
            let mut held_buttons: Vec<String> = Vec::new();
            let mut fullscreen_latch: Vec<String> = Vec::new();
            let stopped = |cancel: &Arc<AtomicBool>, guard_data: &AppData, latch: &mut Vec<String>| -> bool {
                cancel.load(Ordering::SeqCst) || !live_macro_guard_ok(guard_data, latch)
            };
            let mut worker_error: Option<String> = None;
            let mut pass = 0u32;
            'playback: loop {
                if let Some(limit) = repeat_limit {
                    if pass >= limit {
                        break;
                    }
                }
                pass = pass.saturating_add(1);
                if stopped(&cancel, &guard_data, &mut fullscreen_latch) {
                    break 'playback;
                }
                for (ev_idx, event) in def.events.iter().enumerate() {
                    let mut remaining = event.delay_ms as u64;
                    while remaining > 0 {
                        if stopped(&cancel, &guard_data, &mut fullscreen_latch) {
                            break 'playback;
                        }
                        let step = remaining.min(25);
                        std::thread::sleep(std::time::Duration::from_millis(step));
                        remaining -= step;
                    }
                    if stopped(&cancel, &guard_data, &mut fullscreen_latch) {
                        break 'playback;
                    }
                    let fail = |e: String, worker_error: &mut Option<String>, ev_idx: usize| {
                        *worker_error = Some(format!("Live macro '{}' stopped at step {}: {e}.", def.name, ev_idx + 1));
                    };
                    match &event.kind {
                        MacroEventKind::KeyDown(key) => match run_live_event(&event.kind) {
                            Ok(()) => held_keys.push(key.clone()),
                            Err(e) => {
                                fail(e, &mut worker_error, ev_idx);
                                break 'playback;
                            }
                        },
                        MacroEventKind::KeyUp(key) => {
                            if let Err(e) = run_live_event(&event.kind) {
                                fail(e, &mut worker_error, ev_idx);
                                break 'playback;
                            }
                            held_keys.retain(|k| k != key);
                        }
                        MacroEventKind::MouseDown(button) => match run_live_event(&event.kind) {
                            Ok(()) => held_buttons.push(button.label().to_string()),
                            Err(e) => {
                                fail(e, &mut worker_error, ev_idx);
                                break 'playback;
                            }
                        },
                        MacroEventKind::MouseUp(button) => {
                            if let Err(e) = run_live_event(&event.kind) {
                                fail(e, &mut worker_error, ev_idx);
                                break 'playback;
                            }
                            held_buttons.retain(|b| b != button.label());
                        }
                        _ => {
                            if let Err(e) = run_live_event(&event.kind) {
                                fail(e, &mut worker_error, ev_idx);
                                break 'playback;
                            }
                        }
                    }
                }
            }
            if let Some(e) = worker_error {
                if let Ok(mut g) = macro_error.lock() {
                    *g = Some(e);
                }
            }
            for button in held_buttons.iter().rev() {
                let _ = platform::send_mouse_button(button, false);
            }
            for key in held_keys.iter().rev() {
                let _ = platform::send_key_state(key, true);
            }
            running.store(false, Ordering::SeqCst);
            });
        })
        .ok();
        Ok(())
    }
}

/// True when a device must stay behind Audio Guard: every audio catalog
/// category, plus conservatively named unknown audio products.
fn audio_like_spec(spec: &DeviceSpec) -> bool {
    if spec.category.is_audio() {
        return true;
    }
    if spec.category != DeviceCategory::Other {
        return false;
    }
    let n = spec.name.to_ascii_lowercase();
    [
        "kraken", "headset", "headphone", "blackshark", "thresher", "barracuda", "hammerhead",
        "nari", "seiren", "microphone", "nommo", "leviathan", "speaker", "audio",
    ]
    .iter()
    .any(|word| n.contains(word))
}

/// Fresh guard re-check used by the live macro worker before each event. It uses the same
/// fullscreen latch rule as `apply_detection`, so alt-tabbing to Synapsis does not clear a
/// running fullscreen game while its process is still present. Live macro input is always
/// guarded against games, independent of the "Pause writes in games" switch used for HID writes.
fn live_macro_guard_ok(data: &AppData, fullscreen_latch: &mut Vec<String>) -> bool {
    let procs = platform::list_processes();
    let names: Vec<String> = procs.iter().map(|p| p.name.clone()).collect();
    let fullscreen = platform::foreground_fullscreen_process(&procs);
    live_macro_guard_ok_for(data, &names, fullscreen.as_deref(), fullscreen_latch)
}

/// Game check behind `live_macro_guard_ok`, split out so it can be tested without a real game.
fn live_macro_guard_ok_for(
    data: &AppData,
    names: &[String],
    foreground_fullscreen: Option<&str>,
    fullscreen_latch: &mut Vec<String>,
) -> bool {
    running_game_processes(names, foreground_fullscreen, fullscreen_latch, data).is_empty()
}

fn pid_key(spec: &DeviceSpec) -> String {
    if spec.pid == 0 {
        format!("unknown-{}", spec.name)
    } else {
        format!("{:04X}", spec.pid)
    }
}

/// Profile settings for a simulated read reply: detected key, user-added key, or bare PID.
fn simulated_device_settings(data: &AppData, spec: &DeviceSpec) -> DeviceSettings {
    let profile = data.active_profile();
    let pid = format!("{:04X}", spec.pid);
    for key in [format!("det-{pid}"), format!("user-{pid}"), pid_key(spec)] {
        if let Some(s) = profile.device_settings.get(&key) {
            return s.clone();
        }
    }
    DeviceSettings::default()
}

/// Inverse of the polling-rate tables for simulated read replies only.
fn polling_code_for_sim(hz: u16, high: bool) -> u8 {
    if high {
        match hz {
            8000 => 0x01,
            4000 => 0x02,
            2000 => 0x04,
            1000 => 0x08,
            500 => 0x10,
            250 => 0x20,
            125 => 0x40,
            _ => 0x08,
        }
    } else {
        match hz {
            1000 => 0x01,
            500 => 0x02,
            125 => 0x08,
            _ => 0x01,
        }
    }
}

fn mode_label(mode: EngineMode) -> &'static str {
    match mode {
        EngineMode::Simulated => "SIM",
        EngineMode::LiveArmed => "LIVE",
    }
}

/// Make Kraken 64-byte transport errors name the link that failed. A 0x80 wireless flag means
/// the dongle accepted the report but the headset behind it did not answer.
pub fn k64_transport_error(flag: u8, err: String) -> String {
    if flag != K64_WIRELESS_FLAG {
        return err;
    }
    if err.starts_with("No reply from the headset") || err.starts_with("No matching reply") {
        return "The headset did not answer through the wireless dongle. Check that the headset is powered on and linked to this dongle, then try again.".into();
    }
    err
}

/// Clear reason when the 0x056C wireless dongle answers its link check with no reply from a
/// headset: no headset is linked to the dongle, so no audio command was sent.
pub const K64_NO_LINKED_HEADSET: &str = "The 0x056C wireless dongle has no linked headset: the link check got no answer. Power on the headset and link it to this dongle, then try again. Nothing was changed.";

/// Map a failed wireless link-check error to the no-linked-headset reason. Other errors
/// (wrong collection, blocked write, transport failure) keep their own message.
pub fn k64_audio_link_error(err: &str) -> Option<&'static str> {
    if err.contains("did not answer through the wireless dongle") || err.starts_with("No reply from the headset") {
        Some(K64_NO_LINKED_HEADSET)
    } else {
        None
    }
}

/// Audio and microphone values read from a Kraken V4 with GET queries only. `None` means that
/// GET did not answer; `errors` names each failed GET.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KrakenAudioReadback {
    pub eq_preset: Option<u8>,
    pub eq_bands: Option<[f32; 10]>,
    pub mic_eq_preset: Option<u8>,
    pub mic_mute: Option<bool>,
    pub sidetone_enabled: Option<bool>,
    pub sidetone_level: Option<u8>,
    pub game_chat: Option<u8>,
    pub wireless_timeout: Option<u8>,
    /// HID GET 0x1E: firmware speaker EQ status (SET 0x9E). Synapse names this
    /// "SpeakerPresetEQStatus" (FW EQ) and turns it off while THX Spatial Audio is on.
    pub speaker_eq_status: Option<bool>,
    pub errors: Vec<String>,
}

impl KrakenAudioReadback {
    /// Number of values the headset answered.
    pub fn answered_count(&self) -> usize {
        [
            self.eq_preset.is_some(),
            self.eq_bands.is_some(),
            self.mic_eq_preset.is_some(),
            self.mic_mute.is_some(),
            self.sidetone_enabled.is_some(),
            self.sidetone_level.is_some(),
            self.game_chat.is_some(),
            self.wireless_timeout.is_some(),
            self.speaker_eq_status.is_some(),
        ]
        .iter()
        .filter(|v| **v)
        .count()
    }

    /// Plain-text summary of the answered values from the headset.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.push(match self.eq_preset {
            Some(0x07) => "EQ Game".to_string(),
            Some(0x08) => "EQ Music".to_string(),
            Some(0x09) => "EQ Movie".to_string(),
            Some(0xFF) => "EQ Custom".to_string(),
            Some(v) => format!("EQ preset 0x{v:02X}"),
            None => "EQ preset not read".to_string(),
        });
        if let Some(bands) = self.eq_bands {
            let text: Vec<String> = bands.iter().map(|v| format!("{} dB", *v as i32)).collect();
            parts.push(format!("EQ bands [{}]", text.join(", ")));
        }
        parts.push(match self.mic_eq_preset {
            Some(0x01) => "mic EQ Mic boost".to_string(),
            Some(0x02) => "mic EQ Broadcast".to_string(),
            Some(0x03) => "mic EQ Conference".to_string(),
            Some(v) => format!("mic EQ preset 0x{v:02X}"),
            None => "mic EQ not read".to_string(),
        });
        if let Some(muted) = self.mic_mute {
            parts.push(format!("headset mic mute {}", if muted { "on" } else { "off" }));
        }
        match (self.sidetone_enabled, self.sidetone_level) {
            (Some(on), Some(level)) => parts.push(format!("sidetone {} at {level}/15", if on { "on" } else { "off" })),
            (Some(on), None) => parts.push(format!("sidetone {}", if on { "on" } else { "off" })),
            (None, Some(level)) => parts.push(format!("sidetone level {level}/15")),
            (None, None) => {}
        }
        if let Some(v) = self.game_chat {
            parts.push(format!("game/chat {v}/20"));
        }
        if let Some(v) = self.wireless_timeout {
            parts.push(if v == 0 { "wireless timeout off".into() } else { format!("wireless timeout {v} min") });
        }
        if let Some(on) = self.speaker_eq_status {
            parts.push(format!("firmware speaker EQ status {} (HID 0x1E)", if on { "on" } else { "off" }));
        }
        let mut out = parts.join(", ");
        if !self.errors.is_empty() {
            out.push_str(&format!("; not read: {}", self.errors.join("; ")));
        }
        out
    }
}

/// Result of the read-only wireless link probe through the 0x056C dongle. The probe is never
/// simulated: only a real reply from the hardware produces a value here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WirelessLinkState {
    /// The dongle returned a reply to the link-check query, so a linked headset answered.
    Linked,
    /// The dongle accepted the query but no headset answered (headset off or not linked).
    NotLinked,
    /// The probe could not get a usable answer; the text says why.
    Unknown(String),
}

/// Raw link-state byte from GET command 0x20. Round 7 read 0x01 with a linked headset behind
/// the dongle and 0x00 on the wired headset or an unlinked dongle. Returns the data bytes.
pub fn k64_read_link_20(iface: &HidInterface, spec: &DeviceSpec, seq: u8) -> Result<Vec<u8>, String> {
    let flag = k64_wireless_flag(spec.pid);
    if spec.pid == 0x056B || spec.pid == 0x056C || spec.pid == 0x0567 || spec.pid == 0x0587 {
        DriverEngine::k64_check_interface(spec, Some(iface)).map_err(|e| e.to_string())?;
    } else {
        return Err("This device is not a Kraken 64-byte model.".into());
    }
    let seq = seq & 0x1F;
    let frame = k64_command_frame(seq, flag, K64_CMD_GET_LINK);
    let raw = platform::kraken_v4_exchange(&iface.device_path, &frame, seq, flag, K64_CMD_GET_LINK)?;
    k64_parse_reply(&raw, seq, flag, K64_CMD_GET_LINK)
        .ok_or_else(|| "Unexpected Kraken 64-byte reply to GET 0x20.".to_string())
}

/// Read-only dongle link probe: send GET command 0x20 (wireless flag 0x80) through the
/// selected 0x056C HID collection. data[0] = 0x01 means a headset is linked; 0x00 means no
/// headset is linked. Nothing is changed on the dongle or headset. Callers apply live-mode and
/// guard checks first.
pub fn k64_probe_wireless_link(iface: &HidInterface, spec: &DeviceSpec, seq: u8) -> WirelessLinkState {
    if spec.pid != 0x056C {
        return WirelessLinkState::Unknown("This device is not the 0x056C wireless dongle.".into());
    }
    let flag = k64_wireless_flag(spec.pid);
    if flag != K64_WIRELESS_FLAG {
        return WirelessLinkState::Unknown("This model has no wireless dongle link.".into());
    }
    if let Err(err) = DriverEngine::k64_check_interface(spec, Some(iface)) {
        return WirelessLinkState::Unknown(err);
    }
    let seq = seq & 0x1F;
    let frame = k64_command_frame(seq, flag, K64_CMD_GET_LINK);
    match platform::kraken_v4_exchange(&iface.device_path, &frame, seq, flag, K64_CMD_GET_LINK) {
        Ok(raw) => match k64_parse_reply(&raw, seq, flag, K64_CMD_GET_LINK) {
            Some(d) => match d.first().copied() {
                Some(1) => WirelessLinkState::Linked,
                Some(0) => WirelessLinkState::NotLinked,
                Some(other) => WirelessLinkState::Unknown(format!("Link state GET 0x20 returned 0x{other:02X}.")),
                None => WirelessLinkState::Unknown("Link state GET 0x20 returned no data byte.".into()),
            },
            None => WirelessLinkState::Unknown("Unexpected Kraken 64-byte reply.".into()),
        },
        Err(err) => {
            let mapped = k64_transport_error(flag, err);
            if k64_audio_link_error(&mapped).is_some() {
                WirelessLinkState::NotLinked
            } else {
                WirelessLinkState::Unknown(mapped)
            }
        }
    }
}

/// One read-only probe answer from a connected device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeAnswer {
    pub label: String,
    pub command: u8,
    pub data: Option<Vec<u8>>,
    pub error: Option<String>,
}

/// Read-only probe result for one connected Razer device. Values come only from real replies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceProbe {
    pub pid: u16,
    pub name: String,
    pub interface_path: String,
    pub protocol: String,
    pub answers: Vec<ProbeAnswer>,
    pub link_state: Option<u8>,
    pub lighting_answered: bool,
    pub brightness: Option<u8>,
    pub chroma: Option<u8>,
    pub audio_answered: usize,
    pub mic_answered: usize,
    pub thx_container: Option<String>,
    pub thx_error: Option<String>,
    pub stop_reason: Option<String>,
}

impl DeviceProbe {
    pub fn audio_tab(&self) -> bool {
        self.audio_answered > 0
    }
    pub fn mic_tab(&self) -> bool {
        self.mic_answered > 0
    }
    pub fn lighting_tab(&self) -> bool {
        self.lighting_answered
    }
    pub fn summary(&self) -> String {
        let mut parts = vec![format!(
            "{} 0x{:04X} [{}] via {}",
            self.name, self.pid, self.protocol, self.interface_path
        )];
        for a in &self.answers {
            match (&a.data, &a.error) {
                (Some(d), _) => parts.push(format!("{} (0x{:02X}) = {}", a.label, a.command, hex_compact(d))),
                (None, Some(e)) => parts.push(format!("{} (0x{:02X}) = no answer: {e}", a.label, a.command)),
                _ => parts.push(format!("{} (0x{:02X}) = not asked", a.label, a.command)),
            }
        }
        if let Some(c) = &self.thx_container {
            parts.push(format!("THX container {c}"));
        } else if let Some(e) = &self.thx_error {
            parts.push(format!("THX container unavailable: {e}"));
        }
        if let Some(s) = &self.stop_reason {
            parts.push(format!("stopped early: {s}"));
        }
        parts.join(" | ")
    }
}

/// Probe a connected Kraken 64-byte device with read-only GET commands only. The shortcut
/// stops after GET 0x20 when the dongle reports no linked headset, because commands addressed
/// to the headset cannot answer in that state. No SET command and no writable GET id is used.
pub fn probe_k64_device(iface: &HidInterface, spec: &DeviceSpec, seq_base: u8) -> DeviceProbe {
    let mut probe = DeviceProbe {
        pid: spec.pid,
        name: spec.name.clone(),
        interface_path: iface.device_path.clone(),
        protocol: "Kraken 64-byte HID (GET only)".into(),
        ..DeviceProbe::default()
    };
    let flag = k64_wireless_flag(spec.pid);
    let mut seq = seq_base & 0x1F;
    let mut ask = |probe: &mut DeviceProbe, label: &str, command: u8| -> Option<Vec<u8>> {
        let s = seq;
        seq = (seq + 1) & 0x1F;
        let frame = k64_command_frame(s, flag, command);
        let res = platform::kraken_v4_exchange(&iface.device_path, &frame, s, flag, command)
            .and_then(|raw| k64_parse_reply(&raw, s, flag, command).ok_or_else(|| "Unexpected Kraken 64-byte reply.".to_string()));
        match res {
            Ok(d) => {
                probe.answers.push(ProbeAnswer { label: label.into(), command, data: Some(d.clone()), error: None });
                Some(d)
            }
            Err(e) => {
                probe.answers.push(ProbeAnswer { label: label.into(), command, data: None, error: Some(e) });
                None
            }
        }
    };
    // Link state first. On the dongle (flag 0x80) data[0] = 0x01 linked, 0x00 not linked.
    if let Some(d) = ask(&mut probe, "link state", K64_CMD_GET_LINK) {
        probe.link_state = d.first().copied();
    }
    if flag == K64_WIRELESS_FLAG && probe.link_state != Some(1) {
        probe.stop_reason = Some("GET 0x20 got no linked-headset state (data[0]=0x00 or no reply); headset-addressed probes were not sent.".into());
        match crate::driver::thx::thx_container(spec.pid) {
            Ok(c) => probe.thx_container = Some(c),
            Err(e) => probe.thx_error = Some(e),
        }
        return probe;
    }
    if let Some(d) = ask(&mut probe, "firmware", 0x02) {
        let _ = d;
    }
    if let Some(d) = ask(&mut probe, "chroma", K64_CMD_GET_CHROMA) {
        probe.chroma = d.first().copied();
        probe.lighting_answered = true;
    }
    if let Some(d) = ask(&mut probe, "brightness", K64_CMD_GET_BRIGHTNESS) {
        probe.brightness = d.first().copied();
        probe.lighting_answered = true;
    }
    // Audio-addressable commands.
    if ask(&mut probe, "EQ preset", K64_CMD_GET_EQ_PRESET).is_some() { probe.audio_answered += 1; }
    if ask(&mut probe, "EQ bands", K64_CMD_GET_EQ_BANDS).is_some() { probe.audio_answered += 1; }
    if ask(&mut probe, "speaker EQ status", K64_CMD_GET_SPEAKER_EQ_STATUS).is_some() { probe.audio_answered += 1; }
    if ask(&mut probe, "game/chat balance", K64_CMD_GET_GAME_CHAT).is_some() { probe.audio_answered += 1; }
                // GET 0x2C is a read command and answers on both links; ask it on wired too.
    if ask(&mut probe, "wireless timeout", K64_CMD_GET_WIRELESS_TIMEOUT).is_some() {
        probe.audio_answered += 1;
    }
    // Microphone-addressable commands.
    if ask(&mut probe, "mic EQ preset", K64_CMD_GET_MIC_EQ).is_some() { probe.mic_answered += 1; }
    if ask(&mut probe, "headset mic mute", K64_CMD_GET_MIC_MUTE).is_some() { probe.mic_answered += 1; }
    if ask(&mut probe, "sidetone enable", K64_CMD_GET_SIDETONE_ENABLE).is_some() { probe.mic_answered += 1; }
    if ask(&mut probe, "sidetone level", K64_CMD_GET_SIDETONE_LEVEL).is_some() { probe.mic_answered += 1; }
    if ask(&mut probe, "battery", 0x21).is_some() { /* informational */ }
    match crate::driver::thx::thx_container(spec.pid) {
        Ok(c) => probe.thx_container = Some(c),
        Err(e) => probe.thx_error = Some(e),
    }
    probe
}

/// Probe one connected Razer device: Kraken 64-byte GET probe, or a 90-byte firmware feature
/// GET for other models. Read-only; no writes.
pub fn probe_device_readonly(iface: &HidInterface, spec: &DeviceSpec, seq_base: u8) -> DeviceProbe {
    if k64_pid_supported(spec.pid) {
        return probe_k64_device(iface, spec, seq_base);
    }
    let mut probe = DeviceProbe {
        pid: spec.pid,
        name: spec.name.clone(),
        interface_path: iface.device_path.clone(),
        protocol: "Razer 90-byte feature reports (GET only)".into(),
        ..DeviceProbe::default()
    };
    let tx = 0x1F;
    let ask = |label: &str, command: u8, report: Result<RazerReport, String>, probe: &mut DeviceProbe| -> Option<Vec<u8>> {
        let answer = report.and_then(|r| {
            let bytes = r.to_bytes();
            let rx = platform::hid_exchange(&iface.device_path, &bytes)?;
            let resp = RazerReport::from_bytes(&rx);
            if resp.status != STATUS_SUCCESS {
                return Err(format!("reply status 0x{:02X}", resp.status));
            }
            if !resp.crc_valid() {
                return Err("reply CRC did not match".to_string());
            }
            Ok(resp)
        });
        match answer {
            Ok(resp) => {
                let data = resp.response_args().to_vec();
                probe.answers.push(ProbeAnswer { label: label.into(), command, data: Some(data.clone()), error: None });
                Some(data)
            }
            Err(e) => {
                probe.answers.push(ProbeAnswer { label: label.into(), command, data: None, error: Some(e) });
                None
            }
        }
    };
    if ask("firmware", 0x00, get_firmware(tx), &mut probe).is_none() {
        return probe;
    }
    // Ornata V3, the model whose lighting reads were checked live: also ask for the effect
    // (class 0x0F, GET 0x82) and brightness (GET 0x84) and show the Lighting tab only when
    // both answer, so a keyboard that cannot be read gets no dead Lighting page. Other models
    // keep the firmware-only probe: their GET 0x82/0x84 support and transaction IDs were not
    // checked live here, so no extra lighting GET is sent to them.
    if is_ornata_v3(spec) {
        if let Some(l) = confirmed_lighting(spec).ok().filter(|l| l.extended) {
            let effect = ask("effect", 0x0F, get_effect_extended(tx, VARSTORE, l.led_id), &mut probe);
            let brightness = ask("brightness", 0x0F, get_brightness_extended(tx, VARSTORE, l.led_id), &mut probe);
            probe.lighting_answered = effect.as_ref().and_then(|d| d.get(2)).is_some()
                && brightness.as_ref().and_then(|d| d.get(2)).is_some();
            probe.brightness = brightness.and_then(|d| d.get(2).copied());
            return probe;
        }
    }
    probe.lighting_answered = spec.capabilities.lighting;
    probe
}

/// Razer Ornata V3 (USB 1532:02A1): 10-zone lighting keyboard. It is the model whose
/// lighting GETs were checked on real hardware in this build, so its writes are read back.
pub fn is_ornata_v3(spec: &DeviceSpec) -> bool {
    spec.brand == Brand::Razer && spec.pid == 0x02A1
}

/// True when the model's firmware shows the two OpenRazer Wave direction codes the other way
/// round on the keys. Razer Ornata V3 (firmware 2.2): a real-keyboard check by eye showed the
/// app's "Left -> right" (byte 0x01) running right to left on the keys, so its mapping is
/// swapped: byte 0x02 runs left to right on the keys and byte 0x01 runs right to left. Every
/// other model keeps the OpenRazer codes (0x01 left to right, 0x02 right to left).
pub fn wave_direction_swapped(spec: &DeviceSpec) -> bool {
    is_ornata_v3(spec)
}

/// Effects the firmware can run for this device, in picker order. The Ornata V3 has no
/// reactive, starlight, wheel or app-rendered effect (OpenRazer Ornata V3 method list and
/// the Synapse 4 device manifest), so those choices are hidden instead of shown dead.
pub fn lighting_effect_choices(spec: &DeviceSpec) -> Vec<EffectKind> {
    if is_ornata_v3(spec) {
        vec![
            EffectKind::Off,
            EffectKind::Static,
            EffectKind::Breathing,
            EffectKind::Spectrum,
            EffectKind::Wave,
        ]
    } else {
        EffectKind::all_quick().to_vec()
    }
}

/// Chroma Studio custom frames are not sent to the Ornata V3 (10 zones, no per-key map), so
/// its Lighting tab hides the Studio buttons and saved Studio effects instead of dead ends.
pub fn lighting_studio_entry_available(spec: &DeviceSpec) -> bool {
    !is_ornata_v3(spec)
}

/// Compare an Ornata V3 effect read-back with the arguments that were sent. Live GET 0x82
/// replies return the stored bytes exactly (for example Static `01 05 01 00 00 01 44 F0 8A`,
/// Wave right to left `01 05 04 02 28 00`), so a colour or direction change the keyboard
/// ignored does not match.
fn ornata_effect_matches(expected: &[u8], got: &[u8]) -> bool {
    !expected.is_empty() && expected == got
}

/// Space-separated uppercase hex of a short argument list, for the read-back error message.
fn hex_args(args: &[u8]) -> String {
    args.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// True when the model is a keyboard, keypad or mouse: these use the OpenRazer facts table.
pub fn is_keyboard_or_mouse(spec: &DeviceSpec) -> bool {
    matches!(spec.category, DeviceCategory::Keyboard | DeviceCategory::Keypad | DeviceCategory::Mouse)
}

/// OpenRazer facts for a keyboard, keypad or mouse model (None for other categories).
pub fn device_facts(spec: &DeviceSpec) -> Option<&'static openrazer_facts::DeviceFacts> {
    if is_keyboard_or_mouse(spec) {
        openrazer_facts::facts(spec.pid)
    } else {
        None
    }
}

/// Confirmed whole-device lighting command (family, LED, transaction id) for a keyboard,
/// keypad or mouse, or a clear error that names the model.
pub fn confirmed_lighting(spec: &DeviceSpec) -> Result<openrazer_facts::LightingFacts, String> {
    let Some(f) = device_facts(spec) else {
        return Err(format!("No public OpenRazer lighting facts for {} in this build. Nothing was sent.", spec.name));
    };
    f.lighting
        .ok_or_else(|| format!("OpenRazer lists no whole-device lighting command for {}. Nothing was sent.", spec.name))
}

/// OpenRazer effect bit for a hardware effect kind. Software-rendered kinds use the static
/// base colour bit.
pub fn effect_bit(kind: EffectKind) -> u16 {
    match kind {
        EffectKind::Off => openrazer_facts::FX_OFF,
        EffectKind::Static => openrazer_facts::FX_STATIC,
        EffectKind::Spectrum => openrazer_facts::FX_SPECTRUM,
        EffectKind::Wave => openrazer_facts::FX_WAVE,
        EffectKind::Reactive => openrazer_facts::FX_REACTIVE,
        EffectKind::Breathing => openrazer_facts::FX_BREATH,
        EffectKind::Wheel => openrazer_facts::FX_WHEEL,
        EffectKind::Starlight => openrazer_facts::FX_STARLIGHT,
        _ => openrazer_facts::FX_STATIC,
    }
}

/// Extended-matrix target: the confirmed LED from facts, otherwise keyboards address the
/// backlight LED and other zones use LED 0. Writes go to the active variable store.
fn extended_target(spec: &DeviceSpec) -> (u8, u8) {
    if let Some(l) = device_facts(spec).and_then(|f| f.lighting) {
        return (VARSTORE, l.led_id);
    }
    match spec.category {
        DeviceCategory::Keyboard | DeviceCategory::Keypad => (VARSTORE, BACKLIGHT_LED),
        _ => (VARSTORE, ZERO_LED),
    }
}

/// Lighting command family: keyboards, keypads and mice follow the OpenRazer facts only.
/// Headsets and mousepads use the extended matrix (class 0x0F); other categories follow the
/// catalog per-key flag.
pub fn uses_extended_matrix(spec: &DeviceSpec) -> bool {
    if is_keyboard_or_mouse(spec) {
        return device_facts(spec).and_then(|f| f.lighting).map(|l| l.extended).unwrap_or(false);
    }
    match spec.category {
        DeviceCategory::Mousepad | DeviceCategory::Headset => true,
        _ => spec.capabilities.per_key,
    }
}

/// Polling command family: keyboards, keypads and mice follow the OpenRazer facts only.
/// Other categories use the HyperPolling command when they list 250 Hz or 8000 Hz.
pub fn uses_high_polling(spec: &DeviceSpec) -> bool {
    if is_keyboard_or_mouse(spec) {
        return device_facts(spec).and_then(|f| f.poll).map(|p| p.high).unwrap_or(false);
    }
    spec.capabilities.polling_rates.iter().any(|r| *r == 250 || *r == 8000)
}

/// Build custom-frame reports for non keyboard/mouse devices (headsets, mousepads,
/// accessories). Extended-matrix devices send one extended row; standard-matrix devices use
/// the standard row command (class 0x03, id 0x0B, 22 RGB LEDs per report).
pub fn custom_frame_reports(tx: u8, spec: &DeviceSpec, colors: &[[u8; 3]]) -> Result<Vec<RazerReport>, String> {
    if is_keyboard_or_mouse(spec) {
        return Err(format!("Per-key custom frames are not sent to {} in this build.", spec.name));
    }
    if !uses_extended_matrix(spec) {
        return custom_frame_single_row(tx, 0, colors);
    }
    custom_frame_row_extended(tx, 0, 0, colors)
}

/// Check a macro step before live playback starts. Key names and chords must parse to a real
/// key; this is the same parser the UI uses, so an invalid step fails with a clear error.
fn validate_live_macro_event(kind: &MacroEventKind) -> Result<(), String> {
    match kind {
        MacroEventKind::KeyTap(k) | MacroEventKind::KeyDown(k) | MacroEventKind::KeyUp(k) => {
            if crate::core::macro_engine::parse_keystroke(k).is_none() {
                return Err(format!("'{}'", k.trim()));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn run_live_event(kind: &MacroEventKind) -> Result<(), String> {
    match kind {
        MacroEventKind::KeyTap(key) => {
            if platform::send_key_chord(key).is_err() {
                if let Some((mods, usage)) = parse_keystroke(key) {
                    let name = format!("{:02X}:{usage}", mods);
                    return Err(format!("Key '{name}' could not be injected on this layout."));
                }
                return Err(format!("Unknown key '{key}'."));
            }
            Ok(())
        }
        MacroEventKind::KeyDown(key) => platform::send_key_state(key, false),
        MacroEventKind::KeyUp(key) => platform::send_key_state(key, true),
        MacroEventKind::MouseClick(b) => {
            platform::send_mouse_button(b.label(), true)?;
            platform::send_mouse_button(b.label(), false)
        }
        MacroEventKind::MouseDown(b) => platform::send_mouse_button(b.label(), true),
        MacroEventKind::MouseUp(b) => platform::send_mouse_button(b.label(), false),
        MacroEventKind::MouseMove(dx, dy) => platform::send_mouse_move(*dx, *dy),
        MacroEventKind::Scroll(notches) => platform::send_scroll(*notches),
        MacroEventKind::Delay => Ok(()),
        MacroEventKind::Text(text) => platform::send_text_unicode(text),
    }
}

/// Human-readable safety status for the UI.
pub fn safety_summary(engine: &DriverEngine, data: &AppData) -> Vec<(String, bool, String)> {
    let live = engine.safety.mode() == EngineMode::LiveArmed;
    let transport = platform::live_transport_supported();
    let game_blocking_idle = !data.settings.block_during_games || engine.game_running().is_none();
    vec![
        (
            "Connection mode".into(),
            live,
            if live { "Live - writes go to hardware".into() } else { "Live HID transport unavailable".into() },
        ),
        (
            "HID transport".into(),
            transport,
            if transport { "Windows HID ready".into() } else { "Unavailable on this OS".into() },
        ),
        (
            "Razer Synapse".into(),
            true,
            if engine.synapse_running() {
                "Running (does not block Synapsis)".into()
            } else {
                "Not detected".into()
            },
        ),
        (
            "Pause in games".into(),
            game_blocking_idle,
            if !data.settings.block_during_games {
                "OFF - writes allowed during games".into()
            } else {
                match engine.game_running() {
                    Some(g) => format!("ON - paused while {g} runs"),
                    None => "ON - no game detected".into(),
                }
            },
        ),
        (
            "Audio HID block".into(),
            !data.settings.audio_guard,
            if data.settings.audio_guard {
                "ON - audio-category HID writes skipped".into()
            } else {
                "OFF - audio device lighting works".into()
            },
        ),
        (
            "Audio endpoints".into(),
            !data.settings.audio_guard && engine.game_running().is_none(),
            if data.settings.audio_guard {
                "Blocked - Audio Guard ON".into()
            } else if let Some(g) = engine.game_running() {
                format!("Blocked - {g} runs")
            } else {
                "On demand for Kraken V4 (Audio tab)".into()
            },
        ),
    ]
}

pub fn default_button_label(button: MacroButton) -> &'static str {
    button.label()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::catalog::spec_for_pid;

    fn headset() -> DeviceSpec {
        spec_for_pid(0x056C).unwrap()
    }

    fn keyboard() -> DeviceSpec {
        // BlackWidow V4 Pro: extended matrix, per-key, HyperPolling up to 8000 Hz.
        spec_for_pid(0x028D).expect("BlackWidow V4 Pro in catalog")
    }

    #[test]
    fn live_mode_is_default_and_test_mode_blocks_writes() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        if platform::live_transport_supported() {
            assert!(!engine.safety.sim_mode);
            assert!(engine.safety.armed);
            assert_eq!(engine.safety.mode(), EngineMode::LiveArmed);
            assert_eq!(engine.block_reason(None, &data), None);
        } else {
            assert_eq!(engine.block_reason(None, &data), Some(BlockReason::TransportUnavailable));
        }
        engine.safety.disarm();
        assert_eq!(engine.safety.mode(), EngineMode::Simulated);
        assert_eq!(engine.block_reason(None, &data), Some(BlockReason::SimulationOnly));
    }

    #[test]
    fn optional_guards_block_only_when_enabled() {
        let mut engine = DriverEngine::new();
        let mut data = AppData::default();
        if !platform::live_transport_supported() {
            return;
        }
        assert_eq!(engine.block_reason(Some(&headset()), &data), None);

        engine.apply_processes(vec!["RazerAppEngine.exe".into(), "explorer.exe".into()], &data);
        assert_eq!(engine.block_reason(Some(&headset()), &data), None);

        engine.apply_processes(vec!["cod.exe".into()], &data);
        assert_eq!(engine.block_reason(None, &data), None);
        data.settings.block_during_games = true;
        assert_eq!(engine.block_reason(None, &data), Some(BlockReason::GameRunning("cod.exe".into())));

        engine.apply_processes(vec!["explorer.exe".into()], &data);
        assert_eq!(engine.block_reason(Some(&headset()), &data), None);
        data.settings.audio_guard = true;
        assert_eq!(engine.block_reason(Some(&headset()), &data), Some(BlockReason::AudioGuard));
        assert_eq!(engine.block_reason(Some(&keyboard()), &data), None);
        data.settings.audio_guard = false;
        assert_eq!(engine.block_reason(Some(&headset()), &data), None);
    }

    #[test]
    fn simulated_lighting_sends_valid_reports_and_logs() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let mut data = AppData::default();
        let spec = keyboard();
        let settings = data.settings_for_device("KB", &spec).clone();
        let result = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(result.contains("reports"));
        assert!(engine.logs.iter().any(|l| l.level == LogLevel::Tx));
        assert!(engine.logs.iter().any(|l| l.level == LogLevel::Rx));
        assert_eq!(engine.logs.back().unwrap().text.contains("Success"), true);
        // Simulation must not require a live interface.
        let perf = engine.apply_performance(&spec, &settings, None, &data).unwrap();
        assert!(perf.contains("polling"));
        // Mapping with a published hardware slot works.
        let mut binding = ControlBinding {
            id: "caps".into(),
            label: "Caps Lock".into(),
            hardware_code: 0x1E,
            action: MappingAction::Keystroke("Ctrl+C".into()),
            hypershift: false,
            locked: false,
        };
        assert!(engine.apply_mapping(&spec, &binding, 1, false, &settings, None, None, &data).is_ok());
        binding.action = MappingAction::Default;
        assert!(engine.apply_mapping(&spec, &binding, 1, false, &settings, None, None, &data).is_err());
    }

    #[test]
    fn simulated_software_effect_sends_static_base_for_keyboard() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let mut data = AppData::default();
        let spec = keyboard();
        let mut settings = data.settings_for_device("KB2", &spec).clone();
        settings.lighting.effect = EffectSpec::preset(EffectKind::Gradient);
        let msg = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(msg.contains("Gradient"), "{msg}");
        assert!(msg.contains("per-key frames are not sent"), "{msg}");
        // Static base colour + brightness = 2 reports; no custom-frame rows.
        assert_eq!(engine.logs.iter().filter(|l| l.level == LogLevel::Tx).count(), 2);
    }

    #[test]
    fn simulated_info_and_battery() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let data = AppData::default();
        let spec = headset();
        let info = engine.query_info(&spec, None, &data).unwrap();
        assert_eq!(info.firmware, (1, 0, 0, 0));
        assert!(info.serial.starts_with("SYN-056C"));
        let (pct, charging) = engine.query_battery(&spec, None, &data).unwrap();
        assert_eq!((pct, charging), (76, false));
    }

    #[test]
    fn live_macro_blocked_in_test_mode_or_when_game_pause_is_on() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        let macro_def = MacroDef::new("m1", "Test");
        if !platform::live_transport_supported() {
            assert!(engine.play_macro_live(&macro_def, &data).is_err());
            return;
        }
        engine.safety.disarm();
        assert!(engine.play_macro_live(&macro_def, &data).is_err());
        engine.safety.arm().unwrap();
        let mut pause = data.clone();
        pause.settings.block_during_games = true;
        engine.apply_processes(vec!["cod.exe".into()], &pause);
        assert!(engine.play_macro_live(&macro_def, &pause).unwrap_err().contains("cod.exe"));
        engine.apply_processes(vec!["explorer.exe".into()], &data);
        engine.safety.disarm();
    }

    #[test]
    fn live_macro_refuses_while_game_runs_even_with_pause_switch_off() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        assert!(!data.settings.block_during_games);
        let macro_def = MacroDef::new("m1", "Test");
        // Unlinked fullscreen foreground app counts as a running game.
        engine.apply_detection(
            vec!["explorer.exe".into(), "jedisurvivor.exe".into()],
            Some("JediSurvivor.exe".into()),
            &data,
        );
        assert_eq!(engine.game_running(), Some("jedisurvivor.exe"));
        if platform::live_transport_supported() {
            let err = engine.play_macro_live(&macro_def, &data).expect_err("game must refuse live macro");
            assert!(err.contains("jedisurvivor.exe"), "{err}");
            assert!(err.contains("Nothing was sent"), "{err}");
            assert!(!engine.macro_running(), "no live macro may start while a game runs");
            assert!(engine.logs.iter().any(|l| l.level == LogLevel::Warn && l.text.contains("blocked") && l.text.contains("jedisurvivor.exe")));
        }
        // The worker-level guard also stops on games with the Pause writes in games switch OFF.
        engine.apply_detection(vec!["explorer.exe".into(), "cod.exe".into()], None, &data);
        let mut latch = Vec::new();
        assert!(!live_macro_guard_ok_for(&data, &["explorer.exe".into(), "cod.exe".into()], None, &mut latch));
        let mut latch = Vec::new();
        assert!(live_macro_guard_ok_for(&data, &["explorer.exe".into(), "synapsis.exe".into()], Some("synapsis.exe"), &mut latch));
        // Fullscreen latch: the app keeps blocking after alt-tab while the process is alive.
        let mut latch = Vec::new();
        let game = vec!["explorer.exe".into(), "SomeGame-Win64-Shipping.exe".into()];
        assert!(!live_macro_guard_ok_for(&data, &game, Some("SomeGame-Win64-Shipping.exe"), &mut latch));
        let after_alt_tab = vec!["explorer.exe".into(), "synapsis.exe".into(), "SomeGame-Win64-Shipping.exe".into()];
        assert!(!live_macro_guard_ok_for(&data, &after_alt_tab, Some("synapsis.exe"), &mut latch));
        assert!(live_macro_guard_ok_for(&data, &["explorer.exe".into(), "synapsis.exe".into()], Some("synapsis.exe"), &mut latch));
    }

    #[test]
    fn kraken_v4_64byte_protocol_simulates_queries_and_lighting() {
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired in catalog");
        let info = engine.query_info(&spec, None, &data).unwrap();
        assert_eq!(info.firmware, (1, 0, 0, 0));
        assert_eq!(info.serial, "SYN-056B-SIM000");
        let (pct, charging) = engine.query_battery(&spec, None, &data).unwrap();
        assert_eq!(pct, 76);
        assert!(!charging);
        let settings = data.settings_for_device_ref("det-056B", &spec).clone();
        let msg = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(msg.contains("64-byte Kraken frame"), "unexpected message: {msg}");
        let colors = vec![[1u8, 2, 3]; 9];
        let msg = engine.apply_custom_colors(&spec, &colors, None, &data).unwrap();
        assert!(msg.contains("64-byte Kraken frame"), "unexpected message: {msg}");
    }

    #[test]
    fn kraken_wired_static_push_runs_host_control_sequence_and_logs_full_frames() {
        let mut data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut settings = data.settings_for_device("det-056B", &spec).clone();
        settings.lighting.enabled = true;
        settings.lighting.brightness = 100;
        let mut fx = EffectSpec::preset(EffectKind::Static);
        fx.params.color1 = [255, 0, 0];
        settings.lighting.effect = fx.clone();
        let msg = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(msg.contains("Static effect sent"), "{msg}");
        assert!(msg.contains("5 reports"), "{msg}");
        let tx: Vec<&str> = engine
            .logs
            .iter()
            .filter(|l| l.level == LogLevel::Tx)
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(tx.len(), 5, "{tx:?}");
        assert!(tx[0].contains("Kraken connect (host session)"), "{}", tx[0]);
        assert!(tx[1].contains("Kraken take lighting control"), "{}", tx[1]);
        assert!(tx[2].contains("Kraken brightness"), "{}", tx[2]);
        assert!(tx[3].contains("Kraken direct frame"), "{}", tx[3]);
        assert!(tx[4].contains("Kraken static effect"), "{}", tx[4]);
        // Every TX line carries the report id, report size, transaction id and all 64 bytes.
        for line in &tx {
            assert!(line.contains("report_id=0x02 size=64"), "{line}");
            assert!(line.contains("seq=0x"), "{line}");
            let frame_hex = line.split("frame=").nth(1).expect("frame hex in log");
            assert_eq!(frame_hex.split(' ').count(), 64, "{line}");
        }
        // Exact bytes of the first push: seq 0x60..0x64, data size, command bytes and checksum.
        let connect = k64_connect_frame(0, 0x00);
        let force = k64_force_chroma_frame(1, 0x00, true);
        let bright = k64_brightness_frame(2, 0x00, 255);
        let direct = k64_direct_frame(3, 0x00, &vec![[255u8, 0, 0]; 9]).unwrap();
        let effect = k64_mode_frame(4, 0x00, 0x01);
        for (line, frame) in tx.iter().zip([connect, force, bright, direct, effect]) {
            assert!(line.contains(&hex_compact(&frame)), "{line}");
        }
        assert_eq!(&connect[10..13], &[0x02, 0x00, 0x00]);
        assert_eq!(&force[10..14], &[0xE8, 0x00, 0x01, 0x01]);
        assert_eq!(&effect[10..14], &[0xC0, 0x00, 0x01, 0x01]);
    }

    #[test]
    fn lighting_takeover_retry_is_only_for_the_first_push_on_a_new_session() {
        assert!(DriverEngine::k64_retry_after_push(true, true));
        assert!(!DriverEngine::k64_retry_after_push(true, false));
        assert!(!DriverEngine::k64_retry_after_push(false, true));
        assert!(!DriverEngine::k64_retry_after_push(false, false));
    }

    #[test]
    fn kraken_stream_plan_covers_animated_effects_and_logs_milliseconds() {
        // Only Off and Static are one frame; every animated effect, including Wave, streams.
        assert!(!k64_effect_streams(EffectKind::Off));
        assert!(!k64_effect_streams(EffectKind::Static));
        assert!(k64_effect_streams(EffectKind::Wave));
        for kind in EffectKind::all_quick() {
            if !matches!(kind, EffectKind::Off | EffectKind::Static) {
                assert!(k64_effect_streams(kind), "{kind:?} should stream");
            }
        }
        assert_eq!(KRAKEN_STREAM_INTERVAL, Duration::from_millis(40));
        // Log timestamps carry milliseconds so frame spacing can be checked from the log.
        let engine = DriverEngine::new();
        let label = engine.elapsed_label();
        assert_eq!(label.len(), 9, "{label}");
        assert_eq!(&label[2..3], ":", "{label}");
        assert_eq!(&label[5..6], ".", "{label}");
        assert!(!engine.kraken_stream_active());
        assert!(engine.kraken_stream_status_for(0x056B, Some("none")).is_none());
        // In simulated mode (tests and --self-check only) no stream starts, and the push
        // message does not claim one.
        let mut data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut settings = data.settings_for_device("det-056B", &spec).clone();
        settings.lighting.enabled = true;
        settings.lighting.brightness = 100;
        settings.lighting.effect = EffectSpec::preset(EffectKind::Breathing);
        let msg = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(msg.contains("Breathing effect sent"), "{msg}");
        assert!(!msg.contains("Streaming"), "{msg}");
        assert!(!engine.kraken_stream_active());
        // Stopping with no active stream is a no-op.
        let before = engine.logs.len();
        engine.stop_kraken_stream("nothing to stop");
        assert_eq!(engine.logs.len(), before);
    }

    #[test]
    fn kraken_stream_stop_and_status_are_scoped_to_the_streaming_device() {
        // Build a synthetic stream state without touching hardware: stop/status logic is pure.
        let spec_b = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let spec_c = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle");
        let mut iface_b = HidInterface::default();
        iface_b.device_path = "test-path-056b".into();
        iface_b.vendor_id = 0x1532;
        iface_b.product_id = 0x056B;
        iface_b.usage_page = 0xFF14;
        iface_b.usage = 1;
        let mut iface_c = iface_b.clone();
        iface_c.device_path = "test-path-056c".into();
        iface_c.product_id = 0x056C;
        let make_stream = || KrakenStream {
            iface: iface_b.clone(),
            spec: spec_b.clone(),
            effect: EffectSpec::preset(EffectKind::Spectrum),
            brightness: 100,
            started: Instant::now(),
            next_due: Instant::now() + KRAKEN_STREAM_INTERVAL,
            frames_sent: 7,
            last_summary_log: Instant::now(),
            last_summary_frames: 0,
        };
        let mut engine = DriverEngine::new();
        engine.kraken_stream = Some(make_stream());
        // The dongle does not own the stream: its status is absent and a dongle-scoped stop
        // leaves the wired stream active.
        assert!(engine.kraken_stream_status_for(0x056C, Some("test-path-056c")).is_none());
        assert!(engine.kraken_stream_status_for(0x056B, Some("test-path-056b")).is_some());
        engine.stop_kraken_stream_for(0x056C, Some("test-path-056c"), "dongle push");
        assert!(engine.kraken_stream_active());
        engine.stop_kraken_stream_for(0x056B, Some("test-path-other"), "other path");
        assert!(engine.kraken_stream_active());
        engine.stop_kraken_stream_for(0x056B, None, "no path");
        assert!(engine.kraken_stream_active());
        // The owning device stops it and the log carries the frame count and reason.
        engine.stop_kraken_stream_for(0x056B, Some("test-path-056b"), "owning device push");
        assert!(!engine.kraken_stream_active());
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken stream stopped after 7 frames") && l.text.contains("owning device push")), "{:?}", engine.logs.back().map(|l| &l.text));
        // A dongle push on a simulated engine never stops another device's stream either.
        let mut data = AppData::default();
        engine.safety.disarm();
        engine.kraken_stream = Some(make_stream());
        let mut dongle_settings = data.settings_for_device("det-056C", &spec_c).clone();
        dongle_settings.lighting.effect = EffectSpec::preset(EffectKind::Wave);
        let _ = engine.apply_lighting(&spec_c, &dongle_settings, None, &data);
        assert!(engine.kraken_stream_active(), "a dongle push must not stop the wired stream");
    }

    #[test]
    fn kraken_newest_wired_lighting_push_replaces_pending_retry() {
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let dongle = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle");
        let mut iface = HidInterface::default();
        iface.device_path = "test\\kraken-056b".into();
        iface.product_id = 0x056B;
        let red = k64_direct_frame(3, 0x00, &vec![[255u8, 0, 0]; 9]).unwrap();
        let blue = k64_direct_frame(4, 0x00, &vec![[0u8, 0, 255]; 9]).unwrap();
        let effect = k64_mode_frame(5, 0x00, 0x01);
        // A first live push schedules the 1.5 s repeat pair.
        let first = DriverEngine::k64_lighting_retry_for(0x056B, EngineMode::LiveArmed, Some(&iface), &spec, red, effect)
            .expect("wired live push schedules a retry");
        assert_eq!(first.frame, red);
        assert_eq!(first.spec.pid, 0x056B);
        assert_eq!(first.effect, effect);
        // A second push inside the 1.5 s window replaces the plan: the newest colour wins.
        let second = DriverEngine::k64_lighting_retry_for(0x056B, EngineMode::LiveArmed, Some(&iface), &spec, blue, effect)
            .expect("second wired live push schedules a retry");
        assert_eq!(second.frame, blue);
        assert_ne!(second.frame, first.frame);
        // Simulated mode, a missing interface and the 0x056C dongle never schedule a repeat.
        assert!(DriverEngine::k64_lighting_retry_for(0x056B, EngineMode::Simulated, Some(&iface), &spec, blue, effect).is_none());
        assert!(DriverEngine::k64_lighting_retry_for(0x056B, EngineMode::LiveArmed, None, &spec, blue, effect).is_none());
        assert!(DriverEngine::k64_lighting_retry_for(dongle.pid, EngineMode::LiveArmed, Some(&iface), &dongle, blue, effect).is_none());
    }

    #[test]
    fn kraken_frame_effects_and_studio_share_the_same_static_effect_path() {
        let mut data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut settings = data.settings_for_device("det-056B", &spec).clone();
        settings.lighting.enabled = true;
        settings.lighting.effect = EffectSpec::preset(EffectKind::Breathing);
        let msg = engine.apply_lighting(&spec, &settings, None, &data).unwrap();
        assert!(msg.contains("Breathing effect sent"), "{msg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken static effect")), "frame effects select the static effect");
        let msg = engine.apply_studio(&spec, &data.studio, None, &data).unwrap();
        assert!(msg.contains("Custom frame sent"), "{msg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken custom frame")), "studio uses the custom frame label");
        assert!(engine.logs.iter().filter(|l| l.text.contains("Kraken static effect")).count() >= 2);
    }

    #[test]
    fn log_file_appends_frame_lines() {
        let path = std::env::temp_dir().join(format!("synapsis-log-test-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut engine = DriverEngine::new();
        engine.set_log_file(path.clone());
        engine.log(LogLevel::Info, "hello log file");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(text.contains("INFO hello log file"), "{text}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn log_rotation_caps_main_file_with_one_backup() {
        let dir = std::env::temp_dir().join(format!("synapsis-log-rotate-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("synapsis.log");
        let cap = 620u64;
        // Each line is 3 + 200 bytes plus the newline, so three lines fit and the fourth rotates.
        for i in 0..6 {
            append_rotated_log_line_with_cap(&path, &format!("{i:02} {}", "x".repeat(200)), cap);
        }
        let current = std::fs::metadata(&path).unwrap().len();
        let backup = rotated_log_path(&path);
        let backup_len = std::fs::metadata(&backup).unwrap().len();
        assert!(current > 0 && current <= cap, "current log is {current} bytes, cap {cap}");
        assert!(backup_len > 0 && backup_len <= cap, "backup log is {backup_len} bytes, cap {cap}");
        assert!(!rotated_log_path(&backup).exists(), "only one rotated backup is kept");
        assert_eq!(LOG_FILE_CAP_BYTES, 2 * 1024 * 1024);
        let current_text = std::fs::read_to_string(&path).unwrap();
        let backup_text = std::fs::read_to_string(&backup).unwrap();
        assert!(current_text.contains("05 x") && !current_text.contains("00 x"), "{current_text}");
        assert!(backup_text.contains("02 x") && !backup_text.contains("05 x"), "{backup_text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_frame_lines_go_to_frames_log_and_errors_stay_in_main_log() {
        let dir = std::env::temp_dir().join(format!("synapsis-stream-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("synapsis.log");
        let frames = frames_log_path(&main);
        assert_eq!(frames.file_name().and_then(|n| n.to_str()), Some("synapsis-frames.log"));
        let mut engine = DriverEngine::new();
        engine.set_log_file(main.clone());
        engine.log(LogLevel::Info, "Kraken stream started: test");
        for i in 1..=5 {
            engine.log(
                LogLevel::Tx,
                format!("Kraken stream frame #{i} (Spectrum Cycling) t=0.{i:03}s [Kraken 64-byte live] frame={}", "00".repeat(64)),
            );
            engine.log(
                LogLevel::Rx,
                format!("Kraken stream frame #{i} (Spectrum Cycling) t=0.{i:03}s -> 64-byte output report written (no reply expected)."),
            );
        }
        engine.log(
            LogLevel::Error,
            "Kraken stream frame #6 (Spectrum Cycling) t=0.240s: WriteFile failed (error 5).",
        );
        engine.log(LogLevel::Warn, "Kraken stream stopped after 6 frames: send failed: WriteFile failed (error 5).");
        // Round 22: visualizer TX/RX frame lines also go to the frames log only.
        engine.log(LogLevel::Tx, "Visualizer frame [Kraken 64-byte live] frame=00010203");
        engine.log(LogLevel::Rx, "Visualizer frame -> 64-byte output report written (no reply expected).");
        let main_text = std::fs::read_to_string(&main).unwrap();
        assert!(main_text.contains("Kraken stream started: test"), "{main_text}");
        assert!(main_text.contains("WriteFile failed (error 5)"), "{main_text}");
        assert!(main_text.contains("Kraken stream stopped after 6 frames"), "{main_text}");
        assert!(!main_text.contains("no reply expected"), "{main_text}");
        assert!(!main_text.contains("Visualizer frame"), "{main_text}");
        let frames_text = std::fs::read_to_string(&frames).unwrap();
        assert!(frames_text.contains("Kraken stream frame #5"), "{frames_text}");
        assert!(frames_text.contains("Visualizer frame"), "{frames_text}");
        assert!(frames_text.contains("no reply expected"), "{frames_text}");
        assert!(!frames_text.contains("WriteFile failed"), "{frames_text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn poll_kraken_stream_reports_error_and_stops_when_session_is_missing() {
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut iface = HidInterface::default();
        iface.device_path = "test-path-missing-session".into();
        iface.vendor_id = 0x1532;
        iface.product_id = 0x056B;
        iface.usage_page = 0xFF14;
        iface.usage = 1;
        let now = Instant::now();
        let mut engine = DriverEngine::new();
        engine.kraken_stream = Some(KrakenStream {
            iface,
            spec,
            effect: EffectSpec::preset(EffectKind::Spectrum),
            brightness: 100,
            started: now,
            next_due: now,
            frames_sent: 0,
            last_summary_log: now,
            last_summary_frames: 0,
        });
        let data = AppData::default();
        let message = engine.poll_kraken_stream(&data);
        assert!(!engine.kraken_stream_active(), "stream must stop when the held session is missing");
        let message = message.expect("failure must return a toast message");
        assert!(message.contains("not open for this device"), "{message}");
        assert!(
            engine.logs.iter().any(|l| l.text.contains("Kraken stream stopped") && l.text.contains("the held session is not open for this device")),
            "{:?}",
            engine.logs.back().map(|l| &l.text)
        );
    }

    #[test]
    fn custom_frame_layouts() {
        // Keyboards and mice refuse per-key custom frames: the preview grid is not their key map.
        let kb = keyboard();
        let colors = vec![[1u8, 2, 3]; 75];
        assert!(custom_frame_reports(0x1F, &kb, &colors).is_err());
        // Headsets send one extended row on the ring.
        let h = headset();
        let ring = vec![[9u8, 9, 9]; 9];
        let reports = custom_frame_reports(0x1F, &h, &ring).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].arguments[..5], [0, 0, 0, 0, 8]);
        // Standard-matrix non keyboard/mouse targets use the OpenRazer row command (0x03/0x0B).
        let other = crate::core::catalog::generic_spec(0xF00D, DeviceCategory::Other);
        let rows = custom_frame_reports(0x3F, &other, &[[5u8, 6, 7]; 25]).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].command_class, rows[0].command_id, rows[0].data_size), (0x03, 0x0B, 70));
        assert_eq!(&rows[0].arguments[..4], &[0xFF, 0x00, 0x00, 0x15]);
        assert_eq!(&rows[0].arguments[4..7], &[5, 6, 7]);
        assert_eq!(&rows[1].arguments[..4], &[0xFF, 0x00, 0x16, 0x18]);
    }

    #[test]
    fn audio_guard_covers_microphone_and_unknown_audio_names() {
        let mut engine = DriverEngine::new();
        let mut data = AppData::default();
        data.settings.audio_guard = true;
        if !platform::live_transport_supported() {
            return;
        }
        engine.apply_processes(vec!["explorer.exe".into()], &data);

        let mut mic = keyboard();
        mic.category = DeviceCategory::Microphone;
        mic.name = "Test Microphone".into();
        assert_eq!(engine.block_reason(Some(&mic), &data), Some(BlockReason::AudioGuard));

        let mut unknown_audio = keyboard();
        unknown_audio.category = DeviceCategory::Other;
        unknown_audio.name = "Razer Seiren V3 Chroma".into();
        assert_eq!(engine.block_reason(Some(&unknown_audio), &data), Some(BlockReason::AudioGuard));

        let mut unknown_other = keyboard();
        unknown_other.category = DeviceCategory::Other;
        unknown_other.name = "Razer Unknown Gadget".into();
        assert_eq!(engine.block_reason(Some(&unknown_other), &data), None);
        engine.cancel_macro();
        engine.safety.disarm();
    }

    /// Decode the 90-byte report from the newest TX log entry whose label contains `label_part`.
    fn logged_tx(engine: &DriverEngine, label_part: &str) -> [u8; 90] {
        let entry = engine
            .logs
            .iter()
            .rev()
            .find(|l| l.level == LogLevel::Tx && l.text.contains(label_part))
            .unwrap_or_else(|| panic!("no TX log with label '{label_part}'"));
        let dump = entry.hex.as_ref().expect("TX log hex dump");
        let mut bytes = Vec::new();
        for line in dump.lines() {
            let body = line.get(6..).unwrap_or("").split(" |").next().unwrap_or("");
            for tok in body.split_whitespace() {
                if tok.len() == 2 {
                    if let Ok(b) = u8::from_str_radix(tok, 16) {
                        bytes.push(b);
                    }
                }
            }
        }
        assert_eq!(bytes.len(), 90, "TX log must hold a full 90-byte report: {dump}");
        let mut out = [0u8; 90];
        out.copy_from_slice(&bytes);
        out
    }

    #[test]
    fn keyboard_lighting_follows_openrazer_facts() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let data = AppData::default();
        let bw = spec_for_pid(0x028D).expect("BlackWidow V4 Pro in catalog");
        assert!(bw.capabilities.per_key && bw.capabilities.lighting);
        assert!(uses_extended_matrix(&bw) && uses_high_polling(&bw));
        let mut settings = data.settings_for_device_ref("kb-test", &bw).clone();
        settings.lighting.effect = EffectSpec::preset(EffectKind::Static);
        settings.lighting.effect.params.color1 = [10, 20, 30];
        settings.lighting.brightness = 100;
        engine.apply_lighting(&bw, &settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!(effect[1], 0x1F, "transaction id from the OpenRazer switch");
        assert_eq!((effect[5], effect[6], effect[7]), (0x09, 0x0F, 0x02));
        assert_eq!(&effect[8..17], &[VARSTORE, BACKLIGHT_LED, 0x01, 0x00, 0x00, 0x01, 10, 20, 30]);
        let bright = logged_tx(&engine, "Set brightness");
        assert_eq!((bright[5], bright[6], bright[7]), (0x03, 0x0F, 0x04));
        assert_eq!(&bright[8..11], &[VARSTORE, BACKLIGHT_LED, 0xFF]);

        // Off uses the confirmed extended none encoding (6 data bytes, tx 0x1F).
        settings.lighting.effect = EffectSpec::preset(EffectKind::Off);
        let msg = engine.apply_lighting(&bw, &settings, None, &data).unwrap();
        assert!(msg.contains("Lighting off"), "{msg}");
        let off = logged_tx(&engine, "Lighting off");
        assert_eq!((off[1], off[5], off[6], off[7]), (0x1F, 0x06, 0x0F, 0x02));
        assert_eq!(&off[8..14], &[VARSTORE, BACKLIGHT_LED, 0, 0, 0, 0]);

        // Software effects on keyboards: preview only; a static base colour is sent.
        let before = engine.logs.len();
        let mut grad = EffectSpec::preset(EffectKind::Gradient);
        grad.params.color1 = [4, 5, 6];
        settings.lighting.effect = grad;
        let msg = engine.apply_lighting(&bw, &settings, None, &data).unwrap();
        assert!(msg.contains("Gradient") && msg.contains("per-key frames are not sent"), "{msg}");
        let tx_count = engine.logs.iter().skip(before).filter(|l| l.level == LogLevel::Tx).count();
        assert_eq!(tx_count, 2, "static base + brightness only");
        let base = logged_tx(&engine, "Static base for software effect");
        assert_eq!((base[5], base[6], base[7]), (0x09, 0x0F, 0x02));
        assert_eq!(&base[8..17], &[VARSTORE, BACKLIGHT_LED, 0x01, 0x00, 0x00, 0x01, 4, 5, 6]);
        let cerr = engine.apply_custom_colors(&bw, &[[1, 2, 3]; 9], None, &data).unwrap_err();
        assert!(cerr.contains("Per-key custom frames are not sent"), "{cerr}");

        // Cynosa Chroma (0x022A) is an extended-matrix keyboard with tx 0x3F; no polling fact.
        let cynosa = spec_for_pid(0x022A).expect("Cynosa Chroma in catalog");
        assert!(uses_extended_matrix(&cynosa) && !uses_high_polling(&cynosa));
        assert!(cynosa.capabilities.lighting && cynosa.capabilities.polling_rates.is_empty());
        settings.lighting.effect = EffectSpec::preset(EffectKind::Off);
        engine.apply_lighting(&cynosa, &settings, None, &data).unwrap();
        let off = logged_tx(&engine, "Lighting off");
        assert_eq!(off[1], 0x3F);
        let perr = engine.apply_performance(&cynosa, &settings, None, &data).unwrap_err();
        assert!(perr.contains("no bus-writable performance fields"), "{perr}");
        let rerr = engine.read_polling_rate(&cynosa, None, &data).unwrap_err();
        assert!(rerr.contains("no polling-rate command"), "{rerr}");

        // Standard-matrix keyboard: Orbweaver Chroma (0x0207) has static facts only, tx 0x3F.
        let orb = spec_for_pid(0x0207).expect("Orbweaver Chroma in catalog");
        assert!(!uses_extended_matrix(&orb), "standard matrix from facts");
        settings.lighting.effect = EffectSpec::preset(EffectKind::Static);
        settings.lighting.effect.params.color1 = [10, 20, 30];
        engine.apply_lighting(&orb, &settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Standard matrix effect");
        assert_eq!((effect[1], effect[5], effect[6], effect[7]), (0x3F, 0x04, 0x03, 0x0A));
        assert_eq!(&effect[8..12], &[0x06, 10, 20, 30]);
        let bright = logged_tx(&engine, "Set brightness");
        assert_eq!((bright[1], bright[5], bright[6], bright[7]), (0x3F, 0x03, 0x03, 0x03));
        assert_eq!(&bright[8..11], &[VARSTORE, BACKLIGHT_LED, 0xFF]);
        settings.lighting.effect = EffectSpec::preset(EffectKind::Off);
        let err = engine.apply_lighting(&orb, &settings, None, &data).unwrap_err();
        assert!(err.contains("no lighting-off command"), "{err}");

        // BlackWidow V4 X (0x0293): facts list only Static and Reactive (static tx 0x3F);
        // Spectrum uses a different tx in OpenRazer, so this build does not send it.
        let v4x = spec_for_pid(0x0293).expect("BlackWidow V4 X in catalog");
        settings.lighting.effect = EffectSpec::preset(EffectKind::Spectrum);
        let err = engine.apply_lighting(&v4x, &settings, None, &data).unwrap_err();
        assert!(err.contains("no Spectrum Cycling effect command"), "{err}");
    }

    #[test]
    fn ornata_read_back_matches_the_stored_effect_bytes() {
        // Live Ornata V3 GET 0x82 replies after each write (firmware 2.2): the keyboard stores
        // exactly the bytes of the SET, so the read-back compares the full argument list.
        // The Ornata encoding swaps the Wave direction code (see below).
        let ornata = spec_for_pid(0x02A1).expect("Ornata V3 in catalog");
        let sw = wave_direction_swapped(&ornata);
        assert!(sw);
        let mut st = EffectSpec::preset(EffectKind::Static);
        st.params.color1 = [0x44, 0xF0, 0x8A];
        let sent = extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &st);
        assert_eq!(sent, vec![0x01, 0x05, 0x01, 0x00, 0x00, 0x01, 0x44, 0xF0, 0x8A]);
        let got = [0x01, 0x05, 0x01, 0x00, 0x00, 0x01, 0x44, 0xF0, 0x8A];
        assert!(ornata_effect_matches(&sent, &got));
        // A colour-only change the keyboard did not apply is caught.
        let mut red = st.clone();
        red.params.color1 = [0xFF, 0x00, 0x00];
        let red_sent = extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &red);
        assert!(!ornata_effect_matches(&red_sent, &got));
        // Wave direction: the keyboard stores the byte it is sent ([01 05 04 01 28 00] and
        // [01 05 04 02 28 00] in live replies). An eye check on the real Ornata V3 showed the
        // app's "Left -> right" (then byte 0x01) running right to left on the keys, so the
        // Ornata mapping is swapped: "Left -> right" sends 0x02, "Right -> left" sends 0x01.
        let mut wave = EffectSpec::preset(EffectKind::Wave);
        wave.params.direction = WaveDirection::LeftToRight;
        assert_eq!(extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &wave), vec![0x01, 0x05, 0x04, 0x02, 0x28, 0x00]);
        wave.params.direction = WaveDirection::RightToLeft;
        assert_eq!(extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &wave), vec![0x01, 0x05, 0x04, 0x01, 0x28, 0x00]);
        // Other models keep the OpenRazer codes (0x01 left to right, 0x02 right to left).
        let bw = spec_for_pid(0x028D).expect("BlackWidow V4 in catalog");
        assert!(!wave_direction_swapped(&bw));
        wave.params.direction = WaveDirection::LeftToRight;
        assert_eq!(
            extended_effect_args_for(&bw, VARSTORE, BACKLIGHT_LED, &wave),
            vec![0x01, 0x05, 0x04, 0x01, 0x28, 0x00]
        );
        assert!(ornata_effect_matches(&[0x01, 0x05, 0x04, 0x02, 0x28, 0x00], &[0x01, 0x05, 0x04, 0x02, 0x28, 0x00]));
        assert!(!ornata_effect_matches(&[0x01, 0x05, 0x04, 0x02, 0x28, 0x00], &[0x01, 0x05, 0x04, 0x01, 0x28, 0x00]));
        // Breathing: live replies were single [01 05 02 01 00 01 A2 68 FF], dual
        // [01 05 02 02 00 02 A2 68 FF 2D D4 EF] and random [01 05 02 00 00 00].
        let mut br = EffectSpec::preset(EffectKind::Breathing);
        br.params.random_color = false;
        br.params.two_colors = false;
        br.params.color1 = [0xA2, 0x68, 0xFF];
        assert_eq!(
            extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &br),
            vec![0x01, 0x05, 0x02, 0x01, 0x00, 0x01, 0xA2, 0x68, 0xFF]
        );
        br.params.two_colors = true;
        br.params.color2 = [0x2D, 0xD4, 0xEF];
        assert_eq!(
            extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &br),
            vec![0x01, 0x05, 0x02, 0x02, 0x00, 0x02, 0xA2, 0x68, 0xFF, 0x2D, 0xD4, 0xEF]
        );
        br.params.two_colors = false;
        br.params.random_color = true;
        assert_eq!(extended_effect_args_for(&ornata, VARSTORE, BACKLIGHT_LED, &br), vec![0x01, 0x05, 0x02, 0x00, 0x00, 0x00]);
        // The stuck state on the real keyboard (all-zero read-back) never matches.
        assert!(!ornata_effect_matches(&sent, &[0, 0, 0, 0, 0, 0]));
        assert!(!ornata_effect_matches(&[], &got));
    }

    #[test]
    fn ornata_wave_direction_is_swapped_on_both_send_paths() {
        // Razer Ornata V3: an eye check on the real keyboard showed the OpenRazer "left to
        // right" byte 0x01 running right to left, so the app's "Left -> right" sends 0x02 and
        // "Right -> left" sends 0x01. The Lighting tab (apply_lighting) and the Chroma Effects
        // page (apply_lighting_effect) must both send the swapped byte; other models keep the
        // OpenRazer codes.
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let data = AppData::default();
        let ornata = spec_for_pid(0x02A1).expect("Ornata V3 in catalog");
        let mut settings = data.settings_for_device_ref("ornata-test", &ornata);
        settings.lighting.enabled = true;
        settings.lighting.brightness = 100;
        settings.lighting.effect = EffectSpec::preset(EffectKind::Wave);
        assert_eq!(settings.lighting.effect.params.direction, WaveDirection::LeftToRight);

        // Lighting tab path: Wave Left -> right sends [01 05 04 02 28 00].
        engine.apply_lighting(&ornata, &settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!((effect[1], effect[5], effect[6], effect[7]), (0x1F, 0x06, 0x0F, 0x02));
        assert_eq!(&effect[8..14], &[VARSTORE, BACKLIGHT_LED, 0x04, 0x02, 0x28, 0x00]);

        // Chroma Effects path: Wave Right -> left sends [01 05 04 01 28 00].
        settings.lighting.effect.params.direction = WaveDirection::RightToLeft;
        engine.apply_lighting_effect(&ornata, &settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!(&effect[8..14], &[VARSTORE, BACKLIGHT_LED, 0x04, 0x01, 0x28, 0x00]);

        // Chroma Effects path: Left -> right sends 0x02 again.
        settings.lighting.effect.params.direction = WaveDirection::LeftToRight;
        engine.apply_lighting_effect(&ornata, &settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!(&effect[8..14], &[VARSTORE, BACKLIGHT_LED, 0x04, 0x02, 0x28, 0x00]);

        // A model that keeps the OpenRazer codes still sends 0x01 for Left -> right.
        let bw = spec_for_pid(0x028D).expect("BlackWidow V4 Pro in catalog");
        let mut bw_settings = data.settings_for_device_ref("bw-test", &bw);
        bw_settings.lighting.enabled = true;
        bw_settings.lighting.effect = EffectSpec::preset(EffectKind::Wave);
        engine.apply_lighting_effect(&bw, &bw_settings, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!(&effect[8..14], &[VARSTORE, BACKLIGHT_LED, 0x04, 0x01, 0x28, 0x00]);
    }

    #[test]
    fn mouse_lighting_performance_and_reads_follow_openrazer_facts() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let mut data = AppData::default();

        // DeathAdder V3 (0x00B2): OpenRazer lists no lighting, HyperPolling to 8000 Hz,
        // DPI up to 30000, and tx 0x1F for DPI and polling writes.
        let mouse = spec_for_pid(0x00B2).expect("DeathAdder V3 in catalog");
        assert!(!uses_extended_matrix(&mouse) && !mouse.capabilities.lighting);
        assert!(uses_high_polling(&mouse));
        assert!(mouse.capabilities.dpi);
        assert_eq!(mouse.capabilities.polling_rates, vec![125, 500, 1000, 2000, 4000, 8000]);
        let key = format!("det-{:04X}", mouse.pid);
        let mut settings = data.settings_for_device(&key, &mouse).clone();
        let lerr = engine.apply_lighting(&mouse, &settings, None, &data).unwrap_err();
        assert!(lerr.contains("no whole-device lighting command"), "{lerr}");
        let berr = engine.apply_brightness(&mouse, &settings, None, &data).unwrap_err();
        assert!(berr.contains("no whole-device lighting command"), "{berr}");

        // DPI stage writes: VARSTORE, 1-based active stage, 0-based stage index bytes.
        settings.performance.dpi_stages = vec![800, 1600, 30_000];
        settings.performance.active_dpi_stage = 1;
        settings.performance.polling_rate = 1000;
        let msg = engine.apply_performance(&mouse, &settings, None, &data).unwrap();
        assert!(msg.contains("DPI 1600 (3 stages)"), "{msg}");
        assert!(msg.contains("polling 1000 Hz"), "{msg}");
        let stages = logged_tx(&engine, "Set DPI stages");
        assert_eq!(stages[1], 0x1F);
        assert_eq!((stages[5], stages[6], stages[7]), (38, 0x04, 0x06));
        assert_eq!(&stages[8..12], &[VARSTORE, 0x02, 0x03, 0x00]);
        assert_eq!(&stages[18..25], &[1, 0x06, 0x40, 0x06, 0x40, 0, 0]);
        assert_eq!(&stages[25..32], &[2, 0x75, 0x30, 0x75, 0x30, 0, 0]);
        let dpi = logged_tx(&engine, "Set DPI");
        assert_eq!((dpi[1], dpi[5], dpi[6], dpi[7]), (0x1F, 0x07, 0x04, 0x05));
        assert_eq!(&dpi[8..13], &[VARSTORE, 0x06, 0x40, 0x06, 0x40]);
        // HyperPolling command (class 0x00, id 0x40), tx 0x1F, 1000 Hz code 0x08.
        let poll = logged_tx(&engine, "Set polling rate");
        assert_eq!((poll[1], poll[5], poll[6], poll[7]), (0x1F, 0x02, 0x00, 0x40));
        assert_eq!(&poll[8..10], &[0x00, 0x08]);

        // DPI is clamped to the OpenRazer DPI_MAX (30000 for this model).
        settings.performance.dpi_stages = vec![800, 1000, 60_000];
        settings.performance.active_dpi_stage = 2;
        let msg = engine.apply_performance(&mouse, &settings, None, &data).unwrap();
        assert!(msg.contains("DPI 30000"), "{msg}");
        settings.performance.dpi_stages = vec![800, 1600, 30_000];
        settings.performance.active_dpi_stage = 1;

        // Read-only queries decode the simulated replies from the same profile settings.
        data.settings_for_device(&key, &mouse).performance = settings.performance.clone();
        assert_eq!(engine.read_dpi(&mouse, None, &data).unwrap(), (1600, 1600));
        let (read_stages, active) = engine.read_dpi_stages(&mouse, None, &data).unwrap();
        assert_eq!(read_stages, vec![800, 1600, 30_000]);
        assert_eq!(active, 1);
        assert_eq!(engine.read_polling_rate(&mouse, None, &data).unwrap(), 1000);

        // Basilisk V3 (0x0099): confirmed extended lighting (tx 0x1F, LED 0), standard polling.
        let bas = spec_for_pid(0x0099).expect("Basilisk V3 in catalog");
        assert!(uses_extended_matrix(&bas) && !uses_high_polling(&bas));
        assert!(bas.capabilities.lighting && bas.capabilities.dpi);
        let bkey = format!("det-{:04X}", bas.pid);
        let mut bset = data.settings_for_device(&bkey, &bas).clone();
        bset.lighting.effect = EffectSpec::preset(EffectKind::Static);
        bset.lighting.effect.params.color1 = [1, 2, 3];
        bset.lighting.brightness = 100;
        engine.apply_lighting(&bas, &bset, None, &data).unwrap();
        let effect = logged_tx(&engine, "Extended matrix effect");
        assert_eq!((effect[1], effect[5], effect[6], effect[7]), (0x1F, 0x09, 0x0F, 0x02));
        assert_eq!(&effect[8..17], &[VARSTORE, ZERO_LED, 0x01, 0x00, 0x00, 0x01, 1, 2, 3]);
        let bright = logged_tx(&engine, "Set brightness");
        assert_eq!((bright[6], bright[7]), (0x0F, 0x04));
        assert_eq!(&bright[8..11], &[VARSTORE, ZERO_LED, 0xFF]);
        // Software effects on mice: preview only; a static base colour is sent.
        let before = engine.logs.len();
        bset.lighting.effect = EffectSpec::preset(EffectKind::Gradient);
        engine.apply_lighting(&bas, &bset, None, &data).unwrap();
        let tx_count = engine.logs.iter().skip(before).filter(|l| l.level == LogLevel::Tx).count();
        assert_eq!(tx_count, 2, "static base + brightness only");
        // Basilisk V3 facts list Static, Spectrum and Wave only: Breathing is refused.
        bset.lighting.effect = EffectSpec::preset(EffectKind::Breathing);
        let err = engine.apply_lighting(&bas, &bset, None, &data).unwrap_err();
        assert!(err.contains("no Breathing effect command"), "{err}");
        // Custom frames and Studio pushes are refused for mice.
        let err = engine.apply_custom_colors(&bas, &[[1, 2, 3]; 3], None, &data).unwrap_err();
        assert!(err.contains("Per-key custom frames are not sent"), "{err}");
        assert!(engine.apply_studio(&bas, &data.studio, None, &data).is_err());

        // Viper V3 Pro Wired (0x00C0): no lighting, standard polling [125, 500, 1000], DPI 35000.
        let viper = spec_for_pid(0x00C0).expect("Viper V3 Pro Wired in catalog");
        assert!(!viper.capabilities.lighting && !uses_high_polling(&viper));
        assert_eq!(viper.capabilities.polling_rates, vec![125, 500, 1000]);
        let vkey = format!("det-{:04X}", viper.pid);
        let mut vset = data.settings_for_device(&vkey, &viper).clone();
        vset.performance.polling_rate = 8000;
        let before_reject = engine.logs.len();
        let err = engine.apply_performance(&viper, &vset, None, &data).unwrap_err();
        assert!(err.contains("not a polling rate"), "{err}");
        // The rejected rate sends no report at all (no DPI writes before validation).
        assert!(engine.logs.iter().skip(before_reject).all(|l| l.level != LogLevel::Tx), "rejected rate must send nothing");
        vset.performance.polling_rate = 1000;
        data.settings_for_device(&vkey, &viper).performance = vset.performance.clone();
        let vmsg = engine.apply_performance(&viper, &vset, None, &data).unwrap();
        assert!(vmsg.contains("polling 1000 Hz"), "{vmsg}");
        let vpoll = logged_tx(&engine, "Set polling rate");
        assert_eq!((vpoll[1], vpoll[5], vpoll[6], vpoll[7]), (0x1F, 0x01, 0x00, 0x05));
        assert_eq!(vpoll[8], 0x01);
        assert_eq!(engine.read_polling_rate(&viper, None, &data).unwrap(), 1000);
    }
}

#[cfg(test)]
mod k64_audio_engine_tests {
    use super::*;

    #[test]
    fn kraken_audio_simulated_sends_eq_mic_sidetone_reports() {
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut audio = AudioSettings::default();
        audio.eq_preset = EqPreset::Custom;
        audio.eq_bands = [3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -1.0, 0.0, 1.0, 2.0];
        audio.mic_eq_mode = MicEqMode::Broadcast;
        audio.mic_sidetone = true;
        audio.mic_sidetone_level = 53;
        let msg = engine.apply_kraken64_audio(&spec, &audio, None, &data).unwrap();
        assert!(msg.contains("EQ Custom (10 bands)"), "{msg}");
        assert!(msg.contains("mic EQ Broadcast"), "{msg}");
        assert!(msg.contains("sidetone on at 8/15"), "{msg}");
        assert!(msg.contains("game/chat 10/20"), "{msg}");
        assert!(msg.contains("headset mic mute off"), "{msg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken custom EQ")));
        // 0x95 edits the active preset: the Custom preset frame (0x93 0xFF) must come first.
        let custom_preset_pos = engine
            .logs
            .iter()
            .position(|l| l.text.contains("Kraken EQ preset Custom") && l.text.contains("93 00 01 ff"));
        let custom_eq_pos = engine
            .logs
            .iter()
            .position(|l| l.text.contains("Kraken custom EQ") && l.text.contains("95 00 0a"));
        assert!(
            matches!((custom_preset_pos, custom_eq_pos), (Some(p), Some(e)) if p < e),
            "Custom preset 0x93 0xFF must be sent before the 0x95 curve frame"
        );
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken sidetone enable")));
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken game/chat balance")));
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken headset mic mute")));
        // Game/chat SET uses class 0xE4, selector 0x01; mic mute SET uses class 0xE9.
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken game/chat balance") && l.text.contains("e4 00 01 0a")));
    }

    #[test]
    fn kraken_audio_no_mic_simulated_sends_playback_only() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle spec");
        let data = AppData::default();
        let msg = engine
            .apply_kraken64_audio_no_mic(&spec, &AudioSettings::default(), None, &data)
            .expect("playback-only apply sends in simulation");
        assert!(msg.contains("Playback audio sent"), "{msg}");
        assert!(msg.contains("microphone settings and the wireless power saving timeout were not written"), "{msg}");
        assert!(!msg.contains("mic EQ"), "{msg}");
        assert!(!msg.contains("headset mic mute"), "{msg}");
        assert!(!msg.contains("sidetone"), "{msg}");
    }

    #[test]
    fn kraken_audio_mic_only_simulated_sends_mic_only() {
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let data = AppData::default();
        let msg = engine
            .apply_kraken64_audio_mic_only(&spec, &AudioSettings::default(), None, &data)
            .expect("mic-only apply sends in simulation");
        assert!(msg.contains("Microphone audio sent"), "{msg}");
        assert!(msg.contains("playback EQ, game/chat balance and the wireless power saving timeout were not written"), "{msg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken mic EQ preset")));
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken sidetone enable")));
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken headset mic mute")));
        assert!(!engine.logs.iter().any(|l| l.text.contains("Kraken EQ preset")));
        assert!(!engine.logs.iter().any(|l| l.text.contains("Kraken game/chat balance")));
        assert!(!engine.logs.iter().any(|l| l.text.contains("Kraken custom EQ")));
    }

    #[test]
    fn kraken_audio_read_simulated_reports_device_reply_values() {
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let rb = engine.read_kraken64_audio(&spec, None, &data).unwrap();
        assert_eq!(rb.eq_preset, Some(K64_EQ_GAME));
        assert_eq!(rb.eq_bands, Some([1.0, 2.0, 1.0, -2.0, 0.0, 2.0, 3.0, 1.0, 1.0, -1.0]));
        assert_eq!(rb.mic_eq_preset, Some(K64_MIC_EQ_BOOST));
        assert_eq!(rb.mic_mute, Some(false));
        assert_eq!(rb.sidetone_enabled, Some(false));
        assert_eq!(rb.sidetone_level, Some(8));
        assert_eq!(rb.game_chat, Some(10));
        assert_eq!(rb.wireless_timeout, Some(0));
        assert_eq!(rb.speaker_eq_status, Some(true));
        assert!(rb.errors.is_empty(), "{:?}", rb.errors);
        let text = rb.summary();
        assert!(text.contains("EQ Game"), "{text}");
        assert!(text.contains("game/chat 10/20"), "{text}");
        assert!(text.contains("headset mic mute off"), "{text}");
        assert!(text.contains("sidetone off at 8/15"), "{text}");
        assert!(text.contains("wireless timeout off"), "{text}");
        assert!(text.contains("firmware speaker EQ status on (HID 0x1E)"), "{text}");
    }

    #[test]
    fn kraken_speaker_eq_status_set_uses_9e_and_reads_back() {
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let off = engine.set_kraken64_speaker_eq_status(&spec, false, None, &data).unwrap();
        assert!(off.contains("off"), "{off}");
        assert!(
            engine.logs.iter().any(|l| l.level == LogLevel::Tx && l.text.contains("9e 00 01 00")),
            "missing 0x9E off frame: {:?}",
            engine.logs.iter().map(|l| &l.text).collect::<Vec<_>>()
        );
        let on = engine.set_kraken64_speaker_eq_status(&spec, true, None, &data).unwrap();
        assert!(on.contains("on"), "{on}");
        assert!(
            engine.logs.iter().any(|l| l.level == LogLevel::Tx && l.text.contains("9e 00 01 01")),
            "missing 0x9E on frame"
        );
        let other = crate::core::catalog::spec_for_pid(0x028D).expect("blackwidow");
        assert!(engine.set_kraken64_speaker_eq_status(&other, true, None, &data).is_err());
    }

    #[test]
    fn kraken_audio_rejects_non_k64_model() {
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        let spec = crate::core::catalog::spec_for_pid(0x028D).expect("blackwidow");
        assert!(engine.apply_kraken64_audio(&spec, &AudioSettings::default(), None, &data).is_err());
    }

    #[test]
    fn audio_endpoint_gate_blocks_on_game_and_audio_guard() {
        let mut engine = DriverEngine::new();
        let mut data = AppData::default();
        assert!(engine.audio_endpoint_block(&data).is_none());
        data.settings.audio_guard = true;
        assert!(engine.audio_endpoint_block(&data).is_some());
        data.settings.audio_guard = false;
        engine.safety.game_seen.push("cod.exe".into());
        let reason = engine.audio_endpoint_block(&data).expect("game must block endpoints");
        assert!(reason.contains("cod.exe"), "{reason}");
    }

    #[test]
    fn unlinked_fullscreen_game_is_detected_and_blocks_audio_endpoints() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        engine.apply_detection(
            vec!["explorer.exe".into(), "SomeUnlinkedGame-Win64-Shipping.exe".into()],
            Some("SomeUnlinkedGame-Win64-Shipping.exe".into()),
            &data,
        );
        assert_eq!(engine.game_running(), Some("someunlinkedgame-win64-shipping.exe"));
        let reason = engine.audio_endpoint_block(&data).expect("unlinked fullscreen game must block endpoints");
        assert!(reason.contains("someunlinkedgame-win64-shipping.exe"), "{reason}");
        assert!(engine.logs.iter().any(|l| l.text.contains("fullscreen app detected")));
    }

    #[test]
    fn shell_fullscreen_windows_are_not_games_and_named_detection_still_works() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        engine.apply_detection(vec!["explorer.exe".into(), "synapsis.exe".into()], Some("explorer.exe".into()), &data);
        assert!(engine.game_running().is_none());
        assert!(engine.audio_endpoint_block(&data).is_none());
        engine.apply_detection(vec!["explorer.exe".into(), "synapsis.exe".into()], Some("synapsis.exe".into()), &data);
        assert!(engine.game_running().is_none());
        engine.apply_detection(vec!["explorer.exe".into(), "cod.exe".into()], None, &data);
        assert_eq!(engine.game_running(), Some("cod.exe"));
        // A named game that is also the foreground fullscreen window is not listed twice.
        engine.apply_detection(vec!["cod.exe".into()], Some("COD.EXE".into()), &data);
        assert_eq!(engine.game_running(), Some("cod.exe"));
        assert_eq!(engine.safety.game_seen.len(), 1);
    }

    #[test]
    fn fullscreen_game_stays_blocked_after_alt_tab_until_process_exits() {
        let mut engine = DriverEngine::new();
        let data = AppData::default();
        engine.apply_detection(
            vec!["explorer.exe".into(), "jedisurvivor.exe".into()],
            Some("JediSurvivor.exe".into()),
            &data,
        );
        assert_eq!(engine.game_running(), Some("jedisurvivor.exe"));
        // The player alt-tabs to Synapsis: the game is still in the process list, but no longer foreground.
        engine.apply_detection(
            vec!["explorer.exe".into(), "synapsis.exe".into(), "jedisurvivor.exe".into()],
            Some("synapsis.exe".into()),
            &data,
        );
        assert_eq!(engine.game_running(), Some("jedisurvivor.exe"));
        let reason = engine.audio_endpoint_block(&data).expect("latched fullscreen game must keep endpoints closed");
        assert!(reason.contains("jedisurvivor.exe"), "{reason}");
        assert_eq!(engine.audio_endpoint_block(&data).unwrap().matches("jedisurvivor.exe").count(), 1);
        // The game process exits: the latch clears and endpoints are allowed again.
        engine.apply_detection(
            vec!["explorer.exe".into(), "synapsis.exe".into()],
            Some("synapsis.exe".into()),
            &data,
        );
        assert!(engine.game_running().is_none());
        assert!(engine.audio_endpoint_block(&data).is_none());
        assert!(engine.safety.fullscreen_seen.is_empty());
    }

    #[test]
    fn wireless_timeout_is_written_only_by_its_own_method_on_both_links() {
        let data = AppData::default();
        let dongle = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle");
        let wired = crate::core::catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut audio = AudioSettings::default();
        audio.wireless_timeout_min = 30;
        // Generic audio apply (SQ, mic, profiles, auto-restore) never writes the timeout on
        // either link, so applying another setting cannot overwrite it.
        for spec in [&dongle, &wired] {
            let mut engine = DriverEngine::new();
            engine.safety.disarm();
            let msg = engine.apply_kraken64_audio(spec, &audio, None, &data).unwrap();
            assert!(!msg.contains("wireless timeout"), "{msg}");
            assert!(
                !engine.logs.iter().any(|l| l.text.contains("SET 0xAC") || l.text.contains("Kraken wireless timeout")),
                "generic apply must not send SET 0xAC: {:?}",
                engine.logs.iter().filter(|l| l.text.contains("AC")).map(|l| &l.text).collect::<Vec<_>>()
            );
            // GET 0x2C still runs as part of the audio read-back.
            let rb = engine.read_kraken64_audio(spec, None, &data).unwrap();
            assert_eq!(rb.wireless_timeout, Some(0));
        }
        // The dedicated write path sends SET 0xAC on wired (flag 0x00) and dongle (flag 0x80).
        for (spec, flag) in [(&wired, 0x00u8), (&dongle, 0x80u8)] {
            let mut engine = DriverEngine::new();
            engine.safety.disarm();
            let msg = engine.set_kraken64_wireless_timeout(spec, 30, None, &data).unwrap();
            assert!(msg.contains("30 min"), "{msg}");
            let expected = k64_accessory_value_frame(0, flag, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, 30);
            let hex = crate::driver::protocol::hex_compact(&expected[8..26]);
            let tx = engine
                .logs
                .iter()
                .find(|l| l.level == LogLevel::Tx && l.text.contains("SET 0xAC"))
                .expect("SET 0xAC transmit log");
            assert!(tx.text.contains(&hex), "{} missing {hex}", tx.text);
            assert!(tx.text.contains(if flag == 0x80 { "00 80 ac 00 01 1e" } else { "00 00 ac 00 01 1e" }), "{}", tx.text);
            let off = engine.set_kraken64_wireless_timeout(spec, 0, None, &data).unwrap();
            assert!(off.contains("off"), "{off}");
            let _ = engine.read_kraken64_wireless_timeout(spec, None, &data).unwrap();
            assert_eq!(engine.read_kraken64_wireless_timeout(spec, None, &data).unwrap(), 0);
        }
        assert!(DriverEngine::new()
            .set_kraken64_wireless_timeout(&crate::core::catalog::spec_for_pid(0x028D).unwrap(), 30, None, &data)
            .is_err());
    }

    #[test]
    fn wireless_audio_link_check_maps_no_reply_to_no_linked_headset() {
        let timeout = k64_transport_error(
            K64_WIRELESS_FLAG,
            "No reply from the headset. Check that it is powered on and linked.".into(),
        );
        assert_eq!(k64_audio_link_error(&timeout), Some(K64_NO_LINKED_HEADSET));
        assert!(K64_NO_LINKED_HEADSET.contains("no linked headset"), "{K64_NO_LINKED_HEADSET}");
        assert!(K64_NO_LINKED_HEADSET.contains("Nothing was changed"), "{K64_NO_LINKED_HEADSET}");
        assert!(k64_audio_link_error("WriteFile failed (error 5).").is_none());
        assert!(k64_audio_link_error("Wrong HID collection selected.").is_none());
        // Simulated wireless audio still passes the link check; the timeout is read with GET 0x2C.
        let data = AppData::default();
        let mut engine = DriverEngine::new();
        engine.safety.disarm();
        let spec = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle");
        let msg = engine.apply_kraken64_audio(&spec, &AudioSettings::default(), None, &data).unwrap();
        assert!(!msg.contains("wireless timeout"), "{msg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken link check")));
        // Simulated wireless read reports the timeout value and answers from the dongle.
        let rb = engine.read_kraken64_audio(&spec, None, &data).unwrap();
        assert_eq!(rb.wireless_timeout, Some(0));
        assert!(rb.summary().contains("wireless timeout off"));
        let tmsg = engine.set_kraken64_wireless_timeout(&spec, 30, None, &data).unwrap();
        assert!(tmsg.contains("30 min"), "{tmsg}");
        assert!(engine.logs.iter().any(|l| l.text.contains("Kraken link check (wireless timeout write)")));
    }

    #[test]
    fn wireless_dongle_no_reply_error_names_the_dongle_and_headset() {
        let timeout = "No reply from the headset. Check that it is powered on and linked.".to_string();
        let dongle = k64_transport_error(K64_WIRELESS_FLAG, timeout.clone());
        assert!(dongle.contains("did not answer"), "{dongle}");
        assert!(dongle.contains("wireless dongle"), "{dongle}");
        assert!(dongle.contains("powered on and linked"), "{dongle}");
        let mismatch = k64_transport_error(K64_WIRELESS_FLAG, "No matching reply from the headset.".into());
        assert!(mismatch.contains("wireless dongle"), "{mismatch}");
        // Wired frames keep the original wording.
        assert_eq!(k64_transport_error(0x00, timeout.clone()), timeout);
    }

    #[test]
    fn interface_caps_survive_a_scan_that_changes_no_path() {
        let mut engine = DriverEngine::new();
        let mut prior = HidInterface::default();
        prior.device_path = "path-056c".into();
        prior.vendor_id = 0x1532;
        prior.product_id = 0x056C;
        prior.usage_page = K64_VENDOR_USAGE_PAGE;
        prior.usage = K64_VENDOR_USAGE;
        prior.input_report_len = 64;
        prior.output_report_len = 64;
        prior.feature_report_len = 9;
        engine.interfaces = vec![prior.clone()];
        // A fresh scan result has zero caps until describe_interfaces reads them.
        let mut scanned = prior.clone();
        scanned.usage_page = 0;
        scanned.usage = 0;
        scanned.input_report_len = 0;
        scanned.output_report_len = 0;
        scanned.feature_report_len = 0;
        let keep = engine.interfaces.clone();
        engine.interfaces = vec![scanned];
        engine.preserve_interface_caps(&keep);
        let got = &engine.interfaces[0];
        assert_eq!(got.usage_page, K64_VENDOR_USAGE_PAGE);
        assert_eq!(got.usage, K64_VENDOR_USAGE);
        assert_eq!(got.feature_report_len, 9);
        // The preserved interface passes the Kraken collection check.
        let spec = crate::core::catalog::spec_for_pid(0x056C).expect("kraken dongle");
        assert!(DriverEngine::k64_check_interface(&spec, Some(got)).is_ok());
    }
}
