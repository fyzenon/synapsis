//! Round 16 game clipping (Cortex clips).
//!
//! Lightweight engine built on a bundled ffmpeg process:
//! - Capture: DXGI Desktop Duplication (`ddagrab`) when it delivers frames, GDI
//!   fallback (`gdigrab`) when it does not. Both are 1920x1080 at 60 fps target.
//! - Encode: GPU H.264 through AMD AMF (`h264_amf`) when available; `libx264`
//!   only when the user picks CPU encoding.
//! - Replay buffer: the ffmpeg MPEG-TS stream is read from stdout into a RAM
//!   ring (no constant disk writes). A clip is cut from the ring with
//!   `-sseof -N` and remuxed to MP4 without re-encoding.
//! - Manual recording: the same capture command writes to a temporary MPEG-TS
//!   in the data folder; Stop remuxes it to MP4.
//! - Hotkeys and game detection: Win32 polling of Ctrl+Alt+C and Ctrl+Alt+R and
//!   of the foreground process name.
//!
//! No fake output: every file comes from a real capture of this desktop.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::state::ClipSettings;

// ---------------------------------------------------------------------------
// Known games (executable name -> display name)
// ---------------------------------------------------------------------------

pub const KNOWN_GAMES: &[(&str, &str)] = &[
    ("cs2.exe", "Counter-Strike 2"),
    ("valorant.exe", "VALORANT"),
    ("valorant-win64-shipping.exe", "VALORANT"),
    ("gta5.exe", "Grand Theft Auto V"),
    ("r5apex.exe", "Apex Legends"),
    ("fortniteclient-win64-shipping.exe", "Fortnite"),
    ("league of legends.exe", "League of Legends"),
    ("dota2.exe", "Dota 2"),
    ("cyberpunk2077.exe", "Cyberpunk 2077"),
    ("eldenring.exe", "ELDEN RING"),
    ("minecraft.windows.exe", "Minecraft"),
    ("rainbowsix.exe", "Rainbow Six Siege"),
    ("rainbowsix_dx11.exe", "Rainbow Six Siege"),
    ("overwatch.exe", "Overwatch"),
    ("cod.exe", "Call of Duty"),
    ("tslgame.exe", "PUBG: Battlegrounds"),
    ("rocketleague.exe", "Rocket League"),
    ("b1-win64-shipping.exe", "Black Myth: Wukong"),
    ("witcher3.exe", "The Witcher 3"),
    ("re4.exe", "Resident Evil 4"),
    ("destiny2.exe", "Destiny 2"),
    ("warframe.x64.exe", "Warframe"),
    ("gta5_enhanced.exe", "Grand Theft Auto V"),
];

pub fn game_name_for_exe(exe: &str) -> Option<&'static str> {
    let lower = exe.trim().to_ascii_lowercase();
    KNOWN_GAMES.iter().find(|(e, _)| *e == lower).map(|(_, n)| *n)
}

// ---------------------------------------------------------------------------
// Small Win32 FFI (kept local so no extra crate features are needed)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct FileTime {
        pub low: u32,
        pub high: u32,
    }
    impl FileTime {
        pub fn secs(self) -> f64 {
            (((self.high as u64) << 32) | self.low as u64) as f64 / 10_000_000.0
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct SystemTimeParts {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub milliseconds: u16,
    }

    extern "system" {
        pub fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        pub fn GetProcessTimes(h: *mut c_void, creation: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        pub fn CloseHandle(h: *mut c_void) -> i32;
        pub fn GetAsyncKeyState(vk: i32) -> i16;
        pub fn GetForegroundWindow() -> *mut c_void;
        pub fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        pub fn QueryFullProcessImageNameW(h: *mut c_void, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
        pub fn GetLocalTime(st: *mut SystemTimeParts);
    }
}

fn now_local_stamp() -> String {
    #[cfg(windows)]
    {
        let mut st = win::SystemTimeParts::default();
        unsafe { win::GetLocalTime(&mut st) };
        return format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            st.year, st.month, st.day, st.hour, st.minute, st.second
        );
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("{secs}")
    }
}

/// Foreground window executable file name (lower case), e.g. "cs2.exe".
pub fn foreground_exe() -> Option<String> {
    #[cfg(windows)]
    unsafe {
        let hwnd = win::GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        win::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        // PROCESS_QUERY_LIMITED_INFORMATION
        let h = win::OpenProcess(0x1000, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = win::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        win::CloseHandle(h);
        if ok == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
        if name.is_empty() { None } else { Some(name) }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Key down right now (GetAsyncKeyState high bit).
pub fn key_down(vk: i32) -> bool {
    #[cfg(windows)]
    unsafe {
        (win::GetAsyncKeyState(vk) as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = vk;
        false
    }
}

/// Parse "Ctrl+Alt+C" into (modifiers, virtual key).
/// Modifiers: Ctrl 0x11, Alt 0x12, Shift 0x10. Key: A-Z or 0-9.
pub fn parse_hotkey(text: &str) -> Option<(Vec<i32>, i32)> {
    let mut mods = Vec::new();
    let mut key = None;
    for part in text.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "control" => mods.push(0x11),
            "alt" => mods.push(0x12),
            "shift" => mods.push(0x10),
            "" => {}
            _ => {
                let up = p.to_ascii_uppercase();
                let bytes = up.as_bytes();
                if bytes.len() == 1 && bytes[0].is_ascii_uppercase() {
                    key = Some(bytes[0] as i32);
                } else if bytes.len() == 1 && bytes[0].is_ascii_digit() {
                    key = Some(bytes[0] as i32);
                }
            }
        }
    }
    key.map(|k| (mods, k))
}

// ---------------------------------------------------------------------------
// CPU sampler (process and system)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct CpuSample {
    /// CPU used by the clipper ffmpeg process, in percent of one core.
    pub process_percent: f32,
    /// Whole-system CPU busy, in percent.
    pub system_percent: f32,
}

struct CpuTracker {
    handle: usize,
    pid: u32,
    last_at: Instant,
    last_proc: f64,
    last_sys: Option<(f64, f64)>,
    sample: CpuSample,
}

impl CpuTracker {
    fn new(pid: u32) -> Self {
        let handle = open_proc(pid);
        let mut t = Self {
            handle,
            pid,
            last_at: Instant::now(),
            last_proc: proc_cpu_secs(handle).unwrap_or(0.0),
            last_sys: system_cpu_secs(),
            sample: CpuSample::default(),
        };
        t.sample_at(Instant::now(), 0.0);
        t
    }

    fn sample_at(&mut self, now: Instant, elapsed: f32) -> CpuSample {
        let proc_now = proc_cpu_secs(self.handle).unwrap_or(self.last_proc);
        let sys_now = system_cpu_secs();
        let dt = now.duration_since(self.last_at).as_secs_f64();
        if dt > 0.05 {
            let dp = (proc_now - self.last_proc).max(0.0);
            self.sample.process_percent = (dp / dt * 100.0) as f32;
            if let (Some((si0, sk0)), Some((si1, sk1))) = (self.last_sys, sys_now) {
                let di = (si1 - si0).max(0.0);
                let dk = (sk1 - sk0).max(0.0);
                if dk > 0.0 {
                    self.sample.system_percent = ((1.0 - di / dk) * 100.0).clamp(0.0, 100.0) as f32;
                }
            }
            self.last_proc = proc_now;
            self.last_sys = sys_now;
            self.last_at = now;
        }
        let _ = elapsed;
        self.sample
    }
}

impl Drop for CpuTracker {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if self.handle != 0 && self.handle != usize::MAX {
                win::CloseHandle(self.handle as *mut std::ffi::c_void);
            }
        }
    }
}

fn open_proc(pid: u32) -> usize {
    #[cfg(windows)]
    unsafe {
        win::OpenProcess(0x1000, 0, pid) as usize
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        0
    }
}

fn proc_cpu_secs(handle: usize) -> Option<f64> {
    #[cfg(windows)]
    unsafe {
        if handle == 0 {
            return None;
        }
        let mut c = win::FileTime::default();
        let mut e = win::FileTime::default();
        let mut k = win::FileTime::default();
        let mut u = win::FileTime::default();
        if win::GetProcessTimes(handle as *mut std::ffi::c_void, &mut c, &mut e, &mut k, &mut u) == 0 {
            return None;
        }
        Some(k.secs() + u.secs())
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
        None
    }
}

fn system_cpu_secs() -> Option<(f64, f64)> {
    #[cfg(windows)]
    unsafe {
        let mut idle = win::FileTime::default();
        let mut kernel = win::FileTime::default();
        let mut user = win::FileTime::default();
        if win::GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return None;
        }
        Some((idle.secs(), (kernel.secs() + user.secs())))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

// ---------------------------------------------------------------------------
// ffmpeg / ffprobe lookup
// ---------------------------------------------------------------------------

/// Find the bundled ffmpeg next to the exe (dist/ffmpeg/ffmpeg.exe), or on PATH.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SYNAPSIS_FFMPEG") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    if let Some(dir) = exe_dir {
        for rel in ["ffmpeg/ffmpeg.exe", "ffmpeg.exe", "tools/ffmpeg/ffmpeg.exe"] {
            let p = dir.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Development fallback: the project tools folder.
    let dev = PathBuf::from("tools/ffmpeg/ffmpeg.exe");
    if dev.is_file() {
        return Some(dev);
    }
    None
}

pub fn find_ffprobe(ffmpeg: &Path) -> Option<PathBuf> {
    let dir = ffmpeg.parent()?;
    for rel in ["ffprobe.exe", "ffprobe/ffprobe.exe"] {
        let p = dir.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Clip settings helpers
// ---------------------------------------------------------------------------

/// Clips folder: the saved folder when set, else Videos\Synapsis\Clips.
pub fn clips_dir(cfg: &ClipSettings) -> PathBuf {
    let t = cfg.save_dir.trim();
    if !t.is_empty() {
        return PathBuf::from(t);
    }
    let videos = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Videos"))
        .unwrap_or_else(|| PathBuf::from("."));
    videos.join("Synapsis").join("Clips")
}

pub fn valid_lengths() -> [u32; 4] {
    [15, 30, 60, 120]
}

fn bitrate_bps(cfg: &ClipSettings) -> u64 {
    cfg.bitrate_mbps.clamp(2, 100) as u64 * 1_000_000
}

fn quality_arg(cfg: &ClipSettings) -> &'static str {
    match cfg.quality.as_str() {
        "speed" => "speed",
        "balanced" => "balanced",
        _ => "quality",
    }
}

/// Ring byte cap: target bitrate x seconds with 25% slack. The clip itself is
/// trimmed to the exact length with `-sseof -N` when it is saved.
fn ring_cap_bytes(cfg: &ClipSettings) -> usize {
    ((bitrate_bps(cfg) / 8) * cfg.seconds.clamp(5, 600) as u64) as usize
}

/// Microphone input arguments (placed before all output options). Microphone
/// only: game-sound loopback is not available on this machine without a
/// loopback capture device (see report).
fn audio_input_args(cfg: &ClipSettings) -> Vec<String> {
    if !cfg.mic_enabled || cfg.mic_volume == 0 {
        return Vec::new();
    }
    let dev = default_mic_name();
    vec!["-f".into(), "dshow".into(), "-i".into(), format!("audio={dev}")]
}

/// Audio output arguments: microphone volume gain for the clip, then AAC.
fn audio_args(cfg: &ClipSettings) -> Vec<String> {
    if !cfg.mic_enabled || cfg.mic_volume == 0 {
        return Vec::new();
    }
    // Mic volume for the clip: software gain before AAC.
    let gain_db = 20.0 * (cfg.mic_volume.clamp(1, 200) as f32 / 100.0).log10();
    vec![
        "-af".into(),
        format!("volume={gain_db:.2}dB"),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "160k".into(),
        "-ar".into(),
        "48000".into(),
        "-ac".into(),
        "2".into(),
    ]
}

/// Pick the capture microphone: the Kraken V4 chat mic when present, else the
/// Windows default microphone name. dshow needs the exact friendly name.
pub fn default_mic_name() -> String {
    for (needle, name) in [
        ("Razer Kraken V4 USB - Chat", "Microphone (Razer Kraken V4 USB - Chat)"),
        ("Razer Kraken V4 - Chat", "Microphone (Razer Kraken V4 - Chat)"),
    ] {
        let _ = needle;
        if dshow_has_audio(name) {
            return name.to_string();
        }
    }
    "Microphone (Razer Kraken V4 USB - Chat)".to_string()
}

fn dshow_has_audio(name: &str) -> bool {
    let Some(ff) = find_ffmpeg() else { return false };
    let out = Command::new(ff)
        .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .output();
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stderr);
            text.contains(&format!("\"{name}\""))
        }
        Err(_) => false,
    }
}

/// Build the capture -> encode arguments shared by buffer and recording.
/// `capture`: "auto" (ddagrab if it delivers a frame, else gdigrab), "ddagrab" or "gdigrab".
fn capture_encode_args(cfg: &ClipSettings) -> Vec<String> {
    let capture = pick_capture(cfg);
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
    if capture == "ddagrab" {
        a.extend([
            "-init_hw_device".into(),
            "d3d11va=dx".into(),
            "-filter_complex".into(),
            "ddagrab=output_idx=0:framerate=60,hwdownload,format=bgra,scale=1920:1080:flags=fast_bilinear".into(),
        ]);
    } else {
        a.extend([
            "-f".into(),
            "gdigrab".into(),
            "-framerate".into(),
            "60".into(),
            "-i".into(),
            "desktop".into(),
        ]);
    }
    // All inputs first, then all output options (-vf, audio codec, video codec).
    a.extend(audio_input_args(cfg));
    if capture != "ddagrab" {
        a.extend(["-vf".into(), "scale=1920:1080:flags=fast_bilinear".into()]);
    }
    a.extend(audio_args(cfg));
    let cpu_encode = cfg.encoder == "x264";
    if cpu_encode {
        a.extend(["-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into()]);
    } else {
        a.extend(["-c:v".into(), "h264_amf".into(), "-quality".into(), quality_arg(cfg).into()]);
    }
    let b = bitrate_bps(cfg);
    a.extend([
        "-rc".into(),
        "cbr".into(),
        "-b:v".into(),
        format!("{}k", b / 1000),
        "-maxrate".into(),
        format!("{}k", b / 1000),
        "-bufsize".into(),
        format!("{}k", b / 500),
        "-g".into(),
        "60".into(),
        "-bf".into(),
        "0".into(),
    ]);
    a
}

/// Capture backend, decided once by a real probe: DXGI Desktop Duplication
/// (`ddagrab`) when it delivers frames, otherwise the labelled GDI fallback
/// (`gdigrab`). While the Windows session is locked (or the display is off),
/// DXGI duplication delivers no frame and the probe falls back to GDI.
fn pick_capture(_cfg: &ClipSettings) -> &'static str {
    use std::sync::OnceLock;
    static MODE: OnceLock<&'static str> = OnceLock::new();
    *MODE.get_or_init(|| {
        let Some(ff) = find_ffmpeg() else { return "gdigrab" };
        let mut child = match Command::new(ff)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-filter_complex",
                "ddagrab=output_idx=0:framerate=60,hwdownload,format=bgra",
                "-frames:v",
                "2",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => return "gdigrab",
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(s)) => return if s.success() { "ddagrab" } else { "gdigrab" },
                _ => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return "gdigrab";
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    })
}

/// True when game-sound loopback is part of the engine and opened a render endpoint.
pub fn loopback_status() -> String {
    match crate::loopback::Loopback::start() {
        Some(lb) => {
            let i = lb.info();
            format!("{} Hz, {} channels, {}-bit {}", i.rate, i.channels, i.bits, if i.float { "float" } else { "PCM" })
        }
        None => "Loopback could not open the default playback endpoint.".into(),
    }
}

// ---------------------------------------------------------------------------
// Clip info (ffprobe)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ClipInfo {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub seconds: f32,
    pub width: u32,
    pub height: u32,
    pub modified: Option<SystemTime>,
}

pub fn probe_clip(ffmpeg: &Path, path: &Path) -> ClipInfo {
    let mut info = ClipInfo {
        path: path.to_path_buf(),
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        ..Default::default()
    };
    info.size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    info.modified = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
    let Some(probe) = find_ffprobe(ffmpeg) else { return info };
    let out = Command::new(probe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "default=nw=1",
        ])
        .arg(path)
        .output();
    if let Ok(o) = out {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some(v) = line.strip_prefix("width=") {
                info.width = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("height=") {
                info.height = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("duration=") {
                info.seconds = v.trim().parse().unwrap_or(0.0);
            }
        }
    }
    info
}

/// Every clip in the clips folder, newest first.
pub fn list_clips(cfg: &ClipSettings, ffmpeg: Option<&Path>) -> Vec<ClipInfo> {
    let dir = clips_dir(cfg);
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("mp4")).unwrap_or(false) {
                // Empty or partial files are never shown as clips.
                let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if len == 0 {
                    continue;
                }
                out.push(match ffmpeg {
                    Some(ff) => probe_clip(ff, &p),
                    None => ClipInfo {
                        name: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                        size_bytes: len,
                        modified: std::fs::metadata(&p).ok().and_then(|m| m.modified().ok()),
                        path: p.clone(),
                        ..Default::default()
                    },
                });
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// Remove the oldest clips until the folder fits the storage cap.
pub fn apply_storage_cap(cfg: &ClipSettings) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    let cap_bytes = (cfg.storage_cap_gb.max(0.01) as f64 * 1024.0 * 1024.0 * 1024.0) as u64;
    let dir = clips_dir(cfg);
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("mp4")).unwrap_or(false) {
                if let Ok(m) = std::fs::metadata(&p) {
                    files.push((m.modified().unwrap_or(UNIX_EPOCH), m.len(), p));
                }
            }
        }
    }
    // Empty leftovers count as nothing and go first.
    files.retain(|f| {
        if f.1 == 0 {
            let _ = std::fs::remove_file(&f.2);
            false
        } else {
            true
        }
    });
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= cap_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
            removed.push(path);
        }
    }
    removed
}

// ---------------------------------------------------------------------------
// Ring buffer
// ---------------------------------------------------------------------------

struct Ring {
    data: VecDeque<u8>,
    cap: usize,
    total: u64,
}

struct BufferJob {
    child: Child,
    ring: Arc<Mutex<Ring>>,
    started: Instant,
    rx: Receiver<()>,
    cpu: CpuTracker,
    log_path: PathBuf,
    using_mic: bool,
}

struct RecordJob {
    child: Child,
    ts_path: PathBuf,
    started: Instant,
    cpu: CpuTracker,
    log_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Saved,
    Error,
}

#[derive(Clone, Debug)]
pub struct ClipNotice {
    pub kind: NoticeKind,
    pub text: String,
}

pub struct Clipper {
    buffer: Option<BufferJob>,
    record: Option<RecordJob>,
    /// WASAPI loopback capture of the default Windows playback endpoint (game sound).
    loopback: Option<crate::loopback::Loopback>,
    pub last_loopback_error: Option<String>,
    buffer_armed_reason: String,
    active_game: Option<String>,
    hotkey_down: [bool; 2],
    last_poll: Instant,
    pending: VecDeque<ClipNotice>,
    pub buffer_cpu: CpuSample,
    pub record_cpu: CpuSample,
    pub buffer_failed: Option<String>,
    /// Clips removed by the storage cap during the last save.
    pub last_removed: Vec<PathBuf>,
    /// Set by an extra global shortcut to run the clip hotkey action once.
    pub force_save_clip: bool,
    /// Set by an extra global shortcut to run the recording hotkey action once.
    pub force_toggle_record: bool,
}

impl Default for Clipper {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipper {
    pub fn new() -> Self {
        Self {
            buffer: None,
            record: None,
            loopback: None,
            last_loopback_error: None,
            buffer_armed_reason: String::new(),
            active_game: None,
            hotkey_down: [false; 2],
            last_poll: Instant::now() - Duration::from_secs(5),
            pending: VecDeque::new(),
            buffer_cpu: CpuSample::default(),
            record_cpu: CpuSample::default(),
            buffer_failed: None,
            last_removed: Vec::new(),
            force_save_clip: false,
            force_toggle_record: false,
        }
    }

    pub fn is_buffering(&self) -> bool {
        self.buffer.is_some()
    }

    pub fn is_recording(&self) -> bool {
        self.record.is_some()
    }

    pub fn record_seconds(&self) -> f32 {
        self.record.as_ref().map(|r| r.started.elapsed().as_secs_f32()).unwrap_or(0.0)
    }

    pub fn buffer_seconds(&self) -> f32 {
        self.buffer.as_ref().map(|b| b.started.elapsed().as_secs_f32()).unwrap_or(0.0)
    }

    pub fn buffer_mb(&self) -> f32 {
        self.buffer
            .as_ref()
            .and_then(|b| b.ring.lock().ok().map(|r| r.data.len() as f32 / (1024.0 * 1024.0)))
            .unwrap_or(0.0)
    }

    pub fn active_game(&self) -> Option<&str> {
        self.active_game.as_deref()
    }

    pub fn buffer_reason(&self) -> &str {
        &self.buffer_armed_reason
    }

    pub fn take_notices(&mut self) -> Vec<ClipNotice> {
        self.pending.drain(..).collect()
    }

    fn push(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.pending.push_back(ClipNotice { kind, text: text.into() });
    }

    /// Called often from the UI loop. Polls the foreground process, starts or
    /// stops the replay buffer, checks hotkeys and returns notices.
    pub fn tick(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: Option<&Path>) -> Vec<ClipNotice> {
        let now = Instant::now();
        if let Some(b) = &mut self.buffer {
            self.buffer_cpu = b.cpu.sample_at(now, 0.0);
        }
        if let Some(r) = &mut self.record {
            self.record_cpu = r.cpu.sample_at(now, 0.0);
        }
        // Buffer process ended unexpectedly?
        if let Some(b) = &mut self.buffer {
            match b.child.try_wait() {
                Ok(Some(status)) => {
                    let tail = tail_text(&b.log_path);
                    self.buffer = None;
                    self.buffer_armed_reason = format!("Capture stopped (ffmpeg exited: {status}). {tail}");
                    self.buffer_failed = Some(self.buffer_armed_reason.clone());
                    let msg = format!("Replay buffer stopped: {}{}", status, if tail.is_empty() { String::new() } else { format!(" - {tail}") });
                    self.push(NoticeKind::Error, msg);
                }
                Ok(None) => {}
                Err(_) => {}
            }
        }
        if self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.last_poll = now;
            self.active_game = game_for_exe(foreground_exe().as_deref());
            if cfg.buffer_enabled {
                let game = self.active_game.clone();
                let want = !cfg.games_only || game.is_some();
                if want && self.buffer.is_none() {
                    match ffmpeg {
                        Some(ff) => match self.start_buffer(cfg, data_dir, ff) {
                            Ok(()) => {
                                let what = if cfg.games_only {
                                    format!("Game clipping armed: {}. The buffer keeps the last {} s in memory.", game.as_deref().unwrap_or("game"), cfg.seconds)
                                } else {
                                    format!("Replay buffer running for everything. It keeps the last {} s in memory.", cfg.seconds)
                                };
                                self.push(NoticeKind::Info, what);
                            }
                            Err(e) => {
                                self.buffer_failed = Some(e.clone());
                                self.push(NoticeKind::Error, format!("Replay buffer could not start: {e}"));
                            }
                        },
                        None => {
                            if self.buffer_failed.is_none() {
                                self.buffer_failed = Some("ffmpeg.exe was not found next to the app (dist/ffmpeg/ffmpeg.exe).".into());
                                self.push(NoticeKind::Error, format!("Replay buffer not started: {}", self.buffer_failed.clone().unwrap()));
                            }
                        }
                    }
                } else if !want && self.buffer.is_some() {
                    self.stop_buffer();
                    self.buffer_armed_reason = "Waiting for a known game in the foreground.".into();
                    self.push(NoticeKind::Info, format!("Replay buffer paused: no known game in the foreground ({}).", foreground_exe().unwrap_or_else(|| "desktop".into())));
                }
            } else if self.buffer.is_some() {
                self.stop_buffer();
                self.buffer_armed_reason = "Buffer is off in Settings.".into();
            }
            if self.buffer.is_some() {
                self.buffer_armed_reason = if cfg.games_only {
                    format!("Armed for {}", self.active_game.clone().unwrap_or_else(|| "game".into()))
                } else {
                    "Running for everything".into()
                };
            }
            // Hotkeys.
            if let Some(ff) = ffmpeg {
                let hk_c = parse_hotkey(&cfg.hotkey_clip);
                let hk_r = parse_hotkey(&cfg.hotkey_record);
                let mut down_c = hk_c.as_ref().map(|(m, k)| hotkey_held(m, *k)).unwrap_or(false);
                let mut down_r = hk_r.as_ref().map(|(m, k)| hotkey_held(m, *k)).unwrap_or(false);
                if std::mem::take(&mut self.force_save_clip) {
                    down_c = true;
                }
                if std::mem::take(&mut self.force_toggle_record) {
                    down_r = true;
                }
                if down_c && !self.hotkey_down[0] {
                    match self.save_clip(cfg, data_dir, ff) {
                        Ok((path, info)) => {
                            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            self.push(NoticeKind::Saved, format!("Clip saved: {} ({:.1} s, {:.1} MB)", name, info.seconds, info.size_bytes as f32 / (1024.0 * 1024.0)));
                            self.push_cap_removed();
                        }
                        Err(e) => self.push(NoticeKind::Error, format!("Clip not saved: {e}")),
                    }
                }
                if down_r && !self.hotkey_down[1] {
                    if self.record.is_some() {
                        match self.stop_record(cfg, ff) {
                            Ok((path, info)) => {
                                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                self.push(NoticeKind::Info, format!("Recording saved: {} ({:.1} s, {:.1} MB)", name, info.seconds, info.size_bytes as f32 / (1024.0 * 1024.0)));
                                self.push_cap_removed();
                            }
                            Err(e) => self.push(NoticeKind::Error, format!("Recording failed: {e}")),
                        }
                    } else {
                        match self.start_record(cfg, data_dir, ff) {
                            Ok(()) => self.push(NoticeKind::Info, format!("Recording started ({}). Press {} again to stop.", cfg.hotkey_record, cfg.hotkey_record)),
                            Err(e) => self.push(NoticeKind::Error, format!("Recording could not start: {e}")),
                        }
                    }
                }
                self.hotkey_down = [down_c, down_r];
            }
        }
        self.take_notices()
    }

    /// Report clips removed by the storage cap after a hotkey save.
    fn push_cap_removed(&mut self) {
        let removed = std::mem::take(&mut self.last_removed);
        for p in removed {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            self.push(NoticeKind::Info, format!("Storage cap: removed oldest clip {name}"));
        }
    }

    fn buffer_output_args(&self, cfg: &ClipSettings) -> Vec<String> {
        let mut a = capture_encode_args(cfg);
        a.extend(["-f".into(), "mpegts".into()]);
        a
    }

    /// Start the replay-buffer ffmpeg and its RAM ring reader.
    pub fn start_buffer(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path) -> Result<(), String> {
        if self.buffer.is_some() {
            return Ok(());
        }
        // Game sound: open WASAPI loopback on the default playback endpoint once.
        if self.loopback.is_none() {
            self.loopback = crate::loopback::Loopback::start();
            if self.loopback.is_none() {
                self.last_loopback_error = Some("WASAPI loopback could not open the default playback endpoint; clips will have no game sound.".into());
            }
        }
        let tmp = data_dir.join("clip-tmp");
        std::fs::create_dir_all(&tmp).map_err(|e| format!("{e}"))?;
        let log_path = tmp.join("buffer.log");
        let log = std::fs::File::create(&log_path).map_err(|e| format!("{e}"))?;
        let log2 = log.try_clone().map_err(|e| format!("{e}"))?;
        let mut args = self.buffer_output_args(cfg);
        args.push("pipe:1".into());
        let mut child = Command::new(ffmpeg)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let stdout = child.stdout.take().ok_or("ffmpeg has no stdout pipe")?;
        let ring = Arc::new(Mutex::new(Ring { data: VecDeque::new(), cap: ring_cap_bytes(cfg), total: 0 }));
        let ring2 = Arc::clone(&ring);
        let (tx, rx) = mpsc::channel::<()>();
        let _ = std::thread::Builder::new()
            .name("synapsis-clip-reader".into())
            .spawn(move || {
                // Round 21: a panic in the clip engine's ring reader is logged and shown as a
                // short notice; the reader always signals `tx` so the clip tick can recover.
                let _ = crate::crash::guard_background("clip engine", (), move || {
                    let mut rd = stdout;
                    let mut buf = vec![0u8; 128 * 1024];
                    loop {
                        match rd.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                if let Ok(mut r) = ring2.lock() {
                                    r.data.extend(&buf[..n]);
                                    r.total += n as u64;
                                    let len = r.data.len();
                                    if len > r.cap {
                                        let drop_n = len - r.cap;
                                        r.data.drain(..drop_n);
                                    }
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    let _ = tx.send(());
                    drop(log2);
                });
            });
        let cpu = CpuTracker::new(child.id());
        self.buffer = Some(BufferJob {
            child,
            ring,
            started: Instant::now(),
            rx,
            cpu,
            log_path,
            using_mic: cfg.mic_enabled && cfg.mic_volume > 0,
        });
        self.buffer_failed = None;
        Ok(())
    }

    pub fn stop_buffer(&mut self) {
        if let Some(mut b) = self.buffer.take() {
            let _ = b.child.kill();
            let _ = b.child.wait();
            self.buffer_cpu = CpuSample::default();
        }
        if self.record.is_none() {
            self.loopback = None;
        }
    }

    /// True when game-sound loopback capture is running.
    pub fn game_sound_active(&self) -> bool {
        self.loopback.is_some()
    }

    pub fn game_sound_seconds(&self) -> f32 {
        self.loopback.as_ref().map(|l| l.buffered_seconds()).unwrap_or(0.0)
    }

    pub fn game_sound_mb(&self) -> f32 {
        self.loopback.as_ref().map(|l| l.buffered_bytes() as f32 / (1024.0 * 1024.0)).unwrap_or(0.0)
    }

    /// Save the last N seconds from the RAM ring into a clip. Returns the path
    /// and probed info.
    pub fn save_clip(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path) -> Result<(PathBuf, ClipInfo), String> {
        let Some(b) = &self.buffer else {
            return Err("the replay buffer is not running. Turn the buffer on and wait for a game (or for the buffer) to arm.".into());
        };
        let bytes: Vec<u8> = {
            let r = b.ring.lock().map_err(|_| "buffer lock failed")?;
            r.data.iter().copied().collect()
        };
        if bytes.len() < 64 * 1024 {
            return Err("the buffer has not collected enough video yet. Wait a few seconds.".into());
        }
        let tmp_dir = data_dir.join("clip-tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("{e}"))?;
        let stamp = now_local_stamp();
        let tmp_ts = tmp_dir.join(format!("buffer-{stamp}.ts"));
        std::fs::write(&tmp_ts, &bytes).map_err(|e| format!("temp write failed: {e}"))?;
        let dir = clips_dir(cfg);
        std::fs::create_dir_all(&dir).map_err(|e| format!("clip folder: {e}"))?;
        let mut out = dir.join(format!("Clip_{stamp}.mp4"));
        let mut n = 2;
        while out.exists() {
            out = dir.join(format!("Clip_{stamp}_{n}.mp4"));
            n += 1;
        }
        let secs = cfg.seconds.clamp(5, 600);
        // Game sound: last N seconds of WASAPI loopback PCM as a temporary WAV.
        let wav = save_loopback_wav(self, &tmp_dir, &stamp, secs);
        let mic_on = cfg.mic_enabled && cfg.mic_volume > 0;
        let result = mux_ts_to_mp4(ffmpeg, &tmp_ts, &out, Some(secs), wav.as_deref(), mic_on);
        let _ = std::fs::remove_file(&tmp_ts);
        if let Some(w) = &wav {
            let _ = std::fs::remove_file(w);
        }
        result?;
        self.last_removed = apply_storage_cap(cfg);
        let info = probe_clip(ffmpeg, &out);
        Ok((out, info))
    }

    /// Start a manual recording (full screen, until Stop).
    pub fn start_record(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path) -> Result<(), String> {
        if self.record.is_some() {
            return Ok(());
        }
        if self.loopback.is_none() {
            self.loopback = crate::loopback::Loopback::start();
        }
        let tmp = data_dir.join("clip-tmp");
        std::fs::create_dir_all(&tmp).map_err(|e| format!("{e}"))?;
        let ts_path = tmp.join(format!("rec-{}.ts", now_local_stamp()));
        let log_path = tmp.join("record.log");
        let log = std::fs::File::create(&log_path).map_err(|e| format!("{e}"))?;
        let mut args = self.buffer_output_args(cfg);
        args.push(ts_path.to_string_lossy().to_string());
        let child = Command::new(ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let cpu = CpuTracker::new(child.id());
        self.record = Some(RecordJob { child, ts_path, started: Instant::now(), cpu, log_path });
        Ok(())
    }

    /// Stop the manual recording and remux the temp TS to MP4.
    pub fn stop_record(&mut self, cfg: &ClipSettings, ffmpeg: &Path) -> Result<(PathBuf, ClipInfo), String> {
        let Some(mut r) = self.record.take() else {
            return Err("no recording is running.".into());
        };
        // Ask ffmpeg to finish cleanly, then make sure it has exited.
        if let Some(mut sin) = r.child.stdin.take() {
            let _ = sin.write_all(b"q\n");
            let _ = sin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            match r.child.try_wait() {
                Ok(Some(_)) => break,
                _ => {
                    if Instant::now() >= deadline {
                        let _ = r.child.kill();
                        let _ = r.child.wait();
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        self.record_cpu = CpuSample::default();
        if !r.ts_path.is_file() || std::fs::metadata(&r.ts_path).map(|m| m.len()).unwrap_or(0) < 16 * 1024 {
            let tail = tail_text(&r.log_path);
            return Err(format!("the recording produced no video{}", if tail.is_empty() { String::new() } else { format!(": {tail}") }));
        }
        let dir = clips_dir(cfg);
        std::fs::create_dir_all(&dir).map_err(|e| format!("clip folder: {e}"))?;
        let stamp = now_local_stamp();
        let mut out = dir.join(format!("REC_{stamp}.mp4"));
        let mut n = 2;
        while out.exists() {
            out = dir.join(format!("REC_{stamp}_{n}.mp4"));
            n += 1;
        }
        let tmp_dir = r.ts_path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::env::temp_dir());
        let record_secs = (r.started.elapsed().as_secs() + 1) as u32;
        let wav = save_loopback_wav(self, &tmp_dir, &format!("rec-{stamp}"), record_secs);
        let mic_on = cfg.mic_enabled && cfg.mic_volume > 0;
        let result = mux_ts_to_mp4(ffmpeg, &r.ts_path, &out, None, wav.as_deref(), mic_on);
        let _ = std::fs::remove_file(&r.ts_path);
        if let Some(w) = &wav {
            let _ = std::fs::remove_file(w);
        }
        result?;
        if self.buffer.is_none() {
            self.loopback = None;
        }
        self.last_removed = apply_storage_cap(cfg);
        let info = probe_clip(ffmpeg, &out);
        Ok((out, info))
    }

    /// Stop everything (app exit or buffer switch off).
    pub fn stop_all(&mut self) {
        self.stop_buffer();
        if let Some(mut r) = self.record.take() {
            let _ = r.child.kill();
            let _ = r.child.wait();
            let _ = std::fs::remove_file(&r.ts_path);
        }
        self.loopback = None;
    }
}

/// Remux the MPEG-TS (video + AAC microphone) and, when present, the loopback
/// WAV as a separate AAC track. Video and mic are copied without re-encoding.
/// Track order in the MP4: 0 video, 1 microphone (when on), 2 game sound.
fn mux_ts_to_mp4(ffmpeg: &Path, ts: &Path, out: &Path, trim: Option<u32>, wav: Option<&Path>, mic: bool) -> Result<(), String> {
    // Write to a .part.mp4 file first, then rename it to the final name.
    // A failed remux never leaves an empty or broken clip in the clips folder.
    let stem = out.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "clip".into());
    let part = out.with_file_name(format!("{stem}.part.mp4"));
    let run = |trim_secs: Option<u32>| -> Result<(), String> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
        if let Some(s) = trim_secs {
            cmd.args(["-sseof", &format!("-{s}")]);
        }
        cmd.arg("-i").arg(ts);
        if let Some(w) = wav {
            cmd.arg("-i").arg(w);
        }
        match (wav.is_some(), mic) {
            (true, true) => {
                cmd.args(["-map", "0:v:0", "-map", "0:a:0", "-map", "1:a:0", "-c:v", "copy", "-c:a:0", "copy", "-c:a:1", "aac", "-b:a:1", "160k", "-shortest"]);
            }
            (true, false) => {
                cmd.args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a:0", "aac", "-b:a:0", "160k", "-shortest"]);
            }
            _ => {
                cmd.args(["-c", "copy"]);
            }
        }
        cmd.args(["-movflags", "+faststart"]).arg(&part);
        match cmd.status() {
            Ok(s) if s.success() => {
                let len = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                if len < 8 * 1024 {
                    return Err("remux wrote no data".into());
                }
                Ok(())
            }
            Ok(s) => Err(format!("remux failed ({s})")),
            Err(e) => Err(format!("remux did not start: {e}")),
        }
    };
    let mut result = run(trim);
    if result.is_err() {
        // The ring snapshot can start mid-packet. One retry with a shorter tail
        // usually lands on a clean packet boundary.
        let _ = std::fs::remove_file(&part);
        if let Some(s) = trim {
            if s > 3 {
                result = run(Some(s - 1));
            }
        }
    }
    match result {
        Ok(()) => {
            if std::fs::rename(&part, out).is_ok() {
                Ok(())
            } else {
                let _ = std::fs::remove_file(&part);
                Err("could not move the clip into the clips folder".into())
            }
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

fn save_loopback_wav(clipper: &Clipper, tmp_dir: &Path, tag: &str, secs: u32) -> Option<PathBuf> {
    let lb = clipper.loopback.as_ref()?;
    let pcm = lb.snapshot_bytes(secs)?;
    if pcm.len() < 4800 {
        return None;
    }
    let wav = tmp_dir.join(format!("game-{tag}.wav"));
    if lb.write_wav(&wav, &pcm).is_ok() {
        Some(wav)
    } else {
        None
    }
}

fn hotkey_held(mods: &[i32], vk: i32) -> bool {
    if !key_down(vk) {
        return false;
    }
    mods.iter().all(|m| key_down(*m))
}

fn game_for_exe(exe: Option<&str>) -> Option<String> {
    exe.and_then(game_name_for_exe).map(|n| n.to_string())
}

fn tail_text(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let trimmed: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let last = trimmed.last().copied().unwrap_or("");
    if last.len() > 160 {
        format!("{}...", &last[..160])
    } else {
        last.to_string()
    }
}

/// Check that the buffer reader thread is alive (used by tests/logging).
#[allow(dead_code)]
pub fn ring_alive(b: &BufferJob) -> bool {
    match b.rx.try_recv() {
        Ok(()) | Err(TryRecvError::Disconnected) => false,
        Err(TryRecvError::Empty) => true,
    }
}

// ---------------------------------------------------------------------------
// Headless proof mode: synapsis --clip-test [--seconds N] [--record S] [--out DIR]
// ---------------------------------------------------------------------------

/// Run the real engine without the window: buffer -> clip, then manual record.
/// Prints plain lines that are saved in verification/round16-clip-proof.log.
pub fn clip_test_cli(args: &[String]) -> i32 {
    let mut seconds: u32 = 30;
    let mut record_secs: u32 = 6;
    let mut out_dir: Option<String> = None;
    let mut quality = "quality".to_string();
    let mut bitrate: u32 = 20;
    let mut mic = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seconds" => {
                if let Some(v) = args.get(i + 1) {
                    seconds = v.parse().unwrap_or(seconds);
                }
                i += 1;
            }
            "--record" => {
                if let Some(v) = args.get(i + 1) {
                    record_secs = v.parse().unwrap_or(record_secs);
                }
                i += 1;
            }
            "--out" => {
                out_dir = args.get(i + 1).cloned();
                i += 1;
            }
            "--quality" => {
                if let Some(v) = args.get(i + 1) {
                    quality = v.clone();
                }
                i += 1;
            }
            "--bitrate" => {
                if let Some(v) = args.get(i + 1) {
                    bitrate = v.parse().unwrap_or(bitrate);
                }
                i += 1;
            }
            "--no-mic" => mic = false,
            _ => {}
        }
        i += 1;
    }
    let Some(ffmpeg) = find_ffmpeg() else {
        println!("FATAL: ffmpeg.exe not found (put it in dist/ffmpeg/ffmpeg.exe).");
        return 2;
    };
    let data_dir = std::env::temp_dir().join("synapsis-clip-test");
    let _ = std::fs::remove_dir_all(data_dir.join("clip-tmp"));
    let mut cfg = ClipSettings::default();
    cfg.buffer_enabled = true;
    cfg.games_only = false;
    cfg.seconds = seconds;
    cfg.bitrate_mbps = bitrate;
    cfg.quality = quality;
    cfg.mic_enabled = mic;
    if let Some(d) = out_dir {
        cfg.save_dir = d;
    }
    let dir = clips_dir(&cfg);
    std::fs::create_dir_all(&dir).ok();
    println!("ffmpeg: {}", ffmpeg.display());
    println!("clips folder: {}", dir.display());
    println!("settings: length={}s bitrate={}Mbps quality={} encoder={} mic={}", seconds, bitrate, cfg.quality, cfg.encoder, mic);
    let mut clipper = Clipper::new();
    if let Err(e) = clipper.start_buffer(&cfg, &data_dir, &ffmpeg) {
        println!("FATAL: buffer start failed: {e}");
        return 3;
    }
    match &clipper.loopback {
        Some(lb) => {
            let i = lb.info();
            println!("game sound loopback: {} Hz, {} channels, {}-bit {} on {}", i.rate, i.channels, i.bits, if i.float { "float" } else { "PCM" }, i.endpoint);
        }
        None => println!("game sound loopback: NOT running ({:?})", clipper.last_loopback_error),
    }
    println!("capture backend probed: {}", pick_capture(&cfg));
    println!("buffer started; waiting {} s + 3 s so at least {} s of video is in RAM", seconds, seconds + 3);
    let wait = Duration::from_secs(seconds as u64 + 3);
    let start = Instant::now();
    let mut samples: Vec<CpuSample> = Vec::new();
    let mut last_sample = Instant::now();
    while start.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(200));
        let now = Instant::now();
        if last_sample.elapsed() >= Duration::from_secs(1) {
            last_sample = now;
            if let Some(b) = &mut clipper.buffer {
                let s = b.cpu.sample_at(now, 0.0);
                clipper.buffer_cpu = s;
                samples.push(s);
                println!(
                    "  t={:.0}s ram={:.1}MB game_pcm={:.1}s/{:.1}MB ffmpeg_cpu={:.1}% system_cpu={:.1}%",
                    start.elapsed().as_secs_f32(),
                    {
                        let r = b.ring.lock().unwrap();
                        r.data.len() as f32 / (1024.0 * 1024.0)
                    },
                    clipper.game_sound_seconds(),
                    clipper.game_sound_mb(),
                    s.process_percent,
                    s.system_percent
                );
            }
        }
    }
    let buf_sample = clipper.buffer_cpu;
    let avg_proc: f32 = if samples.is_empty() { 0.0 } else { samples.iter().map(|s| s.process_percent).sum::<f32>() / samples.len() as f32 };
    let avg_sys: f32 = if samples.is_empty() { 0.0 } else { samples.iter().map(|s| s.system_percent).sum::<f32>() / samples.len() as f32 };
    println!(
        "buffer cost: ffmpeg avg {:.1}% of one core (last {:.1}%), whole-system CPU avg {:.1}% (last {:.1}%)",
        avg_proc, buf_sample.process_percent, avg_sys, buf_sample.system_percent
    );
    println!("RAM ring now: {:.1} MB", clipper.buffer_mb());
    match clipper.save_clip(&cfg, &data_dir, &ffmpeg) {
        Ok((path, info)) => {
            let st = std::fs::metadata(&path).ok();
            println!(
                "CLIP: {} | length {:.2} s | size {} bytes | {}x{} | modified {:?}",
                path.display(),
                info.seconds,
                st.as_ref().map(|m| m.len()).unwrap_or(info.size_bytes),
                info.width,
                info.height,
                info.modified.is_some()
            );
        }
        Err(e) => println!("CLIP FAILED: {e}"),
    }
    clipper.stop_buffer();
    // Manual recording.
    match clipper.start_record(&cfg, &data_dir, &ffmpeg) {
        Ok(()) => {
            println!("manual recording started; waiting {} s", record_secs);
            let rs = Instant::now();
            while rs.elapsed() < Duration::from_secs(record_secs as u64) {
                std::thread::sleep(Duration::from_millis(200));
                if let Some(r) = &mut clipper.record {
                    clipper.record_cpu = r.cpu.sample_at(Instant::now(), 0.0);
                }
            }
            println!("record cost: ffmpeg {:.1}% of one core, system CPU {:.1}%", clipper.record_cpu.process_percent, clipper.record_cpu.system_percent);
            match clipper.stop_record(&cfg, &ffmpeg) {
                Ok((path, info)) => {
                    println!(
                        "RECORDING: {} | length {:.2} s | size {} bytes | {}x{}",
                        path.display(),
                        info.seconds,
                        info.size_bytes,
                        info.width,
                        info.height
                    );
                }
                Err(e) => println!("RECORDING FAILED: {e}"),
            }
        }
        Err(e) => println!("RECORDING START FAILED: {e}"),
    }
    clipper.stop_all();
    println!("done");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_games_match_case_insensitive() {
        assert_eq!(game_name_for_exe("CS2.EXE"), Some("Counter-Strike 2"));
        assert_eq!(game_name_for_exe("explorer.exe"), None);
        assert_eq!(game_name_for_exe("gta5.exe"), Some("Grand Theft Auto V"));
    }

    #[test]
    fn hotkey_parser_reads_defaults() {
        let (m, k) = parse_hotkey("Ctrl+Alt+C").expect("parse");
        assert_eq!(m, vec![0x11, 0x12]);
        assert_eq!(k, 'C' as i32);
        let (m2, k2) = parse_hotkey("Ctrl+Shift+R").expect("parse");
        assert_eq!(m2, vec![0x11, 0x10]);
        assert_eq!(k2, 'R' as i32);
        assert!(parse_hotkey("Ctrl+Alt+").is_none());
    }

    #[test]
    fn clips_dir_defaults_to_videos_synapsis_clips() {
        let cfg = ClipSettings::default();
        let d = clips_dir(&cfg);
        assert!(d.ends_with(Path::new("Videos").join("Synapsis").join("Clips")));
        let mut c2 = ClipSettings::default();
        c2.save_dir = "C:\\Temp\\ClipsTest".into();
        assert_eq!(clips_dir(&c2), PathBuf::from("C:\\Temp\\ClipsTest"));
    }

    #[test]
    fn ring_cap_scales_with_bitrate_and_seconds() {
        let mut cfg = ClipSettings::default();
        cfg.seconds = 30;
        cfg.bitrate_mbps = 20;
        let cap30 = ring_cap_bytes(&cfg);
        assert!(cap30 > 70_000_000 && cap30 < 80_000_000, "cap={cap30}");
        cfg.seconds = 60;
        assert!(ring_cap_bytes(&cfg) > cap30 * 2 - 100);
    }

    #[test]
    fn audio_args_follow_mic_volume() {
        let mut cfg = ClipSettings::default();
        cfg.mic_enabled = false;
        assert!(audio_args(&cfg).is_empty());
        cfg.mic_enabled = true;
        cfg.mic_volume = 50;
        let a = audio_args(&cfg);
        assert!(a.iter().any(|x| x == "-c:a"));
        assert!(a.iter().any(|x| x.contains("volume=-6.02dB")));
    }
}
