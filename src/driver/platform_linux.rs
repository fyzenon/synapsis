//! Linux platform layer: hidraw HID transport, evdev input, uinput macro output, /proc
//! process list, X11 fullscreen detection and the read-only device watcher.
//!
//! The shipping transport opens `/dev/hidraw*` nodes that belong to the same HID collections
//! the Windows build uses:
//! - Razer Kraken V4 wired (0x1532:0x056B) and dongle (0x1532:0x056C): 90-byte HID feature
//!   reports (HIDIOCSFEATURE then HIDIOCGFEATURE) on the vendor collection 0xFF14/0x0001 and
//!   64-byte report-0x02 output/input frames on the same collection.
//! - Logitech G502 HERO (0x046D:0xC08B): 20-byte HID++ 2.0 long reports (report ID 0x11) on
//!   the vendor collection, one hidraw node for every HID path the kernel exposes.
//! - RedDragon K582RGB V2 (0x320F:0x5000): 64-byte EVision reports (report ID 0x04) on the
//!   vendor collection usage page 0xFF1C.
//!
//! Permissions: /dev/hidraw* and /dev/input/event* belong to root by default. The udev rules
//! in `packaging/udev/99-synapsis.rules` give the local seat user access; without them the
//! functions below return a plain permission message with that instruction.
//!
//! Test hook (not a feature): when `SYNAPSIS_HID_TEST_SOCKET` names a Unix socket, every HID
//! call is sent to that socket instead of the kernel. The tests use it to run a fake device
//! without USB passthrough. When the variable is unset, only /dev/hidraw* is used.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::fd::RawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant as StdInstant};

use serde::{Deserialize, Serialize};

use crate::driver::raw_input::{RawEvent, Sink};

/// Linux input event codes (linux/input-event-codes.h). Defined here so the Linux layer does
/// not depend on which input constants the libc crate re-exports.
#[allow(dead_code)]
mod kc {
    pub const EV_SYN: u32 = 0x00;
    pub const EV_KEY: u32 = 0x01;
    pub const EV_REL: u32 = 0x02;
    pub const SYN_REPORT: u32 = 0x00;
    pub const REL_X: u32 = 0x00;
    pub const REL_Y: u32 = 0x01;
    pub const REL_WHEEL: u32 = 0x08;
    pub const KEY_ESC: u32 = 1;
    pub const KEY_1: u32 = 2;
    pub const KEY_2: u32 = 3;
    pub const KEY_3: u32 = 4;
    pub const KEY_4: u32 = 5;
    pub const KEY_5: u32 = 6;
    pub const KEY_6: u32 = 7;
    pub const KEY_7: u32 = 8;
    pub const KEY_8: u32 = 9;
    pub const KEY_9: u32 = 10;
    pub const KEY_0: u32 = 11;
    pub const KEY_MINUS: u32 = 12;
    pub const KEY_EQUAL: u32 = 13;
    pub const KEY_BACKSPACE: u32 = 14;
    pub const KEY_TAB: u32 = 15;
    pub const KEY_Q: u32 = 16;
    pub const KEY_W: u32 = 17;
    pub const KEY_E: u32 = 18;
    pub const KEY_R: u32 = 19;
    pub const KEY_T: u32 = 20;
    pub const KEY_Y: u32 = 21;
    pub const KEY_U: u32 = 22;
    pub const KEY_I: u32 = 23;
    pub const KEY_O: u32 = 24;
    pub const KEY_P: u32 = 25;
    pub const KEY_LEFTBRACE: u32 = 26;
    pub const KEY_RIGHTBRACE: u32 = 27;
    pub const KEY_ENTER: u32 = 28;
    pub const KEY_LEFTCTRL: u32 = 29;
    pub const KEY_A: u32 = 30;
    pub const KEY_S: u32 = 31;
    pub const KEY_D: u32 = 32;
    pub const KEY_F: u32 = 33;
    pub const KEY_G: u32 = 34;
    pub const KEY_H: u32 = 35;
    pub const KEY_J: u32 = 36;
    pub const KEY_K: u32 = 37;
    pub const KEY_L: u32 = 38;
    pub const KEY_SEMICOLON: u32 = 39;
    pub const KEY_APOSTROPHE: u32 = 40;
    pub const KEY_GRAVE: u32 = 41;
    pub const KEY_LEFTSHIFT: u32 = 42;
    pub const KEY_BACKSLASH: u32 = 43;
    pub const KEY_Z: u32 = 44;
    pub const KEY_X: u32 = 45;
    pub const KEY_C: u32 = 46;
    pub const KEY_V: u32 = 47;
    pub const KEY_B: u32 = 48;
    pub const KEY_N: u32 = 49;
    pub const KEY_M: u32 = 50;
    pub const KEY_COMMA: u32 = 51;
    pub const KEY_DOT: u32 = 52;
    pub const KEY_SLASH: u32 = 53;
    pub const KEY_RIGHTSHIFT: u32 = 54;
    pub const KEY_KPASTERISK: u32 = 55;
    pub const KEY_LEFTALT: u32 = 56;
    pub const KEY_SPACE: u32 = 57;
    pub const KEY_CAPSLOCK: u32 = 58;
    pub const KEY_F1: u32 = 59;
    pub const KEY_F2: u32 = 60;
    pub const KEY_F3: u32 = 61;
    pub const KEY_F4: u32 = 62;
    pub const KEY_F5: u32 = 63;
    pub const KEY_F6: u32 = 64;
    pub const KEY_F7: u32 = 65;
    pub const KEY_F8: u32 = 66;
    pub const KEY_F9: u32 = 67;
    pub const KEY_F10: u32 = 68;
    pub const KEY_NUMLOCK: u32 = 69;
    pub const KEY_SCROLLLOCK: u32 = 70;
    pub const KEY_KP7: u32 = 71;
    pub const KEY_KP8: u32 = 72;
    pub const KEY_KP9: u32 = 73;
    pub const KEY_KPMINUS: u32 = 74;
    pub const KEY_KP4: u32 = 75;
    pub const KEY_KP5: u32 = 76;
    pub const KEY_KP6: u32 = 77;
    pub const KEY_KPPLUS: u32 = 78;
    pub const KEY_KP1: u32 = 79;
    pub const KEY_KP2: u32 = 80;
    pub const KEY_KP3: u32 = 81;
    pub const KEY_KP0: u32 = 82;
    pub const KEY_KPDOT: u32 = 83;
    pub const KEY_102ND: u32 = 86;
    pub const KEY_F11: u32 = 87;
    pub const KEY_F12: u32 = 88;
    pub const KEY_KPENTER: u32 = 96;
    pub const KEY_RIGHTCTRL: u32 = 97;
    pub const KEY_KPSLASH: u32 = 98;
    pub const KEY_SYSRQ: u32 = 99;
    pub const KEY_RIGHTALT: u32 = 100;
    pub const KEY_HOME: u32 = 102;
    pub const KEY_UP: u32 = 103;
    pub const KEY_PAGEUP: u32 = 104;
    pub const KEY_LEFT: u32 = 105;
    pub const KEY_RIGHT: u32 = 106;
    pub const KEY_END: u32 = 107;
    pub const KEY_DOWN: u32 = 108;
    pub const KEY_PAGEDOWN: u32 = 109;
    pub const KEY_INSERT: u32 = 110;
    pub const KEY_DELETE: u32 = 111;
    pub const KEY_PAUSE: u32 = 119;
    pub const KEY_LEFTMETA: u32 = 125;
    pub const KEY_RIGHTMETA: u32 = 126;
    pub const KEY_COMPOSE: u32 = 127;
    pub const BTN_LEFT: u32 = 0x110;
    pub const BTN_RIGHT: u32 = 0x111;
    pub const BTN_MIDDLE: u32 = 0x112;
    pub const BTN_SIDE: u32 = 0x113;
    pub const BTN_EXTRA: u32 = 0x114;
}
use kc::*;

pub const RAZER_VENDOR_ID: u16 = 0x1532;
pub const LIVE_TRANSPORT_SUPPORTED: bool = true;

const REDDRAGON_VENDOR_IDS: &[u16] = &[0x04D9, 0x0C45, 0x258A, 0x25A7, 0x320F, 0x3554];
const UDEV_HINT: &str = "Install the Synapsis udev rules (packaging/udev/99-synapsis.rules in the source tree, or usr/share/synapsis/99-synapsis.rules inside the AppImage folder; https://github.com/fyzenon/synapsis), add your user to the input group, then replug the device or log in again.";

// ---------------------------------------------------------------------------
// Public data types (same shape as the Windows platform layer)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HidInterface {
    pub device_path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub version: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HidCaps {
    pub usage_page: u16,
    pub usage: u16,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
    pub buttons: u16,
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub name: String,
    pub pid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RazerAppProcess {
    pub label: &'static str,
    pub name: String,
    pub pid: u32,
    pub exe: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromaSdkApp {
    pub name: String,
    pub pid: u32,
    pub exe: String,
}

const RAZER_APP_NAMES: &[(&str, &str)] = &[
    ("razerappengine.exe", "Razer Synapse"),
    ("razer synapse.exe", "Razer Synapse"),
    ("razersynapse.exe", "Razer Synapse"),
    ("razer synapse 3.exe", "Razer Synapse"),
    ("synapse.exe", "Razer Synapse"),
    ("razer central.exe", "Razer Synapse"),
    ("razerchroma.exe", "Razer Chroma"),
    ("razorchroma.exe", "Razer Chroma"),
    ("razer chroma.exe", "Razer Chroma"),
    ("chroma.exe", "Razer Chroma"),
    ("razerchromastudio.exe", "Razer Chroma"),
    ("razercortex.exe", "Razer Cortex"),
    ("cortexlauncher.exe", "Razer Cortex"),
    ("razercortex.shell.exe", "Razer Cortex"),
    ("razercortexboosthelper.exe", "Razer Cortex"),
    ("razergamebooster.exe", "Razer Cortex"),
];

// ---------------------------------------------------------------------------
// Small libc helpers
// ---------------------------------------------------------------------------

struct Fd(RawFd);

impl Drop for Fd {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}

fn last_err() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO)
}

fn err_text(err: i32) -> String {
    std::io::Error::from_raw_os_error(err).to_string()
}

fn c_path(path: &str) -> Vec<u8> {
    let mut v = path.as_bytes().to_vec();
    v.push(0);
    v
}

fn open_fd(path: &str, flags: i32) -> Result<Fd, i32> {
    let c = c_path(path);
    let fd = unsafe { libc::open(c.as_ptr() as *const libc::c_char, flags) };
    if fd < 0 {
        Err(last_err())
    } else {
        Ok(Fd(fd))
    }
}

fn open_error(path: &str, err: i32) -> String {
    if err == libc::EACCES || err == libc::EPERM {
        format!("Permission denied for {path}. {UDEV_HINT} ({}).", err_text(err))
    } else {
        format!("Could not open HID interface {path} ({}).", err_text(err))
    }
}

fn wait_fd(fd: RawFd, events: i16, timeout_ms: i32) -> Result<bool, i32> {
    let mut p = libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    let r = unsafe { libc::poll(&mut p, 1, timeout_ms) };
    if r < 0 {
        let e = last_err();
        if e == libc::EINTR {
            return Ok(false);
        }
        return Err(e);
    }
    Ok(r > 0 && (p.revents & (events | libc::POLLERR | libc::POLLHUP)) != 0)
}

fn write_timeout(fd: RawFd, data: &[u8], timeout_ms: i32) -> Result<(), String> {
    let mut off = 0usize;
    let start = StdInstant::now();
    while off < data.len() {
        let ready = wait_fd(fd, libc::POLLOUT, timeout_ms).map_err(|e| format!("HID write poll failed ({}).", err_text(e)))?;
        if !ready {
            if start.elapsed() >= Duration::from_millis(timeout_ms as u64) {
                return Err("Timed out writing the HID output report.".into());
            }
            continue;
        }
        let n = unsafe { libc::write(fd, data[off..].as_ptr() as *const libc::c_void, data.len() - off) };
        if n < 0 {
            let e = last_err();
            if e == libc::EAGAIN || e == libc::EINTR {
                if start.elapsed() >= Duration::from_millis(timeout_ms as u64) {
                    return Err("Timed out writing the HID output report.".into());
                }
                continue;
            }
            return Err(format!("HID write failed ({}).", err_text(e)));
        }
        if n == 0 {
            return Err("HID write failed (no bytes written).".into());
        }
        off += n as usize;
    }
    Ok(())
}

/// Wait up to `timeout_ms` for one HID input report. `Ok(None)` means no report arrived.
fn read_timeout(fd: RawFd, buf: &mut [u8], timeout_ms: i32) -> Result<Option<usize>, String> {
    let ready = wait_fd(fd, libc::POLLIN, timeout_ms).map_err(|e| format!("HID read poll failed ({}).", err_text(e)))?;
    if !ready {
        return Ok(None);
    }
    let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
    if n < 0 {
        let e = last_err();
        if e == libc::EAGAIN || e == libc::EINTR {
            return Ok(None);
        }
        return Err(format!("HID read failed ({}).", err_text(e)));
    }
    Ok(Some(n as usize))
}

// HIDIOC ioctl numbers (linux/hidraw.h).
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> libc::c_ulong {
    (((dir as u64) << 30) | (((size as u64) & 0x3FFF) << 16) | ((ty as u64) << 8) | nr as u64) as libc::c_ulong
}

fn hidiocgrawinfo() -> libc::c_ulong {
    ioc(IOC_READ, b'H', 0x03, 8)
}
fn hidiocgraw_name(len: usize) -> libc::c_ulong {
    ioc(IOC_READ, b'H', 0x04, len)
}
fn hidiocgrdescsize() -> libc::c_ulong {
    ioc(IOC_READ, b'H', 0x01, 4)
}
fn hidiocgrdesc() -> libc::c_ulong {
    ioc(IOC_READ, b'H', 0x02, 4100)
}
fn hidiocsfeature(len: usize) -> libc::c_ulong {
    ioc(IOC_READ | IOC_WRITE, b'H', 0x06, len)
}
fn hidiocgfeature(len: usize) -> libc::c_ulong {
    ioc(IOC_READ | IOC_WRITE, b'H', 0x07, len)
}
fn eviocgbit(ev: u8, len: usize) -> libc::c_ulong {
    ioc(IOC_READ, b'E', 0x20 + ev, len)
}

#[repr(C)]
struct HidrawDevinfo {
    bustype: u32,
    vendor: i16,
    product: i16,
}

// ---------------------------------------------------------------------------
// Fake HID test hook (env SYNAPSIS_HID_TEST_SOCKET, never a user feature)
// ---------------------------------------------------------------------------

fn fake_socket_path() -> Option<String> {
    std::env::var("SYNAPSIS_HID_TEST_SOCKET").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Send one request to the test socket: `op:u8, path_len:u16, payload_len:u32, path, payload`.
/// Reply: `status:u8, len:u32, body`. Returns None when the test hook is not set.
fn fake_io(op: u8, path: &str, payload: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let sock = fake_socket_path()?;
    Some((|| {
        let mut s = UnixStream::connect(&sock).map_err(|e| format!("HID test socket {sock} could not be reached: {e}"))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
        let mut req = Vec::with_capacity(7 + path.len() + payload.len());
        req.push(op);
        req.extend_from_slice(&(path.len() as u16).to_le_bytes());
        req.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        req.extend_from_slice(path.as_bytes());
        req.extend_from_slice(payload);
        s.write_all(&req).map_err(|e| format!("HID test socket write failed: {e}"))?;
        let mut head = [0u8; 5];
        s.read_exact(&mut head).map_err(|e| format!("HID test socket read failed: {e}"))?;
        let status = head[0];
        let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        let mut body = vec![0u8; len.min(16 * 1024 * 1024)];
        if !body.is_empty() {
            s.read_exact(&mut body).map_err(|e| format!("HID test socket read failed: {e}"))?;
        }
        if status == 0 {
            Ok(body)
        } else {
            Err(String::from_utf8_lossy(&body).into_owned())
        }
    })())
}

fn fake_json<T: serde::de::DeserializeOwned>(bytes: Vec<u8>, what: &str) -> Result<T, String> {
    serde_json::from_slice(&bytes).map_err(|e| format!("HID test socket returned invalid {what} JSON: {e}"))
}

// ---------------------------------------------------------------------------
// sysfs helpers and HID report descriptor parsing
// ---------------------------------------------------------------------------

fn vendor_name(vid: u16) -> String {
    match vid {
        0x1532 | 0x068E => "Razer".into(),
        0x046D => "Logitech".into(),
        v if REDDRAGON_VENDOR_IDS.contains(&v) => "RedDragon".into(),
        _ => String::new(),
    }
}

fn uevent_value(uevent: &str, key: &str) -> Option<String> {
    for line in uevent.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            if let Some(v) = rest.strip_prefix('=') {
                let t = v.trim().to_string();
                if !t.is_empty() {
                    return Some(t);
                }
            }
        }
    }
    None
}

fn parse_hid_id(uevent: &str) -> (u16, u16) {
    let Some(id) = uevent_value(uevent, "HID_ID") else { return (0, 0) };
    let parts: Vec<&str> = id.split(':').collect();
    if parts.len() != 3 {
        return (0, 0);
    }
    let vid = u16::from_str_radix(parts[1], 16).unwrap_or(0);
    let pid = u16::from_str_radix(parts[2], 16).unwrap_or(0);
    (vid, pid)
}

fn hidraw_name(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or("").trim();
    if name.starts_with("hidraw") {
        Some(name.to_string())
    } else {
        None
    }
}

fn hidraw_sysfs(path: &str) -> Option<String> {
    let name = hidraw_name(path)?;
    std::fs::read_to_string(format!("/sys/class/hidraw/{name}/device/uevent")).ok()
}

fn hidraw_ids(path: &str) -> Option<(u16, u16)> {
    if let Some(ue) = hidraw_sysfs(path) {
        let (vid, pid) = parse_hid_id(&ue);
        if vid != 0 || pid != 0 {
            return Some((vid, pid));
        }
    }
    let fd = open_fd(path, libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC).ok()?;
    let mut info = HidrawDevinfo { bustype: 0, vendor: 0, product: 0 };
    let r = unsafe { libc::ioctl(fd.0, hidiocgrawinfo(), &mut info) };
    if r < 0 {
        return None;
    }
    Some((info.vendor as u16, info.product as u16))
}

fn bit_set(bits: &[u8], n: usize) -> bool {
    bits.get(n / 8).map(|b| (b >> (n % 8)) & 1 != 0).unwrap_or(false)
}

fn report_len(bits: &HashMap<u8, u32>) -> u16 {
    let mut max = 0u32;
    for (id, b) in bits {
        if *b == 0 {
            continue;
        }
        let extra = if *id != 0 { 1 } else { 0 };
        let bytes = (*b + 7) / 8 + extra;
        max = max.max(bytes);
    }
    max.min(u16::MAX as u32) as u16
}

/// Parse one HID report descriptor into the top-level application collection usage and the
/// report byte lengths. Mirrors the values Windows HIDP_CAPS returns for the same collection:
/// input/output/feature length is the largest report of that type (plus one report ID byte
/// for numbered reports).
pub fn parse_report_descriptor(data: &[u8]) -> HidCaps {
    let mut usage_page: u32 = 0;
    let mut report_size: u32 = 0;
    let mut report_count: u32 = 0;
    let mut report_id: u8 = 0;
    let mut usages: Vec<(u16, u16)> = Vec::new();
    let mut usage_min: Option<(u16, u16)> = None;
    let mut usage_max: Option<(u16, u16)> = None;
    let mut app_page: u16 = 0;
    let mut app_usage: u16 = 0;
    let mut have_app = false;
    let mut depth: u32 = 0;
    let mut input_bits: HashMap<u8, u32> = HashMap::new();
    let mut output_bits: HashMap<u8, u32> = HashMap::new();
    let mut feature_bits: HashMap<u8, u32> = HashMap::new();
    let mut buttons: u16 = 0;

    let mut i = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if b == 0xFE {
            if i + 2 > data.len() {
                break;
            }
            let dsize = data[i] as usize;
            i += 2 + dsize;
            continue;
        }
        let dsize = match b & 0x03 {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 4,
        };
        if i + dsize > data.len() {
            break;
        }
        let mut val: u32 = 0;
        for k in 0..dsize {
            val |= (data[i + k] as u32) << (8 * k);
        }
        i += dsize;
        let typ = (b >> 2) & 0x03;
        let tag = (b >> 4) & 0x0F;
        match typ {
            1 => match tag {
                0x0 => usage_page = val,
                0x7 => report_size = val,
                0x8 => report_id = val as u8,
                0x9 => report_count = val,
                _ => {}
            },
            2 => match tag {
                0x0 => {
                    if dsize == 4 {
                        usages.push(((val >> 16) as u16, (val & 0xFFFF) as u16));
                    } else {
                        usages.push((usage_page as u16, val as u16));
                    }
                }
                0x1 => usage_min = Some((usage_page as u16, val as u16)),
                0x2 => usage_max = Some((usage_page as u16, val as u16)),
                _ => {}
            },
            0 => match tag {
                0xA => {
                    if depth == 0 && val == 0x01 && !have_app {
                        if let Some((p, u)) = usages.first().copied().or(usage_min) {
                            app_page = p;
                            app_usage = u;
                            have_app = true;
                        }
                    }
                    depth += 1;
                }
                0xC => depth = depth.saturating_sub(1),
                0x8 | 0x9 | 0xB => {
                    let bits = report_size.saturating_mul(report_count);
                    let map = if tag == 0x8 {
                        &mut input_bits
                    } else if tag == 0x9 {
                        &mut output_bits
                    } else {
                        &mut feature_bits
                    };
                    *map.entry(report_id).or_insert(0) += bits;
                    if tag == 0x8 {
                        let button_page = usages.iter().any(|(p, _)| *p == 0x09)
                            || usage_min.map(|(p, _)| p == 0x09).unwrap_or(false)
                            || usage_max.map(|(p, _)| p == 0x09).unwrap_or(false);
                        if button_page {
                            buttons = buttons.saturating_add(report_count.min(u16::MAX as u32) as u16);
                        }
                    }
                    usages.clear();
                    usage_min = None;
                    usage_max = None;
                }
                _ => {
                    usages.clear();
                    usage_min = None;
                    usage_max = None;
                }
            },
            _ => {}
        }
    }
    HidCaps {
        usage_page: app_page,
        usage: app_usage,
        input_report_len: report_len(&input_bits),
        output_report_len: report_len(&output_bits),
        feature_report_len: report_len(&feature_bits),
        buttons,
    }
}

#[repr(C)]
struct HidrawReportDescriptor {
    size: u32,
    value: [u8; 4096],
}

// ---------------------------------------------------------------------------
// Device enumeration
// ---------------------------------------------------------------------------

/// Enumerate HID interfaces from /sys/class/hidraw. Read-only; no report is read or written.
/// `usage_page`, `usage` and the report lengths stay zero here and are filled by `hid_caps`
/// (same two-step flow as the Windows build).
pub fn scan_hid_interfaces() -> Result<Vec<HidInterface>, String> {
    if let Some(res) = fake_io(1, "", &[]) {
        let mut list: Vec<HidInterface> = fake_json(res?, "HID interface")?;
        list.sort_by(|a, b| (a.vendor_id, a.product_id, &a.device_path).cmp(&(b.vendor_id, b.product_id, &b.device_path)));
        return Ok(list);
    }
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/sys/class/hidraw") else {
        return Ok(out);
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("hidraw") {
            continue;
        }
        let device_path = format!("/dev/{name}");
        let uevent = std::fs::read_to_string(e.path().join("device/uevent")).unwrap_or_default();
        let (vid, pid) = parse_hid_id(&uevent);
        if vid == 0 && pid == 0 {
            continue;
        }
        let product = uevent_value(&uevent, "HID_NAME").unwrap_or_default();
        let serial = uevent_value(&uevent, "HID_UNIQ").unwrap_or_default();
        out.push(HidInterface {
            device_path,
            vendor_id: vid,
            product_id: pid,
            version: 0,
            usage_page: 0,
            usage: 0,
            product,
            manufacturer: vendor_name(vid),
            serial,
            input_report_len: 0,
            output_report_len: 0,
            feature_report_len: 0,
        });
    }
    out.sort_by(|a, b| (a.vendor_id, a.product_id, &a.device_path).cmp(&(b.vendor_id, b.product_id, &b.device_path)));
    Ok(out)
}

/// Read the top-level usage and report lengths from the HID report descriptor.
pub fn hid_caps(device_path: &str) -> Option<HidCaps> {
    if let Some(res) = fake_io(10, device_path, &[]) {
        return res.ok().and_then(|b| fake_json::<HidCaps>(b, "HID caps").ok());
    }
    let fd = open_fd(device_path, libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC).ok()?;
    let mut size: u32 = 0;
    if unsafe { libc::ioctl(fd.0, hidiocgrdescsize(), &mut size) } < 0 || size == 0 || size as usize > 4096 {
        return None;
    }
    let mut desc = HidrawReportDescriptor { size, value: [0u8; 4096] };
    if unsafe { libc::ioctl(fd.0, hidiocgrdesc(), &mut desc) } < 0 {
        return None;
    }
    let n = (desc.size as usize).min(4096);
    let mut caps = parse_report_descriptor(&desc.value[..n]);
    if caps.usage_page == 0 {
        // Fall back to the sysfs HID_NAME being a keyboard or mouse only if the descriptor
        // did not name an application collection.
        caps = HidCaps::default();
    }
    Some(caps)
}

/// Product string from the HID descriptor (HIDIOCGRAWNAME), read-only.
pub fn hid_product_name(device_path: &str) -> Option<String> {
    if let Some(res) = fake_io(9, device_path, &[]) {
        return res.ok().and_then(|b| String::from_utf8(b).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(fd) = open_fd(device_path, libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC).ok() {
        let mut buf = [0u8; 256];
        if unsafe { libc::ioctl(fd.0, hidiocgraw_name(buf.len()), buf.as_mut_ptr()) } >= 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    let ue = hidraw_sysfs(device_path)?;
    uevent_value(&ue, "HID_NAME")
}

/// Plain note for the UI when hidraw devices exist but the user may not open them.
pub fn hid_access_note() -> Option<String> {
    if fake_socket_path().is_some() {
        return None;
    }
    let rd = std::fs::read_dir("/sys/class/hidraw").ok()?;
    let mut blocked: Vec<String> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("hidraw") {
            continue;
        }
        let uevent = std::fs::read_to_string(e.path().join("device/uevent")).unwrap_or_default();
        let (vid, _) = parse_hid_id(&uevent);
        if vendor_name(vid).is_empty() {
            continue;
        }
        let path = format!("/dev/{name}");
        let c = c_path(&path);
        if unsafe { libc::access(c.as_ptr() as *const libc::c_char, libc::R_OK | libc::W_OK) } != 0 {
            blocked.push(path);
        }
    }
    if blocked.is_empty() {
        None
    } else {
        Some(format!("HID access is denied for {}. {UDEV_HINT}", blocked.join(", ")))
    }
}

// ---------------------------------------------------------------------------
// HID transport
// ---------------------------------------------------------------------------

fn sysfs_vendor_for(path: &str) -> Option<u16> {
    hidraw_ids(path).map(|(v, _)| v)
}

fn open_verified_rw(device_path: &str, allowed_vids: &[u16], label: &str) -> Result<Fd, String> {
    let vid = sysfs_vendor_for(device_path).ok_or_else(|| format!("Could not read the HID attributes of {device_path}."))?;
    if !allowed_vids.contains(&vid) {
        return Err(format!("Refusing to write to an unsupported {label} HID device (VID 0x{vid:04X})."));
    }
    open_fd(device_path, libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC).map_err(|e| open_error(device_path, e))
}

fn fixed<const N: usize>(bytes: Vec<u8>, what: &str) -> Result<[u8; N], String> {
    if bytes.len() != N {
        return Err(format!("{what} returned {} bytes (wanted {N}).", bytes.len()));
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// hidraw HIDIOCSFEATURE/HIDIOCGFEATURE buffer for the unnumbered Razer 90-byte feature
/// report: byte 0 is the report number (0) and the report data starts at byte 1. The kernel
/// wants len = report data length + 1 for HIDIOCSFEATURE and returns the report number in
/// byte 0 followed by the report data for HIDIOCGFEATURE (usbhid_get_raw_report).
fn razer_feature_buffer(feature_data_len: usize, report: &[u8; 90]) -> Result<Vec<u8>, String> {
    if feature_data_len < 90 {
        return Err(format!(
            "This HID collection has {feature_data_len}-byte feature reports; a 90-byte Razer report does not fit. Select the vendor collection."
        ));
    }
    let mut tx = vec![0u8; feature_data_len + 1];
    tx[1..91].copy_from_slice(report);
    Ok(tx)
}

/// hidraw write() buffer for the standard LED output report (unnumbered, report number 0):
/// byte 0 is the report number, the output report bytes follow.
fn hidraw_output_buffer(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 1);
    out.push(0);
    out.extend_from_slice(data);
    out
}

/// Razer 90-byte HID feature report exchange (report ID 0). Mirrors HidD_SetFeature then
/// HidD_GetFeature on Windows.
pub fn hid_exchange(device_path: &str, report: &[u8; 90]) -> Result<[u8; 90], String> {
    if let Some(res) = fake_io(2, device_path, report) {
        return fixed::<90>(res?, "Razer feature exchange");
    }
    let vid = sysfs_vendor_for(device_path).ok_or_else(|| "Could not read the HID attributes.".to_string())?;
    if vid != RAZER_VENDOR_ID && vid != 0x068E {
        return Err(format!("Refusing to write to non-Razer HID device (VID 0x{vid:04X})."));
    }
    let caps = hid_caps(device_path);
    let feature_len = caps.map(|c| c.feature_report_len).unwrap_or(0);
    if feature_len == 0 {
        return Err("This HID collection has no feature report channel. Select another interface.".into());
    }
    let tx = razer_feature_buffer(feature_len as usize, report)?;
    let len = tx.len();
    let fd = open_fd(device_path, libc::O_RDWR | libc::O_CLOEXEC).map_err(|e| open_error(device_path, e))?;
    if unsafe { libc::ioctl(fd.0, hidiocsfeature(len), tx.as_ptr()) } < 0 {
        let e = last_err();
        return Err(format!("HIDIOCSFEATURE failed ({}).", err_text(e)));
    }
    let mut rx = vec![0u8; len];
    if unsafe { libc::ioctl(fd.0, hidiocgfeature(len), rx.as_mut_ptr()) } < 0 {
        let e = last_err();
        return Err(format!("HIDIOCGFEATURE failed ({}).", err_text(e)));
    }
    let mut response = [0u8; 90];
    response.copy_from_slice(&rx[1..91]);
    Ok(response)
}

/// Logitech HID++ 2.0 long report (report ID 0x11) exchange on the vendor collection.
pub fn logitech_hidpp_exchange(device_path: &str, request: &[u8; 20]) -> Result<[u8; 20], String> {
    if let Some(res) = fake_io(3, device_path, request) {
        return fixed::<20>(res?, "Logitech HID++ exchange");
    }
    let fd = open_verified_rw(device_path, &[0x046D], "Logitech")?;
    write_timeout(fd.0, request, 400)?;
    for _ in 0..4 {
        let mut buf = [0u8; 20];
        match read_timeout(fd.0, &mut buf, 250)? {
            Some(n) if n == 20 && buf[0] == 0x11 => return Ok(buf),
            Some(_) => continue,
            None => return Err("No reply from the Logitech device (HID++ timeout).".into()),
        }
    }
    Err("The Logitech device did not send a HID++ long reply.".into())
}

/// RedDragon EVision 64-byte vendor report (report ID 0x04) exchange on usage page 0xFF1C.
pub fn reddragon_hid_exchange(device_path: &str, request: &[u8; 64]) -> Result<[u8; 64], String> {
    if let Some(res) = fake_io(4, device_path, request) {
        return fixed::<64>(res?, "RedDragon EVision exchange");
    }
    let caps = hid_caps(device_path).ok_or_else(|| "Could not read the HID caps of the RedDragon interface.".to_string())?;
    if caps.usage_page != 0xFF1C {
        return Err(format!(
            "Refusing to send an EVision report to usage page 0x{:04X} (expected 0xFF1C).",
            caps.usage_page
        ));
    }
    let fd = open_verified_rw(device_path, REDDRAGON_VENDOR_IDS, "RedDragon")?;
    write_timeout(fd.0, request, 500)?;
    for _ in 0..8 {
        let mut buf = [0u8; 64];
        match read_timeout(fd.0, &mut buf, 250)? {
            Some(n)
                if n == 64
                    && buf[0] == 0x04
                    && buf[3] == request[3]
                    && buf[5] == request[5]
                    && buf[6] == request[6] =>
            {
                return Ok(buf);
            }
            Some(_) => continue,
            None => return Err("No reply from the RedDragon keyboard (EVision timeout).".into()),
        }
    }
    Err("The RedDragon keyboard did not send a matching EVision reply.".into())
}

/// Write one standard HID output report to a device of an allowed vendor (RedDragon).
pub fn hid_send_output_report(device_path: &str, allowed_vids: &[u16], data: &[u8]) -> Result<(), String> {
    if let Some(res) = fake_io(5, device_path, data) {
        res?;
        return Ok(());
    }
    let fd = open_verified_rw(device_path, allowed_vids, "RedDragon")?;
    let buf = hidraw_output_buffer(data);
    write_timeout(fd.0, &buf, 400)
}

/// One open Kraken V4 vendor-collection handle. It stays open for the whole lighting
/// session, like the Windows build: closing a handle per report makes the wired headset drop
/// host lighting control.
pub struct KrakenSession {
    fd: Option<Fd>,
    device_path: String,
}

impl KrakenSession {
    pub fn device_path(&self) -> &str {
        &self.device_path
    }

    /// Write one 64-byte report-0x02 frame without waiting for a reply.
    pub fn send(&self, frame: &[u8; 64]) -> Result<(), String> {
        if let Some(res) = fake_io(6, &self.device_path, frame) {
            res?;
            return Ok(());
        }
        let fd = self.fd.as_ref().ok_or_else(|| "The HID session is not open.".to_string())?;
        write_timeout(fd.0, frame, 500)
    }

    /// Read and drop queued input reports without blocking. Returns the number drained.
    pub fn drain_input(&self) -> usize {
        if fake_socket_path().is_some() {
            return 0;
        }
        let Some(fd) = self.fd.as_ref() else { return 0 };
        let mut drained = 0usize;
        for _ in 0..32 {
            let mut buf = [0u8; 64];
            let n = unsafe { libc::read(fd.0, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n == 64 {
                drained += 1;
            } else {
                break;
            }
        }
        drained
    }

    /// Send one 64-byte report-0x02 frame and wait for the matching reply. A reply matches on
    /// report id, sequence, wireless flag, command echo, response id and checksum; the status
    /// byte is returned to the caller so a rejected command is named by its status.
    pub fn exchange(&self, frame: &[u8; 64], seq: u8, flag: u8, command: u8) -> Result<[u8; 64], String> {
        if let Some(res) = fake_io(7, &self.device_path, frame) {
            // The test hook carries the match keys after the frame: seq, flag, command.
            let _ = (seq, flag, command);
            return fixed::<64>(res?, "Kraken frame exchange");
        }
        self.send(frame)?;
        std::thread::sleep(Duration::from_millis(4));
        let fd = self.fd.as_ref().ok_or_else(|| "The HID session is not open.".to_string())?;
        for _ in 0..6 {
            let mut buf = [0u8; 64];
            match read_timeout(fd.0, &mut buf, 180)? {
                None => return Err("No reply from the headset. Check that it is powered on and linked.".into()),
                Some(n) if n == 64 && crate::driver::protocol::k64_reply_is_for(&buf, seq, flag, command) => return Ok(buf),
                Some(_) => continue,
            }
        }
        Err("No matching reply from the headset.".into())
    }
}

/// Open the vendor collection and keep the handle open for a lighting session.
pub fn kraken_v4_session_open(device_path: &str) -> Result<KrakenSession, String> {
    if fake_socket_path().is_some() {
        return Ok(KrakenSession { fd: None, device_path: device_path.to_string() });
    }
    let vid = sysfs_vendor_for(device_path).ok_or_else(|| format!("Could not read the HID attributes of {device_path}."))?;
    if vid != RAZER_VENDOR_ID && vid != 0x068E {
        return Err(format!("Refusing to write to non-Razer HID device (VID 0x{vid:04X})."));
    }
    let fd = open_fd(device_path, libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC).map_err(|e| open_error(device_path, e))?;
    Ok(KrakenSession { fd: Some(fd), device_path: device_path.to_string() })
}

/// Send one 64-byte report-0x02 frame without waiting for a reply, on a temporary handle.
pub fn kraken_v4_send(device_path: &str, frame: &[u8; 64]) -> Result<(), String> {
    let session = kraken_v4_session_open(device_path)?;
    session.send(frame)
}

/// Send one 64-byte report-0x02 frame and wait for the matching reply, on a temporary handle.
pub fn kraken_v4_exchange(device_path: &str, frame: &[u8; 64], seq: u8, flag: u8, command: u8) -> Result<[u8; 64], String> {
    let session = kraken_v4_session_open(device_path)?;
    session.exchange(frame, seq, flag, command)
}

// ---------------------------------------------------------------------------
// Processes, Razer app detection, X11 foreground window
// ---------------------------------------------------------------------------

/// Current process handle count from /proc/self/fd (used by the handle-loop check).
pub fn process_handle_count() -> Option<u32> {
    std::fs::read_dir("/proc/self/fd").ok().map(|rd| rd.count() as u32)
}

fn proc_basename(pid: u32) -> Option<String> {
    if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(name) = exe.file_name().and_then(|n| n.to_str()) {
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let t = comm.trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// Snapshot of running process names from /proc. Linux executable names do not carry the
/// `.exe` suffix, so each name is given the `.exe` form the detection tables and linked-game
/// rules use on Windows (`cs2` -> `cs2.exe`; Wine/Proton processes already have it).
pub fn list_processes() -> Vec<ProcessInfo> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return out };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(s) = name.to_str() else { continue };
        let Ok(pid) = s.parse::<u32>() else { continue };
        if let Some(base) = proc_basename(pid) {
            let lower = base.to_ascii_lowercase();
            let normalized = if lower.ends_with(".exe") { base } else { format!("{base}.exe") };
            out.push(ProcessInfo { name: normalized, pid });
        }
    }
    out.sort_by_key(|p| p.pid);
    out
}

fn proc_exe_basename(pid: u32) -> Option<String> {
    proc_basename(pid).map(|s| {
        let lower = s.to_ascii_lowercase();
        if lower.ends_with(".exe") {
            lower
        } else {
            format!("{lower}.exe")
        }
    })
}

/// Detect running Razer Synapse, Chroma and Cortex processes (same name list as Windows).
pub fn detect_razer_apps() -> Vec<RazerAppProcess> {
    let mut out = Vec::new();
    for proc in list_processes() {
        let name = proc.name.to_ascii_lowercase();
        if let Some((_, label)) = RAZER_APP_NAMES.iter().find(|(n, _)| *n == name) {
            if proc.pid != std::process::id() {
                let exe = std::fs::read_link(format!("/proc/{}/exe", proc.pid))
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| proc.name.clone());
                out.push(RazerAppProcess { label, name: proc.name.clone(), pid: proc.pid, exe });
            }
        }
    }
    out
}

/// Ask the running Razer app processes to close (SIGTERM). Only processes whose name matches
/// the Razer app list are signalled; services are never touched.
pub fn close_razer_apps() -> Result<Vec<String>, String> {
    let apps = detect_razer_apps();
    if apps.is_empty() {
        return Err("No running Razer app process was found to close.".into());
    }
    let mut closed = Vec::new();
    for a in apps {
        let r = unsafe { libc::kill(a.pid as libc::pid_t, libc::SIGTERM) };
        if r == 0 {
            closed.push(format!("{} (PID {})", a.label, a.pid));
        }
    }
    if closed.is_empty() {
        Err("The Razer app process could not be closed (permission denied).".into())
    } else {
        Ok(closed)
    }
}

/// The Razer Chroma SDK only exists on Windows. On Linux no third-party app can register for
/// Chroma SDK keyboard control, so no Chroma SDK takeover app can exist; Wallpaper Engine has
/// no Linux build. The UI hides the Chroma SDK sections on Linux for that reason.
pub fn detect_chroma_sdk_apps() -> Vec<ChromaSdkApp> {
    Vec::new()
}

fn x11_active_window_info() -> Option<(u32, bool)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let atom = |name: &str| -> Option<u32> { conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok().map(|r| r.atom) };
    let active_atom = atom("_NET_ACTIVE_WINDOW")?;
    let state_atom = atom("_NET_WM_STATE")?;
    let fullscreen_atom = atom("_NET_WM_STATE_FULLSCREEN")?;
    let pid_atom = atom("_NET_WM_PID")?;
    let active = conn
        .get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let win = active.value32()?.next()?;
    if win == 0 {
        return None;
    }
    let state = conn
        .get_property(false, win, state_atom, AtomEnum::ATOM, 0, 16)
        .ok()?
        .reply()
        .ok()?;
    let fullscreen = state.value32().map(|mut it| it.any(|a| a == fullscreen_atom)).unwrap_or(false);
    let pid_prop = conn
        .get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let pid = pid_prop.value32().and_then(|mut it| it.next()).unwrap_or(0);
    Some((pid, fullscreen))
}

/// Process name of the foreground X11 window when it is fullscreen. Read-only. On Wayland
/// there is no X11 active-window property, so this returns None and game detection uses the
/// /proc process list only.
pub fn foreground_fullscreen_process(procs: &[ProcessInfo]) -> Option<String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    let (pid, fullscreen) = x11_active_window_info()?;
    if !fullscreen || pid == 0 {
        return None;
    }
    procs.iter().find(|p| p.pid == pid).map(|p| p.name.clone())
}

/// Executable base name of the foreground X11 window process (used by Clips game clips).
pub fn foreground_process_name() -> Option<String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    let (pid, _) = x11_active_window_info()?;
    if pid == 0 {
        None
    } else {
        proc_exe_basename(pid)
    }
}

// ---------------------------------------------------------------------------
// uinput macro output
// ---------------------------------------------------------------------------

const UI_DEV_CREATE: libc::c_ulong = 0x5501;

fn ui_set_evbit() -> libc::c_ulong {
    ioc(IOC_WRITE, b'U', 100, 4)
}
fn ui_set_keybit() -> libc::c_ulong {
    ioc(IOC_WRITE, b'U', 101, 4)
}
fn ui_set_relbit() -> libc::c_ulong {
    ioc(IOC_WRITE, b'U', 102, 4)
}

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UInputUserDev {
    name: [u8; 80],
    id: InputId,
    ff_effects_max: u32,
    absmax: [i32; 64],
    absmin: [i32; 64],
    absfuzz: [i32; 64],
    absflat: [i32; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    time: libc::timeval,
    kind: u16,
    code: u16,
    value: i32,
}

static UINPUT: Mutex<Option<Fd>> = Mutex::new(None);

fn ensure_uinput() -> Result<(), String> {
    let mut g = UINPUT.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some() {
        return Ok(());
    }
    let c = c_path("/dev/uinput");
    let raw = unsafe { libc::open(c.as_ptr() as *const libc::c_char, libc::O_WRONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if raw < 0 {
        let e = last_err();
        return Err(if e == libc::EACCES || e == libc::EPERM {
            format!("Macro output needs /dev/uinput access. {UDEV_HINT}")
        } else if e == libc::ENOENT {
            "Macro output needs the Linux uinput module (/dev/uinput was not found).".into()
        } else {
            format!("Could not open /dev/uinput ({}).", err_text(e))
        });
    }
    let fd = Fd(raw);
    let set = |req: libc::c_ulong, bit: i32| -> Result<(), String> {
        if unsafe { libc::ioctl(fd.0, req, bit) } < 0 {
            return Err(format!("uinput setup failed ({}).", err_text(last_err())));
        }
        Ok(())
    };
    set(ui_set_evbit(), EV_KEY as i32)?;
    set(ui_set_evbit(), EV_REL as i32)?;
    for code in 1..=255i32 {
        set(ui_set_keybit(), code)?;
    }
    for code in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE, BTN_EXTRA] {
        set(ui_set_keybit(), code as i32)?;
    }
    for rel in [REL_X, REL_Y, REL_WHEEL] {
        set(ui_set_relbit(), rel as i32)?;
    }
    let mut dev: UInputUserDev = unsafe { std::mem::zeroed() };
    let name = b"Synapsis Virtual Input";
    dev.name[..name.len()].copy_from_slice(name);
    dev.id = InputId { bustype: 0x03, vendor: 0x1532, product: 0x0001, version: 1 };
    let buf = unsafe { std::slice::from_raw_parts(&dev as *const _ as *const u8, std::mem::size_of::<UInputUserDev>()) };
    if unsafe { libc::write(fd.0, buf.as_ptr() as *const libc::c_void, buf.len()) } < 0 {
        return Err(format!("uinput device setup failed ({}).", err_text(last_err())));
    }
    if unsafe { libc::ioctl(fd.0, UI_DEV_CREATE, 0) } < 0 {
        return Err(format!("uinput device create failed ({}).", err_text(last_err())));
    }
    std::thread::sleep(Duration::from_millis(150));
    *g = Some(fd);
    Ok(())
}

fn emit_events(events: &[(u16, u16, i32)]) -> Result<(), String> {
    if events.is_empty() {
        return Ok(());
    }
    ensure_uinput()?;
    let g = UINPUT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(fd) = g.as_ref() else { return Err("uinput is not ready.".into()) };
    let zero = libc::timeval { tv_sec: 0, tv_usec: 0 };
    let mut all: Vec<InputEvent> = events
        .iter()
        .map(|(kind, code, value)| InputEvent { time: zero, kind: *kind, code: *code, value: *value })
        .collect();
    all.push(InputEvent { time: zero, kind: EV_SYN as u16, code: SYN_REPORT as u16, value: 0 });
    for ev in &all {
        let buf = unsafe { std::slice::from_raw_parts(ev as *const _ as *const u8, std::mem::size_of::<InputEvent>()) };
        let n = unsafe { libc::write(fd.0, buf.as_ptr() as *const libc::c_void, buf.len()) };
        if n < 0 {
            let e = last_err();
            if e != libc::EAGAIN && e != libc::EINTR {
                return Err(format!("uinput write failed ({}).", err_text(e)));
            }
        }
    }
    Ok(())
}

fn evdev_for_vk(vk: u16) -> Option<u16> {
    let code: u32 = match vk {
        // Windows mouse virtual keys: MacroTrigger::Mouse uses these codes (left, right,
        // middle, back, forward). The evdev monitor keeps button state in the same set.
        0x01 => BTN_LEFT,
        0x02 => BTN_RIGHT,
        0x04 => BTN_MIDDLE,
        0x05 => BTN_SIDE,
        0x06 => BTN_EXTRA,
        0x11 => KEY_LEFTCTRL,
        0xA3 => KEY_RIGHTCTRL,
        0x10 => KEY_LEFTSHIFT,
        0xA1 => KEY_RIGHTSHIFT,
        0x12 => KEY_LEFTALT,
        0xA5 => KEY_RIGHTALT,
        0x5B => KEY_LEFTMETA,
        0x5C => KEY_RIGHTMETA,
        0x0D => KEY_ENTER,
        0x1B => KEY_ESC,
        0x20 => KEY_SPACE,
        0x09 => KEY_TAB,
        0x08 => KEY_BACKSPACE,
        0x2E => KEY_DELETE,
        0x2D => KEY_INSERT,
        0x24 => KEY_HOME,
        0x23 => KEY_END,
        0x21 => KEY_PAGEUP,
        0x22 => KEY_PAGEDOWN,
        0x26 => KEY_UP,
        0x28 => KEY_DOWN,
        0x25 => KEY_LEFT,
        0x27 => KEY_RIGHT,
        0x14 => KEY_CAPSLOCK,
        0x2C => KEY_SYSRQ,
        0x90 => KEY_NUMLOCK,
        0x91 => KEY_SCROLLLOCK,
        0x13 => KEY_PAUSE,
        0x70..=0x79 => KEY_F1 + (vk - 0x70) as u32,
        0x7A => KEY_F11,
        0x7B => KEY_F12,
        0x41..=0x5A => match vk {
            0x41 => KEY_A,
            0x42 => KEY_B,
            0x43 => KEY_C,
            0x44 => KEY_D,
            0x45 => KEY_E,
            0x46 => KEY_F,
            0x47 => KEY_G,
            0x48 => KEY_H,
            0x49 => KEY_I,
            0x4A => KEY_J,
            0x4B => KEY_K,
            0x4C => KEY_L,
            0x4D => KEY_M,
            0x4E => KEY_N,
            0x4F => KEY_O,
            0x50 => KEY_P,
            0x51 => KEY_Q,
            0x52 => KEY_R,
            0x53 => KEY_S,
            0x54 => KEY_T,
            0x55 => KEY_U,
            0x56 => KEY_V,
            0x57 => KEY_W,
            0x58 => KEY_X,
            0x59 => KEY_Y,
            0x5A => KEY_Z,
            _ => return None,
        },
        0x30..=0x39 => match vk {
            0x30 => KEY_0,
            0x31 => KEY_1,
            0x32 => KEY_2,
            0x33 => KEY_3,
            0x34 => KEY_4,
            0x35 => KEY_5,
            0x36 => KEY_6,
            0x37 => KEY_7,
            0x38 => KEY_8,
            0x39 => KEY_9,
            _ => return None,
        },
        _ => return None,
    };
    Some(code as u16)
}

fn vk_for_name(name: &str) -> Option<u16> {
    let upper = name.trim().to_ascii_uppercase();
    let vk: u16 = match upper.as_str() {
        "CTRL" | "CONTROL" | "LCTRL" | "LEFT CTRL" | "LEFTCTRL" => 0x11,
        "SHIFT" | "LSHIFT" | "LEFT SHIFT" | "LEFTSHIFT" => 0x10,
        "ALT" | "LALT" | "LEFT ALT" | "LEFTALT" => 0x12,
        "WIN" | "META" | "LWIN" | "LEFT META" | "LEFT WIN" | "LEFTMETA" => 0x5B,
        "RIGHTSHIFT" | "RIGHT SHIFT" | "RSHIFT" => 0xA1,
        "RIGHTCTRL" | "RIGHT CTRL" | "RCTRL" => 0xA3,
        "RIGHTALT" | "RIGHT ALT" | "RALT" | "ALTGR" => 0xA5,
        "RIGHTMETA" | "RIGHT META" | "RIGHT WIN" | "RWIN" => 0x5C,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "SPACE" | "SPACEBAR" => 0x20,
        "TAB" => 0x09,
        "BACKSPACE" | "BACK" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PAGE UP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PAGE DOWN" | "PGDN" => 0x22,
        "UP" | "ARROW UP" | "ARROWUP" => 0x26,
        "DOWN" | "ARROW DOWN" | "ARROWDOWN" => 0x28,
        "LEFT" | "ARROW LEFT" | "ARROWLEFT" => 0x25,
        "RIGHT" | "ARROW RIGHT" | "ARROWRIGHT" => 0x27,
        "CAPSLOCK" | "CAPS LOCK" => 0x14,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "NUMLOCK" => 0x90,
        "SCROLLLOCK" => 0x91,
        "PAUSE" => 0x13,
        "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73, "F5" => 0x74, "F6" => 0x75,
        "F7" => 0x76, "F8" => 0x77, "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
        _ => {
            let mut chars = name.trim().chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            let u = ch.to_ascii_uppercase();
            if u.is_ascii_uppercase() || u.is_ascii_digit() {
                u as u16
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

fn is_modifier(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_uppercase().as_str(),
        "CTRL" | "CONTROL" | "LCTRL" | "LEFT CTRL" | "LEFTCTRL" | "SHIFT" | "LSHIFT" | "LEFT SHIFT" | "LEFTSHIFT"
            | "ALT" | "LALT" | "LEFT ALT" | "LEFTALT" | "WIN" | "META" | "LWIN" | "LEFT META" | "LEFT WIN" | "LEFTMETA"
    )
}

fn key_event(code: u16, down: bool) -> (u16, u16, i32) {
    (EV_KEY as u16, code, if down { 1 } else { 0 })
}

/// Tap a key or chord such as "C" or "Ctrl+Shift+C" with a real uinput virtual device.
pub fn send_key_chord(chord: &str) -> Result<(), String> {
    let parts: Vec<&str> = chord.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let key_name = parts.last().copied().ok_or_else(|| "Empty key chord.".to_string())?;
    let key_code = vk_for_name(key_name).and_then(evdev_for_vk).ok_or_else(|| format!("Unknown key '{key_name}'."))?;
    let mods: Vec<u16> = parts[..parts.len() - 1]
        .iter()
        .filter_map(|n| vk_for_name(n).and_then(evdev_for_vk))
        .collect();
    let mut events: Vec<(u16, u16, i32)> = Vec::new();
    for m in &mods {
        events.push(key_event(*m, true));
    }
    events.push(key_event(key_code, true));
    events.push(key_event(key_code, false));
    for m in mods.iter().rev() {
        events.push(key_event(*m, false));
    }
    emit_events(&events)
}

/// Hold or release one key (no chord modifiers). Used by KeyDown/KeyUp macro events.
pub fn send_key_state(name: &str, up: bool) -> Result<(), String> {
    if name.contains('+') {
        return send_key_chord(name);
    }
    let code = vk_for_name(name).and_then(evdev_for_vk).ok_or_else(|| format!("Unknown key '{name}'."))?;
    emit_events(&[key_event(code, !up)])
}

fn char_key(ch: char) -> Option<(u16, bool)> {
    // US layout printable ASCII: (evdev code, needs Shift).
    let lower = ch.to_ascii_lowercase();
    let (code, shift_letter): (u32, bool) = match lower {
        'a' => (KEY_A, false), 'b' => (KEY_B, false), 'c' => (KEY_C, false),
        'd' => (KEY_D, false), 'e' => (KEY_E, false), 'f' => (KEY_F, false),
        'g' => (KEY_G, false), 'h' => (KEY_H, false), 'i' => (KEY_I, false),
        'j' => (KEY_J, false), 'k' => (KEY_K, false), 'l' => (KEY_L, false),
        'm' => (KEY_M, false), 'n' => (KEY_N, false), 'o' => (KEY_O, false),
        'p' => (KEY_P, false), 'q' => (KEY_Q, false), 'r' => (KEY_R, false),
        's' => (KEY_S, false), 't' => (KEY_T, false), 'u' => (KEY_U, false),
        'v' => (KEY_V, false), 'w' => (KEY_W, false), 'x' => (KEY_X, false),
        'y' => (KEY_Y, false), 'z' => (KEY_Z, false),
        '1' => (KEY_1, false), '2' => (KEY_2, false), '3' => (KEY_3, false),
        '4' => (KEY_4, false), '5' => (KEY_5, false), '6' => (KEY_6, false),
        '7' => (KEY_7, false), '8' => (KEY_8, false), '9' => (KEY_9, false),
        '0' => (KEY_0, false),
        ' ' => (KEY_SPACE, false),
        '-' => (KEY_MINUS, false), '=' => (KEY_EQUAL, false),
        '[' => (KEY_LEFTBRACE, false), ']' => (KEY_RIGHTBRACE, false),
        '\\' => (KEY_BACKSLASH, false), ';' => (KEY_SEMICOLON, false),
        '\'' => (KEY_APOSTROPHE, false), ',' => (KEY_COMMA, false),
        '.' => (KEY_DOT, false), '/' => (KEY_SLASH, false),
        '`' => (KEY_GRAVE, false),
        '!' => (KEY_1, false), '@' => (KEY_2, false), '#' => (KEY_3, false),
        '$' => (KEY_4, false), '%' => (KEY_5, false), '^' => (KEY_6, false),
        '&' => (KEY_7, false), '*' => (KEY_8, false), '(' => (KEY_9, false),
        ')' => (KEY_0, false),
        '_' => (KEY_MINUS, false), '+' => (KEY_EQUAL, false),
        '{' => (KEY_LEFTBRACE, false), '}' => (KEY_RIGHTBRACE, false),
        '|' => (KEY_BACKSLASH, false), ':' => (KEY_SEMICOLON, false),
        '"' => (KEY_APOSTROPHE, false), '<' => (KEY_COMMA, false),
        '>' => (KEY_DOT, false), '?' => (KEY_SLASH, false),
        '~' => (KEY_GRAVE, false),
        '\n' => (KEY_ENTER, false), '\t' => (KEY_TAB, false),
        _ => return None,
    };
    let needs_shift = ch.is_ascii_uppercase()
        || matches!(ch, '!' | '@' | '#' | '$' | '%' | '^' | '&' | '*' | '(' | ')' | '_' | '+' | '{' | '}' | '|' | ':' | '"' | '<' | '>' | '?' | '~');
    let _ = shift_letter;
    Some((code as u16, needs_shift))
}

/// Type literal ASCII text with uinput key events (US layout). Non-ASCII text is refused with
/// a plain message because uinput has no unicode key code.
pub fn send_text_unicode(text: &str) -> Result<(), String> {
    let mut events: Vec<(u16, u16, i32)> = Vec::new();
    for ch in text.chars() {
        let Some((code, shift)) = char_key(ch) else {
            return Err(format!("Text macros can type ASCII characters only on Linux (cannot type '{ch}')."));
        };
        if shift {
            events.push(key_event(KEY_LEFTSHIFT as u16, true));
        }
        events.push(key_event(code, true));
        events.push(key_event(code, false));
        if shift {
            events.push(key_event(KEY_LEFTSHIFT as u16, false));
        }
    }
    emit_events(&events)
}

fn mouse_button_code(button: &str) -> Option<u16> {
    let lower = button.to_ascii_lowercase();
    if lower.contains("left") {
        Some(BTN_LEFT as u16)
    } else if lower.contains("right") {
        Some(BTN_RIGHT as u16)
    } else if lower.contains("middle") {
        Some(BTN_MIDDLE as u16)
    } else if lower.contains("back") || lower.contains("m4") {
        Some(BTN_SIDE as u16)
    } else if lower.contains("forward") || lower.contains("m5") {
        Some(BTN_EXTRA as u16)
    } else {
        None
    }
}

pub fn send_mouse_button(button: &str, down: bool) -> Result<(), String> {
    let code = mouse_button_code(button).ok_or_else(|| format!("Unknown mouse button '{button}'."))?;
    emit_events(&[key_event(code, down)])
}

pub fn send_mouse_move(dx: i32, dy: i32) -> Result<(), String> {
    let mut ev = Vec::new();
    if dx != 0 {
        ev.push((EV_REL as u16, REL_X as u16, dx));
    }
    if dy != 0 {
        ev.push((EV_REL as u16, REL_Y as u16, dy));
    }
    emit_events(&ev)
}

pub fn send_scroll(notches: i32) -> Result<(), String> {
    emit_events(&[(EV_REL as u16, REL_WHEEL as u16, notches)])
}

pub fn live_transport_supported() -> bool {
    LIVE_TRANSPORT_SUPPORTED
}

// ---------------------------------------------------------------------------
// evdev keyboard/mouse state for global shortcuts and raw input
// ---------------------------------------------------------------------------

static KEY_STATE: Mutex<Option<HashSet<u16>>> = Mutex::new(None);
static INPUT_SINK: Mutex<Option<Sink>> = Mutex::new(None);
static INPUT_ERROR: Mutex<Option<String>> = Mutex::new(None);
static INPUT_STARTED: AtomicBool = AtomicBool::new(false);
static INPUT_SCANNED: AtomicBool = AtomicBool::new(false);
static INPUT_DEVICES: AtomicUsize = AtomicUsize::new(0);

/// Map an evdev key code to a PS/2 set 1 scan code (with the E0 prefix for extended keys),
/// so the Color On Key Press scan-code table keeps working unchanged.
fn evdev_to_ps2(code: u16) -> Option<(u16, bool, bool)> {
    let c = code as u32;
    let simple: Option<u16> = match c {
        KEY_ESC => Some(0x01),
        KEY_1 => Some(0x02), KEY_2 => Some(0x03), KEY_3 => Some(0x04),
        KEY_4 => Some(0x05), KEY_5 => Some(0x06), KEY_6 => Some(0x07),
        KEY_7 => Some(0x08), KEY_8 => Some(0x09), KEY_9 => Some(0x0A),
        KEY_0 => Some(0x0B), KEY_MINUS => Some(0x0C), KEY_EQUAL => Some(0x0D),
        KEY_BACKSPACE => Some(0x0E), KEY_TAB => Some(0x0F),
        KEY_Q => Some(0x10), KEY_W => Some(0x11), KEY_E => Some(0x12),
        KEY_R => Some(0x13), KEY_T => Some(0x14), KEY_Y => Some(0x15),
        KEY_U => Some(0x16), KEY_I => Some(0x17), KEY_O => Some(0x18),
        KEY_P => Some(0x19), KEY_LEFTBRACE => Some(0x1A), KEY_RIGHTBRACE => Some(0x1B),
        KEY_ENTER => Some(0x1C), KEY_LEFTCTRL => Some(0x1D),
        KEY_A => Some(0x1E), KEY_S => Some(0x1F), KEY_D => Some(0x20),
        KEY_F => Some(0x21), KEY_G => Some(0x22), KEY_H => Some(0x23),
        KEY_J => Some(0x24), KEY_K => Some(0x25), KEY_L => Some(0x26),
        KEY_SEMICOLON => Some(0x27), KEY_APOSTROPHE => Some(0x28), KEY_GRAVE => Some(0x29),
        KEY_LEFTSHIFT => Some(0x2A), KEY_BACKSLASH => Some(0x2B),
        KEY_Z => Some(0x2C), KEY_X => Some(0x2D), KEY_C => Some(0x2E),
        KEY_V => Some(0x2F), KEY_B => Some(0x30), KEY_N => Some(0x31),
        KEY_M => Some(0x32), KEY_COMMA => Some(0x33), KEY_DOT => Some(0x34),
        KEY_SLASH => Some(0x35), KEY_RIGHTSHIFT => Some(0x36),
        KEY_KPASTERISK => Some(0x37), KEY_LEFTALT => Some(0x38), KEY_SPACE => Some(0x39),
        KEY_CAPSLOCK => Some(0x3A),
        KEY_F1 => Some(0x3B), KEY_F2 => Some(0x3C), KEY_F3 => Some(0x3D),
        KEY_F4 => Some(0x3E), KEY_F5 => Some(0x3F), KEY_F6 => Some(0x40),
        KEY_F7 => Some(0x41), KEY_F8 => Some(0x42), KEY_F9 => Some(0x43),
        KEY_F10 => Some(0x44), KEY_NUMLOCK => Some(0x45), KEY_SCROLLLOCK => Some(0x46),
        KEY_KP7 => Some(0x47), KEY_KP8 => Some(0x48), KEY_KP9 => Some(0x49),
        KEY_KPMINUS => Some(0x4A), KEY_KP4 => Some(0x4B), KEY_KP5 => Some(0x4C),
        KEY_KP6 => Some(0x4D), KEY_KPPLUS => Some(0x4E), KEY_KP1 => Some(0x4F),
        KEY_KP2 => Some(0x50), KEY_KP3 => Some(0x51), KEY_KP0 => Some(0x52),
        KEY_KPDOT => Some(0x53), KEY_102ND => Some(0x56),
        KEY_F11 => Some(0x57), KEY_F12 => Some(0x58),
        _ => None,
    };
    if let Some(s) = simple {
        return Some((s, false, false));
    }
    let ext: Option<u16> = match c {
        KEY_KPENTER => Some(0x1C),
        KEY_RIGHTCTRL => Some(0x1D),
        KEY_KPSLASH => Some(0x35),
        KEY_SYSRQ => Some(0x37),
        KEY_RIGHTALT => Some(0x38),
        KEY_HOME => Some(0x47),
        KEY_UP => Some(0x48),
        KEY_PAGEUP => Some(0x49),
        KEY_LEFT => Some(0x4B),
        KEY_RIGHT => Some(0x4D),
        KEY_END => Some(0x4F),
        KEY_DOWN => Some(0x50),
        KEY_PAGEDOWN => Some(0x51),
        KEY_INSERT => Some(0x52),
        KEY_DELETE => Some(0x53),
        KEY_LEFTMETA => Some(0x5B),
        KEY_RIGHTMETA => Some(0x5C),
        KEY_COMPOSE => Some(0x5D),
        _ => None,
    };
    ext.map(|s| (s, true, false))
}

fn is_mouse_button_code(code: u16) -> Option<u8> {
    match code as u32 {
        BTN_LEFT => Some(0),
        BTN_RIGHT => Some(1),
        BTN_MIDDLE => Some(2),
        BTN_SIDE => Some(3),
        BTN_EXTRA => Some(4),
        _ => None,
    }
}

fn set_input_error(msg: Option<String>) {
    if let Ok(mut g) = INPUT_ERROR.lock() {
        *g = msg;
    }
}

/// Latest evdev access problem, for the Global Shortcuts and Color On cards.
pub fn input_access_note() -> Option<String> {
    INPUT_ERROR.lock().ok().and_then(|g| g.clone())
}

/// Start the read-only evdev monitor once. It tracks held keys for global shortcuts and macro
/// triggers and feeds the raw-input sink while one is registered. It never grabs or injects
/// input (uinput injection is separate).
pub fn start_input_monitor() {
    if INPUT_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Ok(mut st) = KEY_STATE.lock() {
        *st = Some(HashSet::new());
    }
    let spawned = std::thread::Builder::new()
        .name("synapsis-evdev".into())
        .spawn(move || {
            let _ = crate::crash::guard_background("evdev input monitor", (), || evdev_monitor_loop());
        });
    if spawned.is_err() {
        INPUT_SCANNED.store(true, Ordering::SeqCst);
        set_input_error(Some("The evdev input monitor thread did not start.".into()));
    }
}

/// Wait briefly for the first device scan, so callers can report a plain error when no
/// keyboard or mouse device is readable.
pub fn start_input_monitor_checked() -> Result<(), String> {
    start_input_monitor();
    let deadline = StdInstant::now() + Duration::from_millis(900);
    while !INPUT_SCANNED.load(Ordering::SeqCst) && StdInstant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    if INPUT_DEVICES.load(Ordering::SeqCst) == 0 {
        return Err(input_access_note().unwrap_or_else(|| "No keyboard or mouse evdev device is readable.".into()));
    }
    Ok(())
}

pub fn raw_input_monitor_ok() -> bool {
    INPUT_DEVICES.load(Ordering::SeqCst) > 0
}

pub fn set_raw_input_sink(sink: Option<Sink>) {
    if let Ok(mut g) = INPUT_SINK.lock() {
        *g = sink;
    }
}

pub fn raw_input_sink_active() -> bool {
    INPUT_SINK.lock().map(|g| g.is_some()).unwrap_or(false)
}

/// Key down right now for a Windows virtual-key code (used by global shortcuts and clip
/// hotkeys). Reads the evdev key state kept by the monitor.
pub fn key_down(vk: i32) -> bool {
    let Some(code) = (vk >= 0 && vk <= u16::MAX as i32).then(|| evdev_for_vk(vk as u16)).flatten() else {
        return false;
    };
    KEY_STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.contains(&code)))
        .unwrap_or(false)
}

struct EvdevDevice {
    fd: Fd,
    has_keys: bool,
    has_buttons: bool,
}

fn evdev_scan(devices: &mut Vec<EvdevDevice>, seen: &mut HashSet<String>, open_errors: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir("/dev/input") else { return };
    let mut names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("event"))
        .collect();
    names.sort();
    for name in names {
        if seen.contains(&name) {
            continue;
        }
        let path = format!("/dev/input/{name}");
        let fd = match open_fd(&path, libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) {
            Ok(f) => f,
            Err(e) => {
                open_errors.push(format!("{path}: {}", err_text(e)));
                continue;
            }
        };
        let mut ev_bits = [0u8; 8];
        if unsafe { libc::ioctl(fd.0, eviocgbit(0, ev_bits.len()), ev_bits.as_mut_ptr()) } < 0 {
            continue;
        }
        if !bit_set(&ev_bits, EV_KEY as usize) {
            continue;
        }
        let mut key_bits = [0u8; 96];
        if unsafe { libc::ioctl(fd.0, eviocgbit(1, key_bits.len()), key_bits.as_mut_ptr()) } < 0 {
            continue;
        }
        let has_keys = bit_set(&key_bits, KEY_A as usize) && bit_set(&key_bits, KEY_Z as usize);
        let has_buttons = bit_set(&key_bits, BTN_LEFT as usize);
        if !has_keys && !has_buttons {
            continue;
        }
        seen.insert(name);
        devices.push(EvdevDevice { fd, has_keys, has_buttons });
    }
}

fn evdev_monitor_loop() {
    let mut devices: Vec<EvdevDevice> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut last_scan = StdInstant::now() - Duration::from_secs(5);
    loop {
        if last_scan.elapsed() >= Duration::from_millis(1000) {
            last_scan = StdInstant::now();
            let mut open_errors: Vec<String> = Vec::new();
            evdev_scan(&mut devices, &mut seen, &mut open_errors);
            INPUT_DEVICES.store(devices.len(), Ordering::SeqCst);
            if devices.is_empty() {
                let msg = if open_errors.is_empty() {
                    "No /dev/input/event* keyboard or mouse device was found. Global shortcuts, Color On and input triggers need evdev access.".to_string()
                } else if open_errors.iter().any(|e| e.contains("Permission denied")) {
                    format!("Permission denied reading /dev/input/event*. {UDEV_HINT}")
                } else {
                    format!("No keyboard or mouse evdev device is readable ({}).", open_errors.join("; "))
                };
                set_input_error(Some(msg));
            } else {
                set_input_error(None);
            }
            INPUT_SCANNED.store(true, Ordering::SeqCst);
        }
        if devices.is_empty() {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let mut pfds: Vec<libc::pollfd> = devices
            .iter()
            .map(|d| libc::pollfd { fd: d.fd.0, events: libc::POLLIN, revents: 0 })
            .collect();
        let r = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 200) };
        if r <= 0 {
            continue;
        }
        for (i, p) in pfds.iter().enumerate() {
            if p.revents & libc::POLLIN == 0 {
                continue;
            }
            let dev = &devices[i];
            loop {
                let mut ev = InputEvent {
                    time: libc::timeval { tv_sec: 0, tv_usec: 0 },
                    kind: 0,
                    code: 0,
                    value: 0,
                };
                let n = unsafe { libc::read(dev.fd.0, &mut ev as *mut _ as *mut libc::c_void, std::mem::size_of::<InputEvent>()) };
                if n != std::mem::size_of::<InputEvent>() as isize {
                    break;
                }
                if ev.kind != EV_KEY as u16 || ev.value == 2 {
                    continue;
                }
                let down = ev.value != 0;
                if let Ok(mut g) = KEY_STATE.lock() {
                    if let Some(set) = g.as_mut() {
                        if down {
                            set.insert(ev.code);
                        } else {
                            set.remove(&ev.code);
                        }
                    }
                }
                let sink = INPUT_SINK.lock().ok().and_then(|g| g.clone());
                let Some(sink) = sink else { continue };
                if dev.has_buttons {
                    if let Some(b) = is_mouse_button_code(ev.code) {
                        sink(RawEvent::MouseButton { button: b, down });
                        continue;
                    }
                }
                if dev.has_keys {
                    if let Some((scan, e0, e1)) = evdev_to_ps2(ev.code) {
                        sink(RawEvent::Key { scan, e0, e1, down });
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// HID device-change watch
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceEvent {
    Arrival,
    Removal,
}

static WATCH_OPEN_TX: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);

#[derive(Clone)]
struct WatchShares {
    changed: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
    theme: Arc<AtomicBool>,
}

fn hidraw_snapshot() -> String {
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/sys/class/hidraw") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("hidraw") {
                names.push(n);
            }
        }
    }
    names.sort();
    names.join(",")
}

fn watch_socket_path() -> String {
    let uid = unsafe { libc::getuid() };
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return format!("{dir}/synapsis-hidwatch-{uid}.sock");
        }
    }
    format!("/tmp/synapsis-hidwatch-{uid}.sock")
}

/// Polls /sys/class/hidraw once a second and also listens on a per-user Unix socket so the
/// check hook (`--inject-device-event`, `--watch-check`) can trigger a refresh. Read-only.
pub struct DeviceWatcher {
    shares: WatchShares,
    thread: Option<JoinHandle<()>>,
}

impl DeviceWatcher {
    pub fn start_watching(ctx: eframe::egui::Context) -> Self {
        WATCH_WAKE.lock().ok().map(|mut g| *g = Some(ctx));
        Self::start()
    }

    pub fn start() -> Self {
        let shares = WatchShares {
            changed: Arc::new(AtomicBool::new(false)),
            ready: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            error: Arc::new(Mutex::new(None)),
            theme: Arc::new(AtomicBool::new(false)),
        };
        let s2 = shares.clone();
        let thread = std::thread::Builder::new()
            .name("synapsis-hid-watch".into())
            .spawn(move || {
                let _ = crate::crash::guard_background("HID watch thread", (), move || watch_loop(s2));
            })
            .ok();
        let start = StdInstant::now();
        while !shares.ready.load(Ordering::Acquire) && start.elapsed() < Duration::from_millis(1500) {
            if shares.error.lock().map(|e| e.is_some()).unwrap_or(false) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Self { shares, thread }
    }

    pub fn is_armed(&self) -> bool {
        self.shares.ready.load(Ordering::Acquire) && self.shares.error.lock().map(|e| e.is_none()).unwrap_or(false)
    }

    pub fn error(&self) -> Option<String> {
        self.shares.error.lock().ok().and_then(|e| e.clone())
    }

    pub fn take_change(&self) -> bool {
        self.shares.changed.swap(false, Ordering::AcqRel)
    }

    pub fn take_theme_change(&self) -> bool {
        self.shares.theme.swap(false, Ordering::AcqRel)
    }
}

impl Drop for DeviceWatcher {
    fn drop(&mut self) {
        if let Ok(mut g) = WATCH_WAKE.lock() {
            *g = None;
        }
        self.shares.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

static WATCH_WAKE: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

fn watch_loop(shares: WatchShares) {
    let sock_path = watch_socket_path();
    let _ = std::fs::remove_file(&sock_path);
    let listener = match std::os::unix::net::UnixListener::bind(&sock_path) {
        Ok(l) => {
            let _ = l.set_nonblocking(true);
            Some(l)
        }
        Err(e) => {
            if let Ok(mut g) = shares.error.lock() {
                *g = Some(format!("Could not create the device-watch socket {sock_path}: {e}"));
            }
            None
        }
    };
    let mut last = hidraw_snapshot();
    shares.ready.store(true, Ordering::Release);
    let mut last_theme = system_prefers_light();
    LAST_SYSTEM_LIGHT.store(last_theme as u8, Ordering::Relaxed);
    while !shares.stop.load(Ordering::SeqCst) {
        if let Some(l) = &listener {
            if let Ok((mut stream, _)) = l.accept() {
                let mut buf = [0u8; 32];
                let n = stream.read(&mut buf).unwrap_or(0);
                if &buf[..n] == b"change" {
                    shares.changed.store(true, Ordering::SeqCst);
                    if let Ok(g) = WATCH_WAKE.lock() {
                        if let Some(ctx) = g.as_ref() {
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }
        let now = hidraw_snapshot();
        if now != last {
            last = now;
            shares.changed.store(true, Ordering::SeqCst);
            if let Ok(g) = WATCH_WAKE.lock() {
                if let Some(ctx) = g.as_ref() {
                    ctx.request_repaint();
                }
            }
        }
        let theme_now = system_prefers_light();
        if theme_now != last_theme {
            last_theme = theme_now;
            LAST_SYSTEM_LIGHT.store(theme_now as u8, Ordering::Relaxed);
            shares.theme.store(true, Ordering::SeqCst);
            if let Ok(g) = WATCH_WAKE.lock() {
                if let Some(ctx) = g.as_ref() {
                    ctx.request_repaint();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = std::fs::remove_file(&sock_path);
}

/// Check hook: tell the running watcher (in this process or another) to re-read the device
/// list, as a hotplug event would.
pub fn inject_device_event(_event: DeviceEvent) -> Result<(), String> {
    if WATCH_OPEN_TX.lock().map(|g| g.is_some()).unwrap_or(false) {
        // Same-process watcher: the socket is the single path.
    }
    let path = watch_socket_path();
    let mut stream = UnixStream::connect(&path)
        .map_err(|_| format!("No running Synapsis device watcher was found at {path}."))?;
    stream
        .write_all(b"change")
        .map_err(|e| format!("The device watcher did not accept the change event: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Desktop light/dark preference (GNOME gsettings, best effort)
// ---------------------------------------------------------------------------

static LAST_SYSTEM_LIGHT: AtomicU8 = AtomicU8::new(0);

/// True when the desktop reports a light colour scheme. Reads the GNOME `color-scheme`
/// setting (`prefer-light`) through gsettings, with a short timeout; any failure or another
/// desktop falls back to dark. Cached for 2 seconds so it is cheap to call from a frame.
pub fn system_prefers_light() -> bool {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("gsettings");
    cmd.args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return LAST_SYSTEM_LIGHT.load(Ordering::Relaxed) != 0;
    };
    let deadline = StdInstant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                let light = status.success() && out.to_ascii_lowercase().contains("prefer-light");
                LAST_SYSTEM_LIGHT.store(light as u8, Ordering::Relaxed);
                return light;
            }
            Ok(None) => {
                if StdInstant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return LAST_SYSTEM_LIGHT.load(Ordering::Relaxed) != 0;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return LAST_SYSTEM_LIGHT.load(Ordering::Relaxed) != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_descriptor_parser_reads_kraken_like_feature_report() {
        // A minimal vendor collection: Usage Page 0xFF14, Usage 0x0001, feature report ID 0
        // with 90 bytes, input/output report IDs 0x02 with 64 bytes.
        let mut d: Vec<u8> = Vec::new();
        d.extend([0x06, 0x14, 0xFF]); // Usage Page (FF14)
        d.extend([0x09, 0x01]); // Usage 1
        d.extend([0xA1, 0x01]); // Collection (Application)
        d.extend([0x85, 0x02, 0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x3F, 0x81, 0x02]); // input 63 bytes + id = 64
        d.extend([0x09, 0x03, 0x75, 0x08, 0x95, 0x3F, 0x91, 0x02]); // output 63 bytes + id = 64
        d.extend([0x85, 0x00, 0x09, 0x04, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x5A, 0xB1, 0x02]); // feature 90 bytes id 0
        d.extend([0xC0]);
        let caps = parse_report_descriptor(&d);
        assert_eq!(caps.usage_page, 0xFF14);
        assert_eq!(caps.usage, 0x0001);
        assert_eq!(caps.input_report_len, 64);
        assert_eq!(caps.output_report_len, 64);
        assert_eq!(caps.feature_report_len, 90);
    }

    #[test]
    fn uinput_macro_output_creates_the_virtual_device_when_available() {
        if !std::path::Path::new("/dev/uinput").exists() {
            eprintln!("uinput test skipped: /dev/uinput is not present");
            return;
        }
        match send_key_chord("Ctrl+C") {
            Ok(()) => {
                send_key_state("A", false).expect("key down");
                send_key_state("A", true).expect("key up");
                send_text_unicode("Hi").expect("text");
                send_mouse_move(1, -1).expect("move");
                send_mouse_button("left", true).expect("left down");
                send_mouse_button("left", false).expect("left up");
                send_scroll(-1).expect("scroll");
                assert!(send_text_unicode("é").is_err(), "non-ASCII text must be refused plainly");
            }
            Err(e) if e.to_ascii_lowercase().contains("permission") || e.contains("did not start") => {
                eprintln!("uinput test skipped: {e}");
            }
            Err(e) => panic!("real uinput output failed: {e}"),
        }
    }

    /// WSL has no udev, so the event node for a uinput device is made with mknod from the
    /// kernel major:minor (root only). Real desktops already have the node and this only
    /// returns its path.
    fn test_event_node_for_dev(name: &str) -> Option<String> {
        let rd = std::fs::read_dir("/sys/class/input").ok()?;
        let mut event = None;
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.starts_with("event") {
                continue;
            }
            let dev_name = std::fs::read_to_string(e.path().join("device/name")).unwrap_or_default();
            if dev_name.trim() == name {
                event = Some(n);
                break;
            }
        }
        let event = event?;
        let path = format!("/dev/input/{event}");
        if std::path::Path::new(&path).exists() {
            return Some(path);
        }
        let dev = std::fs::read_to_string(format!("/sys/class/input/{event}/dev")).ok()?;
        let mut it = dev.trim().split(':');
        let major: u32 = it.next()?.parse().ok()?;
        let minor: u32 = it.next()?.parse().ok()?;
        let c = c_path(&path);
        let rc = unsafe { libc::mknod(c.as_ptr() as *const libc::c_char, libc::S_IFCHR | 0o600, libc::makedev(major, minor)) };
        if rc == 0 || std::path::Path::new(&path).exists() {
            Some(path)
        } else {
            None
        }
    }

    /// Real kernel loop: uinput output creates a virtual keyboard+mouse, the evdev monitor
    /// opens /dev/input/event*, updates the held-key state (global shortcuts, clip hotkeys)
    /// and feeds the raw-input sink (Color On Key Press / Color On Click).
    #[test]
    fn evdev_monitor_reads_key_and_mouse_events_from_a_real_uinput_device() {
        if !std::path::Path::new("/dev/uinput").exists() {
            eprintln!("evdev test skipped: /dev/uinput is not present");
            return;
        }
        if let Err(e) = ensure_uinput() {
            eprintln!("evdev test skipped: {e}");
            return;
        }
        let Some(node) = test_event_node_for_dev("Synapsis Virtual Input") else {
            eprintln!("evdev test skipped: no /dev/input event node for the virtual device");
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel::<RawEvent>();
        set_raw_input_sink(Some(std::sync::Arc::new(move |ev| {
            let _ = tx.send(ev);
        })));
        start_input_monitor();
        let deadline = StdInstant::now() + Duration::from_secs(3);
        while INPUT_DEVICES.load(Ordering::SeqCst) == 0 && StdInstant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if INPUT_DEVICES.load(Ordering::SeqCst) == 0 {
            set_raw_input_sink(None);
            eprintln!("evdev test skipped: the evdev monitor could not open {node}");
            return;
        }
        // Hold Key B down; the monitor must see it held and then released.
        send_key_state("B", false).expect("key B down");
        let deadline = StdInstant::now() + Duration::from_secs(2);
        while !key_down(0x42) && StdInstant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let saw_press = key_down(0x42);
        send_key_state("B", true).expect("key B up");
        let deadline = StdInstant::now() + Duration::from_secs(2);
        while key_down(0x42) && StdInstant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let saw_release = !key_down(0x42);
        // A right-button macro trigger asks for VK 0x02 (VK_RBUTTON); the held-button state
        // must report it the same way the keyboard keys do.
        send_mouse_button("right", true).expect("right button down");
        let deadline = StdInstant::now() + Duration::from_secs(2);
        while !key_down(0x02) && StdInstant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let saw_mouse_press = key_down(0x02);
        send_mouse_button("right", false).expect("right button up");
        let deadline = StdInstant::now() + Duration::from_secs(2);
        while key_down(0x02) && StdInstant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let saw_mouse_release = !key_down(0x02);
        let mut key_down_seen = false;
        let mut key_up_seen = false;
        let mut mouse_down_seen = false;
        let mut mouse_up_seen = false;
        let deadline = StdInstant::now() + Duration::from_secs(2);
        while StdInstant::now() < deadline && !(key_down_seen && key_up_seen && mouse_down_seen && mouse_up_seen) {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(RawEvent::Key { scan: 0x30, down: true, .. }) => key_down_seen = true,
                Ok(RawEvent::Key { scan: 0x30, down: false, .. }) => key_up_seen = true,
                Ok(RawEvent::MouseButton { button: 1, down: true }) => mouse_down_seen = true,
                Ok(RawEvent::MouseButton { button: 1, down: false }) => mouse_up_seen = true,
                Ok(_) | Err(_) => {}
            }
        }
        set_raw_input_sink(None);
        assert!(saw_press, "the evdev monitor did not see Key B down (held-key state)");
        assert!(saw_release, "the evdev monitor did not see Key B up");
        assert!(
            key_down_seen && key_up_seen,
            "the raw-input sink did not get Key B events (PS/2 scan 0x30): down={key_down_seen} up={key_up_seen}"
        );
        assert!(
            mouse_down_seen && mouse_up_seen,
            "the raw-input sink did not get right mouse button events: down={mouse_down_seen} up={mouse_up_seen}"
        );
        assert!(
            saw_mouse_press && saw_mouse_release,
            "the evdev monitor did not track the right mouse button as VK 0x02: down={saw_mouse_press} up={saw_mouse_release}"
        );
    }

    #[test]
    fn hidraw_buffers_carry_the_report_number_first() {
        let mut report = [0u8; 90];
        for (i, b) in report.iter_mut().enumerate() {
            *b = i as u8;
        }
        let tx = razer_feature_buffer(90, &report).expect("90-byte feature buffer");
        assert_eq!(tx.len(), 91, "HIDIOCSFEATURE length must be 90 data bytes + 1 report number byte");
        assert_eq!(tx[0], 0, "the unnumbered Razer feature report number must be 0");
        assert_eq!(&tx[1..], &report[..], "report data must start at byte 1");
        assert!(razer_feature_buffer(89, &report).unwrap_err().contains("89-byte feature reports"));
        let led = hidraw_output_buffer(&[0x05]);
        assert_eq!(led, vec![0x00, 0x05], "write() needs the report number first");
        assert_eq!(evdev_for_vk(0x01), Some(BTN_LEFT as u16));
        assert_eq!(evdev_for_vk(0x02), Some(BTN_RIGHT as u16));
        assert_eq!(evdev_for_vk(0x04), Some(BTN_MIDDLE as u16));
        assert_eq!(evdev_for_vk(0x05), Some(BTN_SIDE as u16));
        assert_eq!(evdev_for_vk(0x06), Some(BTN_EXTRA as u16));
    }

    #[test]
    fn evdev_and_ps2_tables_cover_letters_and_modifiers() {
        assert_eq!(evdev_for_vk(0x11), Some(KEY_LEFTCTRL as u16));
        assert_eq!(evdev_for_vk(0x41), Some(KEY_A as u16));
        assert_eq!(evdev_for_vk(0x5A), Some(KEY_Z as u16));
        assert_eq!(evdev_to_ps2(KEY_A as u16), Some((0x1E, false, false)));
        assert_eq!(evdev_to_ps2(KEY_UP as u16), Some((0x48, true, false)));
        assert!(char_key('A').map(|(_, s)| s).unwrap_or(false));
        assert!(char_key('a').map(|(_, s)| !s).unwrap_or(false));
    }
}
