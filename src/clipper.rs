//! Round 16 game clipping (Cortex clips).
//!
//! Lightweight engine built on a bundled ffmpeg process:
//! - Capture: software GDI capture (`gdigrab`) of the desktop, scaled to 1920x1080.
//!   Round 22: the replay buffer watches the screen with a tiny 48x27 thumbnail
//!   check. When the screen is idle it runs ffmpeg at 2 fps (low cost); when the
//!   screen changes it restarts capture at 60 fps without losing the RAM ring
//!   (MPEG-TS timestamps continue through `-output_ts_offset`), then drops back
//!   to 2 fps after 1.5 s without changes. The rate switch is logged.
//! - Encode: GPU H.264 through AMD AMF (`h264_amf`) when available; `libx264`
//!   only when the user picks CPU encoding.
//! - Replay buffer: the ffmpeg MPEG-TS stream is read from stdout into a RAM
//!   ring (no constant disk writes). The ring is pre-sized to its cap so it never
//!   doubles. A clip is cut from the ring with `-sseof -N` and remuxed to MP4
//!   without re-encoding.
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

    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub size: u32,
        pub width: i32,
        pub height: i32,
        pub planes: u16,
        pub bit_count: u16,
        pub compression: u32,
        pub size_image: u32,
        pub x_ppm: i32,
        pub y_ppm: i32,
        pub clr_used: u32,
        pub clr_important: u32,
    }

    #[repr(C)]
    pub struct BitmapInfo {
        pub header: BitmapInfoHeader,
        pub colors: [u32; 1],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct LastInputInfo {
        pub cb_size: u32,
        pub dw_time: u32,
    }

    extern "system" {
        pub fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
        pub fn GetTickCount() -> u32;
        pub fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        pub fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        pub fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        pub fn DeleteDC(hdc: *mut c_void) -> i32;
        pub fn CreateDIBSection(hdc: *mut c_void, bmi: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> *mut c_void;
        pub fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        pub fn DeleteObject(obj: *mut c_void) -> i32;
        pub fn StretchBlt(hdc_dst: *mut c_void, x: i32, y: i32, w: i32, h: i32, hdc_src: *mut c_void, x1: i32, y1: i32, w1: i32, h1: i32, rop: u32) -> i32;
        pub fn SetStretchBltMode(hdc: *mut c_void, mode: i32) -> i32;
        pub fn GetSystemMetrics(index: i32) -> i32;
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
    #[cfg(target_os = "linux")]
    {
        unsafe {
            let t = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            if !libc::localtime_r(&t, &mut tm).is_null() {
                return format!(
                    "{:04}{:02}{:02}_{:02}{:02}{:02}",
                    tm.tm_year + 1900,
                    tm.tm_mon + 1,
                    tm.tm_mday,
                    tm.tm_hour,
                    tm.tm_min,
                    tm.tm_sec
                );
            }
        }
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("{secs}")
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        crate::driver::platform::foreground_process_name()
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        None
    }
}

/// Key down right now (GetAsyncKeyState high bit on Windows; read-only evdev key state on
/// Linux through the shared input monitor).
pub fn key_down(vk: i32) -> bool {
    #[cfg(windows)]
    unsafe {
        (win::GetAsyncKeyState(vk) as u16 & 0x8000) != 0
    }
    #[cfg(target_os = "linux")]
    {
        crate::driver::platform::key_down(vk)
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        let _ = vk;
        false
    }
}

/// Parse "Ctrl+Alt+C" into (modifiers, virtual key).
/// Modifiers: Ctrl 0x11, Alt 0x12, Shift 0x10. Key: A-Z or 0-9.
/// Requires at least one modifier and rejects unknown parts, so an invalid hotkey can never
/// fire from a bare key press and never looks active when it does nothing.
pub fn parse_hotkey(text: &str) -> Option<(Vec<i32>, i32)> {
    let mut mods = Vec::new();
    let mut key = None;
    for part in text.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "control" => {
                if !mods.contains(&0x11) {
                    mods.push(0x11);
                }
            }
            "alt" => {
                if !mods.contains(&0x12) {
                    mods.push(0x12);
                }
            }
            "shift" => {
                if !mods.contains(&0x10) {
                    mods.push(0x10);
                }
            }
            "" => {}
            _ => {
                let up = p.to_ascii_uppercase();
                let bytes = up.as_bytes();
                if key.is_some() || bytes.len() != 1 {
                    return None;
                }
                if bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit() {
                    key = Some(bytes[0] as i32);
                } else {
                    return None;
                }
            }
        }
    }
    if mods.is_empty() {
        return None;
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
        pid as usize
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
    #[cfg(target_os = "linux")]
    {
        // /proc/<pid>/stat: utime and stime are fields 14 and 15 (1-based), in clock ticks.
        let stat = std::fs::read_to_string(format!("/proc/{handle}/stat")).ok()?;
        let after = stat.rsplit_once(')')?.1;
        let fields: Vec<&str> = after.split_whitespace().collect();
        let utime: f64 = fields.get(11)?.parse().ok()?;
        let stime: f64 = fields.get(12)?.parse().ok()?;
        Some((utime + stime) / 100.0)
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        // /proc/stat "cpu" line: user nice system idle iowait irq softirq steal ...
        let stat = std::fs::read_to_string("/proc/stat").ok()?;
        let line = stat.lines().next()?;
        let vals: Vec<f64> = line
            .split_whitespace()
            .skip(1)
            .take(8)
            .filter_map(|v| v.parse::<f64>().ok())
            .collect();
        if vals.len() < 4 {
            return None;
        }
        let idle_all = vals[3] + vals.get(4).copied().unwrap_or(0.0);
        let total: f64 = vals.iter().sum();
        let busy = (total - idle_all).max(0.0);
        Some((idle_all / 100.0, busy / 100.0))
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        None
    }
}

// ---------------------------------------------------------------------------
// ffmpeg / ffprobe lookup
// ---------------------------------------------------------------------------

/// FFmpeg executable name on this platform.
#[cfg(windows)]
pub const FFMPEG_FILE: &str = "ffmpeg.exe";
#[cfg(not(windows))]
pub const FFMPEG_FILE: &str = "ffmpeg";

/// Expand %VAR% references in a PATH entry (registry PATH values are often REG_EXPAND_SZ).
pub(crate) fn expand_env_vars(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(j) = after.find('%') {
            let name = &after[..j];
            if !name.is_empty() && !name.contains('%') && !name.contains('\\') && !name.contains('/') {
                if let Some(v) = std::env::var_os(name) {
                    out.push_str(&v.to_string_lossy());
                }
                rest = &after[j + 1..];
                continue;
            }
        }
        out.push('%');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// PATH entries from the running process environment.
fn env_path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

#[cfg(windows)]
fn registry_path_dirs(root: windows_sys::Win32::System::Registry::HKEY, sub: &str) -> Vec<PathBuf> {
    use windows_sys::Win32::System::Registry::*;
    let mut out = Vec::new();
    let sub_w: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = "Path".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut key = std::ptr::null_mut();
        if RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return out;
        }
        let mut ty: u32 = 0;
        let mut len: u32 = 0;
        if RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null(), &mut ty, std::ptr::null_mut(), &mut len) == 0 && len > 0 {
            let mut buf = vec![0u16; (len as usize / 2) + 2];
            let mut l2 = (buf.len() * 2) as u32;
            if RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null(), &mut ty, buf.as_mut_ptr() as *mut u8, &mut l2) == 0 {
                let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                let text = String::from_utf16_lossy(&buf[..n]);
                for part in text.split(';') {
                    let p = expand_env_vars(part.trim());
                    if !p.is_empty() {
                        out.push(PathBuf::from(p));
                    }
                }
            }
        }
        RegCloseKey(key);
    }
    out
}

/// Saved user PATH entries (HKCU\Environment\Path) on Windows; empty elsewhere.
pub(crate) fn user_path_dirs() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        registry_path_dirs(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER, "Environment")
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Saved machine PATH entries on Windows; empty elsewhere.
pub(crate) fn machine_path_dirs() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        registry_path_dirs(
            windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment",
        )
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// True when `dirs` lists `dir` (case-insensitive, trailing separators ignored).
#[allow(dead_code)]
pub(crate) fn path_contains(dirs: &[PathBuf], dir: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim().trim_end_matches(['\\', '/']).replace('/', "\\").to_ascii_lowercase();
    let want = norm(dir);
    dirs.iter().any(|d| norm(d) == want)
}

/// FFmpeg path found by the app's own check (data folder copy, or a PATH entry found in the
/// saved user/machine PATH). `find_ffmpeg()` returns it first, so every clip helper
/// (microphone probe, capture probe, buffer, recording, thumbnails) uses one binary.
static RESOLVED_FFMPEG: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Remember (or clear) the FFmpeg path the app check found.
pub fn set_resolved_ffmpeg(path: Option<PathBuf>) {
    if let Ok(mut g) = RESOLVED_FFMPEG.lock() {
        *g = path;
    }
}

fn resolved_ffmpeg() -> Option<PathBuf> {
    RESOLVED_FFMPEG.lock().ok().and_then(|g| g.clone()).filter(|p| p.is_file())
}

/// Append `dir` to a PATH value unless an equal entry is already there (case-insensitive,
/// trailing separators ignored). Returns None when the entry is already present.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn append_path_entry(current: &str, dir: &str) -> Option<String> {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).replace('/', "\\").to_ascii_lowercase();
    let want = norm(dir);
    if current.split(';').any(|e| norm(e) == want) {
        return None;
    }
    let mut new_path = current.trim_end_matches(';').to_string();
    if !new_path.is_empty() {
        new_path.push(';');
    }
    new_path.push_str(dir);
    Some(new_path)
}

/// Find FFmpeg: the resolved path from the app check first, then the data folder is NOT
/// checked here (use `find_ffmpeg_in`), the bundled copy next to the exe, the development
/// tools folder, the SYNAPSIS_FFMPEG variable, or PATH (process PATH). Cheap: no registry
/// reads, so it is safe to call every frame.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Some(p) = resolved_ffmpeg() {
        return Some(p);
    }
    if let Ok(p) = std::env::var("SYNAPSIS_FFMPEG") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    #[cfg(windows)]
    const LOCAL_RELS: [&str; 3] = ["ffmpeg/ffmpeg.exe", "ffmpeg.exe", "tools/ffmpeg/ffmpeg.exe"];
    #[cfg(not(windows))]
    const LOCAL_RELS: [&str; 3] = ["ffmpeg/ffmpeg", "ffmpeg", "tools/ffmpeg/ffmpeg"];
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    if let Some(dir) = exe_dir {
        for rel in LOCAL_RELS {
            let p = dir.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Development fallback: the project tools folder.
    let dev = PathBuf::from(LOCAL_RELS[2]);
    if dev.is_file() {
        return Some(dev);
    }
    for dir in env_path_dirs() {
        let p = dir.join(FFMPEG_FILE);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Find FFmpeg including the data folder copy (`<data>/ffmpeg/ffmpeg.exe`). Cheap per-frame lookup.
pub fn find_ffmpeg_in(data_dir: &Path) -> Option<PathBuf> {
    let local = data_dir.join("ffmpeg").join(FFMPEG_FILE);
    if local.is_file() {
        return Some(local);
    }
    find_ffmpeg()
}

/// Find FFmpeg for the first-run check: data folder, app folder, process PATH, and on Windows
/// the saved user and machine PATH from the registry, so a PATH change made while the app runs
/// (or written by the automatic install) is seen at once.
pub fn find_ffmpeg_fresh(data_dir: &Path) -> Option<PathBuf> {
    let local = data_dir.join("ffmpeg").join(FFMPEG_FILE);
    if local.is_file() {
        return Some(local);
    }
    if let Some(p) = find_ffmpeg() {
        return Some(p);
    }
    for dir in user_path_dirs().into_iter().chain(machine_path_dirs().into_iter()) {
        let p = dir.join(FFMPEG_FILE);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_ffprobe(ffmpeg: &Path) -> Option<PathBuf> {
    let dir = ffmpeg.parent()?;
    #[cfg(windows)]
    let rels: [&str; 2] = ["ffprobe.exe", "ffprobe/ffprobe.exe"];
    #[cfg(not(windows))]
    let rels: [&str; 2] = ["ffprobe", "ffprobe/ffprobe"];
    for rel in rels {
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
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let videos = home.map(|p| p.join("Videos")).unwrap_or_else(|| PathBuf::from("."));
    videos.join("Synapsis").join("Clips")
}

pub fn valid_lengths() -> [u32; 4] {
    [15, 30, 60, 120]
}

/// Open a file or folder with the desktop's default handler: explorer.exe on Windows,
/// xdg-open on Linux. Used by the Clips tab and the Migration card.
pub fn open_in_system(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg(path.as_os_str());
        crate::win_proc::hidden(cmd).spawn().map(|_| ()).map_err(|e| format!("{e}"))
    }
    #[cfg(not(windows))]
    {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(path.as_os_str()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cmd.spawn().map(|_| ()).map_err(|e| format!("xdg-open did not start: {e}"))
    }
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
    #[cfg(windows)]
    {
        let dev = default_mic_name();
        vec!["-f".into(), "dshow".into(), "-i".into(), format!("audio={dev}")]
    }
    #[cfg(target_os = "linux")]
    {
        // PulseAudio / PipeWire source name (the Kraken V4 chat source when present, else the
        // default source). The microphone is opened as a normal capture stream only.
        let dev = default_mic_name();
        vec!["-f".into(), "pulse".into(), "-i".into(), dev]
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        let _ = cfg;
        Vec::new()
    }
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
#[cfg(windows)]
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

#[cfg(windows)]
fn dshow_has_audio(name: &str) -> bool {
    let Some(ff) = find_ffmpeg() else { return false };
    let out = crate::win_proc::hidden(Command::new(ff))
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

/// Linux microphone source name for ffmpeg `-f pulse`: the Kraken V4 chat source when it is
/// present in PulseAudio/PipeWire, otherwise the default source.
#[cfg(target_os = "linux")]
pub fn default_mic_name() -> String {
    let run = |args: &[&str]| -> Option<String> {
        let out = Command::new("pactl")
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if let Some(list) = run(&["list", "short", "sources"]) {
        let mut fallback_kraken: Option<String> = None;
        for line in list.lines() {
            let Some(name) = line.split_whitespace().nth(1) else { continue };
            let low = name.to_ascii_lowercase();
            if low.ends_with(".monitor") {
                continue;
            }
            if low.contains("kraken") && (low.contains("chat") || low.contains("mic")) {
                return name.to_string();
            }
            if low.contains("kraken") && fallback_kraken.is_none() {
                fallback_kraken = Some(name.to_string());
            }
        }
        if let Some(k) = fallback_kraken {
            return k;
        }
    }
    if let Some(def) = run(&["get-default-source"]) {
        let name = def.trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    "default".into()
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn default_mic_name() -> String {
    "default".into()
}

/// Round 22 capture rates. The replay buffer runs at IDLE_FPS while the screen
/// does not change and switches to FULL_FPS within a fraction of a second of
/// motion (measured in `verification/round22-*`).
pub const IDLE_FPS: u32 = 2;
pub const FULL_FPS: u32 = 60;
/// Screen must be unchanged this long before capture drops back to IDLE_FPS.
const IDLE_AFTER_MS: u64 = 1500;
/// Change check interval and thumbnail size for the idle detector. Reading the
/// screen through GDI costs a few ms here, so the thumbnail is taken every
/// MONITOR_POLL_MS (250 ms) while idle. New keyboard/mouse input (GetLastInputInfo,
/// free) triggers an extra check within 50 ms, so input-driven motion wakes fast.
const MONITOR_POLL_MS: u64 = 250;
const THUMB_W: i32 = 48;
const THUMB_H: i32 = 27;
/// A thumbnail pixel counts as changed when a colour channel moves by more than
/// this (0..255). Motion needs at least THUMB_DIFF_PIXELS changed pixels AND
/// changes in at least two thirds of the screen width: a blinking caret, a
/// ticking clock or a CPU counter in one tile stays idle.
const THUMB_DIFF_LEVEL: i32 = 16;
const THUMB_DIFF_PIXELS: usize = 6;

/// Capture backend. `Dxgi` is the real desktop capture (DXGI Desktop Duplication
/// through ffmpeg's `ddagrab`), scaled and converted to NV12 on the GPU by AMF's
/// `vpp_amf` filter. `Gdi` is the software fallback (`gdigrab` + CPU `scale`),
/// used only when DXGI delivers no frames (locked session or display off).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureBackend {
    Dxgi,
    Gdi,
    /// Linux X11 screen grab through ffmpeg x11grab (CPU scale + libx264).
    #[cfg(target_os = "linux")]
    X11,
}

impl CaptureBackend {
    pub fn label(self) -> &'static str {
        match self {
            CaptureBackend::Dxgi => "DXGI Desktop Duplication (ddagrab, GPU scale/convert vpp_amf)",
            CaptureBackend::Gdi => "GDI software fallback (gdigrab, CPU scale)",
            #[cfg(target_os = "linux")]
            CaptureBackend::X11 => "X11 screen capture (ffmpeg x11grab, CPU scale, libx264)",
        }
    }
}

#[cfg(target_os = "linux")]
fn x11_screen_size() -> Option<(u16, u16)> {
    use x11rb::connection::Connection;
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let screen = conn.setup().roots.get(screen_num)?;
    let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
    if w == 0 || h == 0 {
        None
    } else {
        Some((w, h))
    }
}

/// Probe arguments: two frames of the exact DXGI capture/encode chain the
/// buffer will run for this encoder (audio inputs left out), so the probe
/// cannot pass while the real chain would fail.
fn probe_capture_args(cfg: &ClipSettings) -> Vec<String> {
    let mut probe = cfg.clone();
    probe.mic_enabled = false;
    #[cfg(windows)]
    let mut a = capture_encode_args(&probe, 30, CaptureBackend::Dxgi);
    #[cfg(target_os = "linux")]
    let mut a = capture_encode_args(&probe, 30, CaptureBackend::X11);
    #[cfg(all(not(windows), not(target_os = "linux")))]
    let mut a = capture_encode_args(&probe, 30, CaptureBackend::Gdi);
    a.extend(["-frames:v".into(), "2".into(), "-f".into(), "null".into(), "-".into()]);
    a
}

/// Probe once per buffer start whether DXGI Desktop Duplication delivers frames.
/// Spawned hidden (`CREATE_NO_WINDOW`); a locked session or a display that is
/// off delivers no frame within 5 s and falls back to GDI.
fn pick_capture(cfg: &ClipSettings) -> CaptureBackend {
    #[cfg(target_os = "linux")]
    {
        let _ = cfg;
        return CaptureBackend::X11;
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        let _ = cfg;
        return CaptureBackend::Gdi;
    }
    #[cfg(windows)]
    {
    let Some(ff) = find_ffmpeg() else { return CaptureBackend::Gdi };
    let mut child = match crate::win_proc::hidden(Command::new(ff))
        .args(probe_capture_args(cfg))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return CaptureBackend::Gdi,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return if s.success() { CaptureBackend::Dxgi } else { CaptureBackend::Gdi },
            _ => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return CaptureBackend::Gdi;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    }
}

/// Build the capture -> encode arguments shared by buffer and recording.
/// `fps` is the capture rate (2 while idle, 60 during motion).
fn capture_encode_args(cfg: &ClipSettings, fps: u32, backend: CaptureBackend) -> Vec<String> {
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
    let cpu_encode = cfg.encoder == "x264";
    match backend {
        CaptureBackend::Dxgi => {
            a.extend(["-init_hw_device".into(), "d3d11va=dx".into()]);
            // GPU frames stay on the GPU: ddagrab captures, vpp_amf scales to
            // 1920x1080 and converts to NV12 for h264_amf. With the CPU encoder
            // the frames are downloaded and scaled on the CPU instead.
            let filter = if cpu_encode {
                format!("ddagrab=output_idx=0:framerate={fps}:dup_frames=1,hwdownload,format=bgra,scale=1920:1080:flags=fast_bilinear")
            } else {
                format!("ddagrab=output_idx=0:framerate={fps}:dup_frames=1,vpp_amf=w=1920:h=1080:format=nv12")
            };
            a.extend(["-filter_complex".into(), filter]);
            a.extend(audio_input_args(cfg));
        }
        CaptureBackend::Gdi => {
            a.extend([
                "-f".into(),
                "gdigrab".into(),
                "-framerate".into(),
                fps.to_string(),
                "-i".into(),
                "desktop".into(),
            ]);
            a.extend(audio_input_args(cfg));
            a.extend(["-vf".into(), "scale=1920:1080:flags=fast_bilinear".into()]);
        }
        #[cfg(target_os = "linux")]
        CaptureBackend::X11 => {
            // Real desktop capture through X11 (Xvfb or a real X11 session). The ffmpeg
            // x11grab input reads the whole screen at the requested rate; no GPU encoder is
            // assumed on Linux, so libx264 is always used.
            let disp = std::env::var("DISPLAY").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let mut target = disp.unwrap_or_else(|| ":0".into());
            if !target.contains('.') {
                target.push_str(".0");
            }
            target.push_str("+0,0");
            a.extend(["-f".into(), "x11grab".into(), "-framerate".into(), fps.to_string()]);
            if let Some((w, h)) = x11_screen_size() {
                a.extend(["-video_size".into(), format!("{w}x{h}")]);
            }
            a.extend(["-i".into(), target]);
            a.extend(audio_input_args(cfg));
            a.extend(["-vf".into(), "scale=1920:1080:flags=fast_bilinear,format=yuv420p".into()]);
        }
    }
    a.extend(audio_args(cfg));
    #[cfg(target_os = "linux")]
    {
        let _ = (cpu_encode, quality_arg(cfg));
        a.extend(["-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into(), "-tune".into(), "zerolatency".into()]);
    }
    #[cfg(not(target_os = "linux"))]
    {
        if cpu_encode {
            a.extend(["-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into()]);
        } else {
            a.extend(["-c:v".into(), "h264_amf".into(), "-quality".into(), quality_arg(cfg).into()]);
        }
    }
    let b = bitrate_bps(cfg);
    // Keyframe every second at full rate, every 2 s at idle, so a clip cut with
    // `-sseof` starts close to the requested length in both modes.
    let gop = if fps <= 10 { 4 } else { 60 };
    #[cfg(not(target_os = "linux"))]
    a.extend(["-rc".into(), "cbr".into()]);
    a.extend([
        "-b:v".into(),
        format!("{}k", b / 1000),
        "-maxrate".into(),
        format!("{}k", b / 1000),
        "-bufsize".into(),
        format!("{}k", b / 500),
        "-g".into(),
        gop.to_string(),
        "-bf".into(),
        "0".into(),
    ]);
    a
}

/// Grab a tiny thumbnail of the whole desktop (GDI StretchBlt to 48x27 BGRA).
fn grab_thumbnail() -> Option<Vec<u8>> {
    #[cfg(windows)]
    unsafe {
        use std::ptr::null_mut;
        let sw = win::GetSystemMetrics(0);
        let sh = win::GetSystemMetrics(1);
        if sw <= 0 || sh <= 0 {
            return None;
        }
        let screen = win::GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = win::CreateCompatibleDC(screen);
        if mem.is_null() {
            win::ReleaseDC(null_mut(), screen);
            return None;
        }
        let bi = win::BitmapInfo {
            header: win::BitmapInfoHeader {
                size: std::mem::size_of::<win::BitmapInfoHeader>() as u32,
                width: THUMB_W,
                height: -THUMB_H,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bmp = win::CreateDIBSection(mem, &bi, 0, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            win::DeleteDC(mem);
            win::ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = win::SelectObject(mem, bmp);
        win::SetStretchBltMode(mem, 3); // COLORONCOLOR: fastest
        let ok = win::StretchBlt(mem, 0, 0, THUMB_W, THUMB_H, screen, 0, 0, sw, sh, 0x00CC_0020);
        let out = if ok != 0 {
            let len = (THUMB_W * THUMB_H * 4) as usize;
            Some(std::slice::from_raw_parts(bits as *const u8, len).to_vec())
        } else {
            None
        };
        win::SelectObject(mem, old);
        win::DeleteObject(bmp);
        win::DeleteDC(mem);
        win::ReleaseDC(null_mut(), screen);
        out
    }
    #[cfg(target_os = "linux")]
    {
        // Read the X11 root window image with x11rb and sample it down to a 48x27
        // thumbnail. Used only for the idle/motion rate detector.
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
        let (conn, screen_num) = x11rb::connect(None).ok()?;
        let screen = conn.setup().roots.get(screen_num)?;
        let sw = screen.width_in_pixels as u16;
        let sh = screen.height_in_pixels as u16;
        if sw == 0 || sh == 0 {
            return None;
        }
        let reply = conn.get_image(ImageFormat::Z_PIXMAP, screen.root, 0, 0, sw, sh, !0).ok()?.reply().ok()?;
        let data = reply.data;
        let bpp = (((screen.root_depth as usize) + 7) / 8).max(4);
        let stride = sw as usize * bpp;
        if data.len() < stride * sh as usize {
            return None;
        }
        let mut out = vec![0u8; (THUMB_W * THUMB_H * 4) as usize];
        for y in 0..THUMB_H as usize {
            let sy = (y * sh as usize / THUMB_H as usize).min(sh as usize - 1);
            for x in 0..THUMB_W as usize {
                let sx = (x * sw as usize / THUMB_W as usize).min(sw as usize - 1);
                let s = sy * stride + sx * bpp;
                let d = (y * THUMB_W as usize + x) * 4;
                out[d] = data[s];
                out[d + 1] = data[s + 1];
                out[d + 2] = data[s + 2];
                out[d + 3] = 255;
            }
        }
        Some(out)
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        None
    }
}

/// Difference summary of two thumbnails: (changed pixels, thirds bitmask,
/// min x, max x, min y, max y) in thumbnail cells.
fn thumb_diff(a: &[u8], b: &[u8]) -> (usize, u8, i32, i32, i32, i32) {
    let w = THUMB_W as usize;
    let (mut count, mut thirds) = (0usize, 0u8);
    let (mut minx, mut maxx, mut miny, mut maxy) = (w as i32, -1i32, THUMB_H, -1i32);
    if a.len() != b.len() {
        return (usize::MAX, 7, 0, w as i32 - 1, 0, THUMB_H - 1);
    }
    for i in (0..a.len()).step_by(4) {
        let d0 = (a[i] as i32 - b[i] as i32).abs();
        let d1 = (a[i + 1] as i32 - b[i + 1] as i32).abs();
        let d2 = (a[i + 2] as i32 - b[i + 2] as i32).abs();
        if d0.max(d1).max(d2) > THUMB_DIFF_LEVEL {
            count += 1;
            let px = i / 4;
            let x = (px % w) as i32;
            let y = (px / w) as i32;
            thirds |= 1 << (x * 3 / w as i32);
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
        }
    }
    (count, thirds, minx, maxx, miny, maxy)
}

/// True when two thumbnails differ in at least THUMB_DIFF_PIXELS pixels that
/// are spread over at least two horizontal thirds of the screen.
fn thumb_changed(a: &[u8], b: &[u8]) -> bool {
    let (count, thirds, ..) = thumb_diff(a, b);
    count >= THUMB_DIFF_PIXELS && thirds.count_ones() >= 2
}

/// Lightweight screen-change watcher for the replay buffer (48x27 thumbnail
/// every MONITOR_POLL_MS = 250 ms, plus an extra check within 50 ms of new
/// keyboard/mouse input). It only records when the screen last changed; the
/// clipper tick reads that time to switch capture between idle and full rate.
struct ClipMonitor {
    stop: Arc<std::sync::atomic::AtomicBool>,
    last_change: Arc<Mutex<Option<Instant>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ClipMonitor {
    fn start() -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let stop = Arc::new(AtomicBool::new(false));
        let last_change: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let s2 = Arc::clone(&stop);
        let l2 = Arc::clone(&last_change);
        let handle = std::thread::Builder::new()
            .name("synapsis-clip-monitor".into())
            .spawn(move || {
                let _ = crate::crash::guard_background("clip monitor", (), move || {
                    let mut prev: Option<Vec<u8>> = None;
                    let mut fails = 0u32;
                    let mut last_grab = Instant::now() - Duration::from_secs(1);
                    let mut last_input = 0u32;
                    while !s2.load(Ordering::SeqCst) {
                        let mut due = last_grab.elapsed() >= Duration::from_millis(MONITOR_POLL_MS);
                        if !due {
                            // Fast path: any new keyboard/mouse input asks for a check now.
                            // GetLastInputInfo is Windows only; other platforms use the 250 ms poll.
                            #[cfg(windows)]
                            {
                                let mut li = win::LastInputInfo::default();
                                li.cb_size = std::mem::size_of::<win::LastInputInfo>() as u32;
                                let ok = unsafe { win::GetLastInputInfo(&mut li) } != 0;
                                if ok && li.dw_time != last_input {
                                    last_input = li.dw_time;
                                    due = true;
                                }
                            }
                        }
                        if !due {
                            std::thread::sleep(Duration::from_millis(50));
                            continue;
                        }
                        last_grab = Instant::now();
                        match grab_thumbnail() {
                            Some(now_px) => {
                                fails = 0;
                                let changed = match &prev {
                                    Some(p) => thumb_changed(p, &now_px),
                                    None => false,
                                };
                                prev = Some(now_px);
                                if changed {
                                    if let Ok(mut l) = l2.lock() {
                                        *l = Some(Instant::now());
                                    }
                                }
                            }
                            None => {
                                // No thumbnail possible: keep full rate rather than guess idle.
                                fails += 1;
                                if fails >= 3 {
                                    if let Ok(mut l) = l2.lock() {
                                        *l = Some(Instant::now());
                                    }
                                }
                            }
                        }
                    }
                });
            })
            .ok();
        Self { stop, last_change, handle }
    }

    fn last_change(&self) -> Option<Instant> {
        self.last_change.lock().ok().and_then(|g| *g)
    }
}

impl Drop for ClipMonitor {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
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
    let out = crate::win_proc::hidden(Command::new(probe))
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
    /// Overall buffer start (for the elapsed display).
    started: Instant,
    /// Start of the current ffmpeg capture process.
    job_started: Instant,
    /// MPEG-TS timestamp offset that continues the ring's timestamps across a
    /// capture-rate restart (seconds).
    ts_offset: f64,
    /// True while capture runs at FULL_FPS (motion); false at IDLE_FPS.
    motion: bool,
    /// Time the idle rate started; any screen change recorded after it wakes
    /// full rate even if the UI tick was late (one-off short change).
    idle_mark: Instant,
    /// Capture backend chosen when the buffer started (kept across rate switches).
    backend: CaptureBackend,
    /// When the current ffmpeg child was spawned (for the first-frame timing log).
    switch_at: Instant,
    /// Set by the ring reader thread as soon as the first bytes of this child arrive.
    first_frame_at: Arc<Mutex<Option<Instant>>>,
    /// True once the first full-rate frame arrival has been logged.
    announced: bool,
    reader: Option<std::thread::JoinHandle<()>>,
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
    backend: CaptureBackend,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    /// Written to the app log only (for example capture rate switches); no toast.
    Log,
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
    /// Screen-change watcher while the replay buffer runs.
    monitor: Option<ClipMonitor>,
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
    /// "Save clip now" pressed while the buffer was off or still filling: the buffer starts
    /// (even when Settings would wait for a game) and the clip saves as soon as it is ready.
    pending_save: Option<Instant>,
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
            monitor: None,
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
            pending_save: None,
        }
    }

    /// Ask the clip engine to save a clip now. If the replay buffer is off or still filling,
    /// the next ticks start/arm it and save automatically once enough video is buffered.
    pub fn request_save_clip(&mut self) {
        self.force_save_clip = true;
    }

    pub fn pending_save(&self) -> bool {
        self.pending_save.is_some()
    }

    /// Drop queued clip actions (Save clip now / Start-stop recording requests). Used when
    /// FFmpeg is not available, so an old request does not fire later when FFmpeg appears.
    pub fn cancel_queued_actions(&mut self) {
        self.force_save_clip = false;
        self.force_toggle_record = false;
        self.pending_save = None;
    }

    pub fn buffer_bytes(&self) -> usize {
        self.buffer
            .as_ref()
            .and_then(|b| b.ring.lock().ok().map(|r| r.data.len()))
            .unwrap_or(0)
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

    /// True while the replay buffer captures at full rate (screen changing).
    pub fn buffer_full_rate(&self) -> bool {
        self.buffer.as_ref().map(|b| b.motion).unwrap_or(false)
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
                    self.monitor = None;
                    self.buffer_armed_reason = format!("Capture stopped (ffmpeg exited: {status}). {tail}");
                    self.buffer_failed = Some(self.buffer_armed_reason.clone());
                    let msg = format!("Replay buffer stopped: {}{}", status, if tail.is_empty() { String::new() } else { format!(" - {tail}") });
                    self.push(NoticeKind::Error, msg);
                }
                Ok(None) => {}
                Err(_) => {}
            }
        }
        // Round 22: switch the capture rate between idle and full rate.
        if let Some(ff) = ffmpeg {
            self.poll_capture_rate(cfg, data_dir, ff);
        }
        // Log the wall-clock time from a switch-to-full-rate spawn to the first
        // full-rate frame, so the delay can be read from the log.
        let first_full = self.buffer.as_ref().and_then(|b| {
            if b.motion && !b.announced {
                b.first_frame_at.lock().ok().and_then(|g| *g).map(|t| (t, b.switch_at))
            } else {
                None
            }
        });
        if let Some((t, switch_at)) = first_full {
            if let Some(b) = self.buffer.as_mut() {
                b.announced = true;
            }
            let ms = t.saturating_duration_since(switch_at).as_millis();
            self.push(NoticeKind::Log, format!("Replay buffer: first full-rate frame arrived {ms} ms after the switch started."));
        }
        if self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.last_poll = now;
            self.active_game = game_for_exe(foreground_exe().as_deref());
            // "Save clip now" needs the replay buffer even when Settings would wait for a game
            // or keep the buffer off; it runs until the requested clip is saved.
            let save_wanted = self.pending_save.is_some() || self.force_save_clip;
            if cfg.buffer_enabled || save_wanted {
                let game = self.active_game.clone();
                let want = !cfg.games_only || game.is_some() || save_wanted;
                if want && self.buffer.is_none() {
                    match ffmpeg {
                        Some(ff) => match self.start_buffer(cfg, data_dir, ff) {
                            Ok(()) => {
                                let what = if save_wanted {
                                    format!("Replay buffer started for Save clip now. The clip saves automatically once enough video is buffered (up to {} s).", cfg.seconds)
                                } else if cfg.games_only {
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
                } else if !want && self.buffer.is_some() && !save_wanted {
                    self.stop_buffer();
                    self.buffer_armed_reason = "Waiting for a known game in the foreground.".into();
                    self.push(NoticeKind::Info, format!("Replay buffer paused: no known game in the foreground ({}).", foreground_exe().unwrap_or_else(|| "desktop".into())));
                }
            } else if self.buffer.is_some() {
                self.stop_buffer();
                self.buffer_armed_reason = "Buffer is off in Settings.".into();
            }
            if self.buffer.is_some() {
                self.buffer_armed_reason = if self.pending_save.is_some() {
                    "Running for Save clip now".into()
                } else if cfg.games_only {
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
                    if self.buffer_bytes() >= 64 * 1024 {
                        match self.save_clip(cfg, data_dir, ff) {
                            Ok((path, info)) => {
                                self.pending_save = None;
                                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                self.push(NoticeKind::Saved, format!("Clip saved: {} ({:.1} s, {:.1} MB)", name, info.seconds, info.size_bytes as f32 / (1024.0 * 1024.0)));
                                self.push_cap_removed();
                            }
                            Err(e) => {
                                self.pending_save = None;
                                self.push(NoticeKind::Error, format!("Clip not saved: {e}"));
                            }
                        }
                    } else if self.buffer.is_some() || self.buffer_failed.is_none() {
                        if self.pending_save.is_none() {
                            self.pending_save = Some(Instant::now());
                            let msg = if self.buffer.is_some() {
                                format!("Save clip now: waiting for the replay buffer to collect video (up to {} s kept). The clip saves automatically in a few seconds.", cfg.seconds)
                            } else {
                                format!("Save clip now: the replay buffer is starting. The clip saves automatically as soon as it has enough video (up to {} s kept).", cfg.seconds)
                            };
                            self.push(NoticeKind::Info, msg);
                        }
                    } else {
                        self.push(NoticeKind::Error, "Clip not saved: the replay buffer could not start. See the Replay buffer banner.");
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
        // Pending "Save clip now": save as soon as the replay buffer holds enough video.
        if let Some(since) = self.pending_save {
            if since.elapsed() > Duration::from_secs(20) {
                self.pending_save = None;
                self.push(NoticeKind::Error, "Clip not saved: the replay buffer did not collect enough video within 20 s. Check the Replay buffer tile and try again.");
            } else if self.buffer_bytes() >= 64 * 1024 && since.elapsed() >= Duration::from_secs(4) {
                // Give a freshly started buffer about four seconds of real video before saving,
                // so Save clip now with the buffer Off produces a usable short clip.
                if let Some(ff) = ffmpeg {
                    match self.save_clip(cfg, data_dir, ff) {
                        Ok((path, info)) => {
                            self.pending_save = None;
                            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            self.push(NoticeKind::Saved, format!("Clip saved: {} ({:.1} s, {:.1} MB)", name, info.seconds, info.size_bytes as f32 / (1024.0 * 1024.0)));
                            self.push_cap_removed();
                        }
                        Err(e) if e.contains("not collected enough") => {}
                        Err(e) => {
                            self.pending_save = None;
                            self.push(NoticeKind::Error, format!("Clip not saved: {e}"));
                        }
                    }
                }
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

    fn buffer_output_args(&self, cfg: &ClipSettings, fps: u32, backend: CaptureBackend) -> Vec<String> {
        let mut a = capture_encode_args(cfg, fps, backend);
        a.extend(["-f".into(), "mpegts".into()]);
        a
    }

    /// Spawn one ffmpeg capture -> encode -> MPEG-TS child and its ring reader.
    /// `ts_offset` continues the MPEG-TS timestamps across a capture-rate restart
    /// so the ring stays one continuous stream. `ring` can be shared by several
    /// children over the life of the buffer.
    fn spawn_buffer_ffmpeg(
        cfg: &ClipSettings,
        ffmpeg: &Path,
        fps: u32,
        ts_offset: f64,
        log_path: &Path,
        ring: &Arc<Mutex<Ring>>,
        using_mic: bool,
        backend: CaptureBackend,
    ) -> Result<(Child, Receiver<()>, Option<std::thread::JoinHandle<()>>, Arc<Mutex<Option<Instant>>>), String> {
        let log = std::fs::File::create(log_path).map_err(|e| format!("{e}"))?;
        let log2 = log.try_clone().map_err(|e| format!("{e}"))?;
        let mut args = capture_encode_args(cfg, fps, backend);
        if ts_offset > 0.0 {
            args.extend(["-output_ts_offset".into(), format!("{ts_offset:.3}")]);
        }
        args.extend(["-f".into(), "mpegts".into(), "pipe:1".into()]);
        let mut child = crate::win_proc::hidden(Command::new(ffmpeg))
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let stdout = child.stdout.take().ok_or("ffmpeg has no stdout pipe")?;
        let ring2 = Arc::clone(ring);
        let first_frame_at: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let first2 = Arc::clone(&first_frame_at);
        let (tx, rx) = mpsc::channel::<()>();
        let handle = std::thread::Builder::new()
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
                                if let Ok(mut ff) = first2.lock() {
                                    if ff.is_none() {
                                        *ff = Some(Instant::now());
                                    }
                                }
                                if let Ok(mut r) = ring2.lock() {
                                    // Trim first so the pre-sized ring never reallocates.
                                    let len = r.data.len();
                                    if len + n > r.cap {
                                        let drop_n = len + n - r.cap;
                                        r.data.drain(..drop_n);
                                    }
                                    r.data.extend(&buf[..n]);
                                    r.total += n as u64;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    let _ = tx.send(());
                    drop(log2);
                });
            })
            .ok();
        let _ = using_mic;
        Ok((child, rx, handle, first_frame_at))
    }

    /// Start the replay-buffer ffmpeg and its RAM ring reader. Capture starts at
    /// IDLE_FPS; the monitor switches it to FULL_FPS when the screen changes.
    pub fn start_buffer(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path) -> Result<(), String> {
        if self.buffer.is_some() {
            return Ok(());
        }
        // Game sound: open WASAPI loopback on the default playback endpoint once.
        if self.loopback.is_none() {
            self.loopback = crate::loopback::Loopback::start();
            if self.loopback.is_none() {
                self.last_loopback_error = Some(if cfg!(windows) {
                    "WASAPI loopback could not open the default playback endpoint; clips will have no game sound.".into()
                } else {
                    "PulseAudio/PipeWire loopback could not open the default playback monitor; clips will have no game sound.".into()
                });
            }
        }
        let tmp = data_dir.join("clip-tmp");
        std::fs::create_dir_all(&tmp).map_err(|e| format!("{e}"))?;
        let log_path = tmp.join("buffer.log");
        // Round 22: pre-size the ring to its cap (bitrate x seconds) so it never
        // grows or doubles; total app memory stays near the caps that are set.
        let cap = ring_cap_bytes(cfg);
        let ring = Arc::new(Mutex::new(Ring { data: VecDeque::with_capacity(cap), cap, total: 0 }));
        let backend = pick_capture(cfg);
        let switch_at = Instant::now();
        let (child, rx, reader, first_frame_at) = Self::spawn_buffer_ffmpeg(cfg, ffmpeg, IDLE_FPS, 0.0, &log_path, &ring, cfg.mic_enabled && cfg.mic_volume > 0, backend)?;
        let cpu = CpuTracker::new(child.id());
        self.buffer = Some(BufferJob {
            child,
            ring,
            started: Instant::now(),
            job_started: Instant::now(),
            ts_offset: 0.0,
            motion: false,
            idle_mark: switch_at,
            backend,
            switch_at,
            first_frame_at,
            announced: true,
            reader,
            rx,
            cpu,
            log_path,
            using_mic: cfg.mic_enabled && cfg.mic_volume > 0,
        });
        self.monitor = Some(ClipMonitor::start());
        self.buffer_failed = None;
        self.push(NoticeKind::Log, format!("Replay buffer: capture backend {}; adaptive {} fps idle / {} fps motion.", backend.label(), IDLE_FPS, FULL_FPS));
        Ok(())
    }

    /// Switch the capture rate between idle and full rate when the screen-change
    /// watcher says so. Called from the UI tick while the buffer runs.
    fn poll_capture_rate(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path) {
        let Some(b) = self.buffer.as_ref() else { return };
        let Some(mon) = self.monitor.as_ref() else { return };
        let now = Instant::now();
        let last = mon.last_change();
        let want_motion = match b.motion {
            // Idle: go to full rate on any screen change recorded since idle
            // began, or a recent one (so a short change seen during a UI stall
            // still wakes it on the next tick).
            false => last.map(|t| t > b.idle_mark || now.duration_since(t) <= Duration::from_millis(300)).unwrap_or(false),
            // Full rate: stay there until the screen has been still for IDLE_AFTER_MS.
            true => last.map(|t| now.duration_since(t) < Duration::from_millis(IDLE_AFTER_MS)).unwrap_or(false),
        };
        if want_motion == b.motion {
            return;
        }
        self.restart_buffer_rate(cfg, data_dir, ffmpeg, want_motion);
    }

    /// Stop the current capture process and start the other rate on the same
    /// RAM ring, with continuous MPEG-TS timestamps.
    fn restart_buffer_rate(&mut self, cfg: &ClipSettings, data_dir: &Path, ffmpeg: &Path, to_motion: bool) {
        let Some(mut old) = self.buffer.take() else { return };
        let elapsed = old.job_started.elapsed().as_secs_f64();
        // 20 ms safety so the new segment never overlaps the old one.
        let new_offset = old.ts_offset + elapsed + 0.02;
        let _ = old.child.kill();
        let _ = old.child.wait();
        if let Some(h) = old.reader.take() {
            let _ = h.join();
        }
        let fps = if to_motion { FULL_FPS } else { IDLE_FPS };
        let switch_at = Instant::now();
        let idle_mark = if to_motion { old.idle_mark } else { switch_at };
        match Self::spawn_buffer_ffmpeg(cfg, ffmpeg, fps, new_offset, &old.log_path, &old.ring, old.using_mic, old.backend) {
            Ok((child, rx, reader, first_frame_at)) => {
                let cpu = CpuTracker::new(child.id());
                self.buffer = Some(BufferJob {
                    child,
                    ring: old.ring,
                    started: old.started,
                    job_started: Instant::now(),
                    ts_offset: new_offset,
                    motion: to_motion,
                    idle_mark,
                    backend: old.backend,
                    switch_at,
                    first_frame_at,
                    announced: !to_motion,
                    reader,
                    rx,
                    cpu,
                    log_path: old.log_path,
                    using_mic: old.using_mic,
                });
                if to_motion {
                    self.push(NoticeKind::Log, format!("Replay buffer: screen motion detected - capture switched to {fps} fps full rate."));
                } else {
                    self.push(NoticeKind::Log, format!("Replay buffer: screen idle for {:.1} s - capture dropped to {fps} fps (idle rate).", IDLE_AFTER_MS as f32 / 1000.0));
                }
            }
            Err(e) => {
                self.monitor = None;
                self.buffer_failed = Some(e.clone());
                self.buffer_armed_reason = format!("Capture rate switch failed: {e}");
                self.push(NoticeKind::Error, format!("Replay buffer stopped: could not switch capture rate: {e}"));
                let _ = data_dir;
            }
        }
    }

    pub fn stop_buffer(&mut self) {
        if let Some(mut b) = self.buffer.take() {
            let _ = b.child.kill();
            let _ = b.child.wait();
            if let Some(h) = b.reader.take() {
                let _ = h.join();
            }
            self.buffer_cpu = CpuSample::default();
        }
        self.monitor = None;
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
        let backend = pick_capture(cfg);
        let mut args = self.buffer_output_args(cfg, FULL_FPS, backend);
        args.push(ts_path.to_string_lossy().to_string());
        let child = crate::win_proc::hidden(Command::new(ffmpeg))
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let cpu = CpuTracker::new(child.id());
        self.record = Some(RecordJob { child, ts_path, started: Instant::now(), cpu, log_path, backend });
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
        let mut cmd = crate::win_proc::hidden(Command::new(ffmpeg));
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
        // A GUI app may have no usable standard handles; give the remux process null handles
        // so CreateProcess never fails with "request is not supported".
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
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
        println!("FATAL: FFmpeg ({FFMPEG_FILE}) not found; put it on PATH or in the data folder ffmpeg folder.");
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
    println!("capture backend probed: {}; adaptive {} fps idle / {} fps motion", pick_capture(&cfg).label(), IDLE_FPS, FULL_FPS);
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
        // A bare key or junk text must not parse, so it can never fire or look active.
        assert!(parse_hotkey("C").is_none());
        assert!(parse_hotkey("Ctrl+Alt+K").is_some());
        assert!(parse_hotkey("Ctrl+Alt+F5").is_none());
        assert!(parse_hotkey("Ctrl+Alt+KK").is_none());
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

    #[cfg(windows)]
    #[test]
    fn capture_args_use_dxgi_gpu_chain_and_follow_the_rate() {
        let mut cfg = ClipSettings::default();
        cfg.encoder = "amf".into();
        // DXGI + GPU scale/convert (the real desktop capture path).
        let idle = capture_encode_args(&cfg, IDLE_FPS, CaptureBackend::Dxgi);
        let full = capture_encode_args(&cfg, FULL_FPS, CaptureBackend::Dxgi);
        for a in [&idle, &full] {
            assert!(a.iter().any(|x| x == "d3d11va=dx"));
            assert!(a.iter().any(|x| x == "-filter_complex"));
            assert!(a.iter().any(|x| x.contains("ddagrab=output_idx=0")));
            assert!(a.iter().any(|x| x.contains("vpp_amf=w=1920:h=1080:format=nv12")));
            assert!(!a.iter().any(|x| x == "gdigrab"));
            assert!(a.iter().any(|x| x == "h264_amf"));
            let f = a.iter().find(|x| x.contains("ddagrab=output_idx=0")).unwrap();
            assert!(!f.contains("hwdownload"), "GPU chain must not download frames: {f}");
        }
        // CPU encoder (x264 fallback) on the DXGI path: frames must be
        // downloaded before the CPU scale filter, or ffmpeg cannot link the chain.
        cfg.encoder = "x264".into();
        let x = capture_encode_args(&cfg, FULL_FPS, CaptureBackend::Dxgi);
        let f = x.iter().find(|s| s.contains("ddagrab=output_idx=0")).unwrap();
        assert!(f.contains("ddagrab=output_idx=0:framerate=60:dup_frames=1,hwdownload,format=bgra,scale=1920:1080:flags=fast_bilinear"), "{f}");
        assert!(x.iter().any(|s| s == "libx264"));
        assert!(!f.contains("vpp_amf"));
        // The probe runs the same DXGI chain the buffer will use (30 fps probe
        // rate, two frames to null, no audio input).
        let probe = probe_capture_args(&cfg);
        let mut pcfg = cfg.clone();
        pcfg.mic_enabled = false;
        let expect = capture_encode_args(&pcfg, 30, CaptureBackend::Dxgi);
        assert_eq!(&probe[..expect.len()], &expect[..]);
        assert_eq!(&probe[expect.len()..], &["-frames:v", "2", "-f", "null", "-"]);
        cfg.encoder = "amf".into();
        cfg.mic_enabled = true;
        cfg.mic_volume = 80;
        let probe = probe_capture_args(&cfg);
        assert!(!probe.iter().any(|s| s == "dshow"), "probe must not open the microphone");
        assert!(probe.iter().any(|s| s.contains("vpp_amf=w=1920:h=1080:format=nv12")));
        cfg.mic_enabled = false;
        cfg.mic_volume = 100;
        assert!(idle.iter().any(|x| x.contains("ddagrab=output_idx=0:framerate=2:")));
        assert!(full.iter().any(|x| x.contains("ddagrab=output_idx=0:framerate=60:")));
        let gi = idle.iter().position(|x| x == "-g").unwrap();
        assert_eq!(idle[gi + 1], "4");
        let gf = full.iter().position(|x| x == "-g").unwrap();
        assert_eq!(full[gf + 1], "60");
        // GDI fallback (only when DXGI delivers no frames: locked session).
        let gdi = capture_encode_args(&cfg, FULL_FPS, CaptureBackend::Gdi);
        assert!(gdi.iter().any(|x| x == "gdigrab"));
        assert!(gdi.iter().any(|x| x == "scale=1920:1080:flags=fast_bilinear"));
        assert!(!gdi.iter().any(|x| x.contains("ddagrab")));
    }

    #[test]
    fn thumbnail_change_needs_several_changed_pixels_across_the_screen() {
        let base = vec![40u8; 48 * 27 * 4];
        let mut one = base.clone();
        one[0] = 200; // single pixel change (like a blinking caret): not motion
        assert!(!thumb_changed(&base, &one));
        // Eight changed pixels all inside the left third (a CPU counter tile): idle.
        let mut tile = base.clone();
        for k in 0..8 {
            tile[k * 4] = 200;
        }
        assert!(!thumb_changed(&base, &tile));
        // Changed pixels in two thirds of the width: motion.
        let mut two = base.clone();
        for k in 0..3 {
            two[k * 4] = 200;
            two[(20 + k) * 4] = 200;
        }
        assert!(thumb_changed(&base, &two));
        let mut small = base.clone();
        for k in 0..16 {
            small[k * 4] = 50; // change of 10 per channel: below the level
        }
        assert!(!thumb_changed(&base, &small));
    }

    #[test]
    fn ring_presized_never_exceeds_its_cap() {
        let mut cfg = ClipSettings::default();
        cfg.bitrate_mbps = 20;
        cfg.seconds = 30;
        let cap = ring_cap_bytes(&cfg);
        let mut ring = Ring { data: VecDeque::with_capacity(cap), cap, total: 0 };
        assert_eq!(ring.data.capacity(), cap);
        let chunk = vec![7u8; 128 * 1024];
        for _ in 0..900 {
            let n = chunk.len();
            let len = ring.data.len();
            if len + n > ring.cap {
                let drop_n = len + n - ring.cap;
                ring.data.drain(..drop_n);
            }
            ring.data.extend(&chunk[..n]);
            assert!(ring.data.len() <= ring.cap);
        }
        // The pre-sized buffer was reused: capacity still equals the cap.
        assert_eq!(ring.data.capacity(), cap);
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
