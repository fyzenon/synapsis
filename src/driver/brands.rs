//! Non-Razer brand backends: Logitech HID++ 2.0 and RedDragon standard USB HID.
//!
//! Logitech: real HID++ 2.0 feature discovery (ROOT 0x0000, DEVICE_FW_VERSION 0x0003,
//! DEVICE_NAME 0x0005, BATTERY 0x1000 / UNIFIED_BATTERY 0x1004, ADJUSTABLE_DPI 0x2201,
//! report rate 0x8060 / 0x8061, RGB_EFFECTS 0x8071 for detection only, ONBOARD_PROFILES
//! 0x8100 slot count, REPROG_CONTROLS_V4 0x1B04 button count). Paired receiver slots are
//! device indexes 1..=6; a cable-connected device is index 0xFF.
//!
//! RedDragon: standard USB HID only. A keyboard whose report descriptor exposes a 1-byte
//! LED output report gets the standard Num/Caps/Scroll indicator output report. Mice and
//! other RedDragon devices get their real name, connection, usage and button count only.
//! No vendor RGB protocol is guessed or faked.

use serde::{Deserialize, Serialize};

use crate::core::model::{Brand, Capabilities, DeviceCategory, DeviceSpec, LayoutKind};
use crate::driver::platform::{self, HidCaps, HidInterface};

pub const LOGITECH_VENDOR_ID: u16 = 0x046D;
/// USB vendor IDs used by RedDragon products (Holtek, SinoWealth, Areson/Compx, Sonix, EVision).
pub const REDDRAGON_VENDOR_IDS: &[u16] = &[0x04D9, 0x0C45, 0x258A, 0x25A7, 0x320F, 0x3554];

/// Logitech Unifying / Lightspeed / nano receiver product IDs.
pub fn is_logitech_receiver(pid: u16) -> bool {
    matches!(
        pid,
        0xC521 | 0xC52B | 0xC52F | 0xC532 | 0xC534 | 0xC537 | 0xC539 | 0xC53D | 0xC53F | 0xC542 | 0xC547 | 0xC548 | 0xC54D | 0xC54E | 0xC55F
    )
}

/// Logitech G HUB virtual mouse/keyboard devices (PIDs 0xC231 and 0xC232) are software-
/// created HID endpoints, not physical hardware. They duplicate the real mouse and keyboard
/// in the device list, so they are kept out of the interface list.
pub fn is_logitech_virtual(pid: u16, product: &str, serial: &str) -> bool {
    if matches!(pid, 0xC231 | 0xC232) {
        return true;
    }
    let p = product.to_ascii_lowercase();
    p.contains("g hub virtual") || p.contains("logitech g hub") || serial.to_ascii_uppercase().contains("LGHUBDEVICE")
}

/// Should this HID interface be hidden from scanning and device pages?
pub fn is_ignored_interface(iface: &HidInterface) -> bool {
    iface.vendor_id == LOGITECH_VENDOR_ID && is_logitech_virtual(iface.product_id, &iface.product, &iface.serial)
}

/// Which brand backend handles this HID interface (None = not a supported brand).
pub fn detect_brand(vid: u16, pid: u16, product: &str, manufacturer: &str) -> Option<Brand> {
    if vid == 0x1532 || vid == 0x068E {
        return Some(Brand::Razer);
    }
    if vid == LOGITECH_VENDOR_ID {
        return Some(Brand::Logitech);
    }
    if is_reddragon(vid, pid, product, manufacturer) {
        return Some(Brand::RedDragon);
    }
    None
}

pub fn is_reddragon(vid: u16, pid: u16, product: &str, manufacturer: &str) -> bool {
    let p = product.to_ascii_lowercase();
    let m = manufacturer.to_ascii_lowercase();
    if p.contains("redragon") || m.contains("redragon") || p.contains("gaming kb") {
        return true;
    }
    match vid {
        0x258A | 0x25A7 | 0x320F | 0x3554 => true,
        0x0C45 => (0x5000..=0x5FFF).contains(&pid) || p.contains("gaming") || p.contains("keyboard") || p.contains("mouse"),
        0x04D9 => (0xFC00..=0xFCFF).contains(&pid),
        _ => false,
    }
}

pub fn is_supported_vendor(vid: u16) -> bool {
    vid == 0x1532 || vid == 0x068E || vid == LOGITECH_VENDOR_ID || REDDRAGON_VENDOR_IDS.contains(&vid)
}

/// Does this interface carry Logitech HID++ traffic? Vendor collections use usage page 0xFF00
/// (also seen: 0xFF43, 0xFF0D) and a report long enough for a 20-byte HID++ long report.
pub fn logitech_interface_score(iface: &HidInterface) -> u8 {
    let mut score = 0u8;
    if matches!(iface.usage_page, 0xFF00 | 0xFF43 | 0xFF0D | 0xFFBC | 0xFFA0) {
        score += 4;
    }
    if iface.output_report_len >= 20 {
        score += 3;
    } else if iface.output_report_len >= 7 {
        score += 1;
    }
    if iface.feature_report_len >= 20 {
        score += 1;
    }
    score
}

// ---------------------------------------------------------------------------
// HID++ 2.0 framing and parsing
// ---------------------------------------------------------------------------

pub const FEATURE_ROOT: u16 = 0x0000;
pub const FEATURE_FEATURE_SET: u16 = 0x0001;
pub const FEATURE_DEVICE_FW_VERSION: u16 = 0x0003;
pub const FEATURE_DEVICE_NAME: u16 = 0x0005;
pub const FEATURE_BATTERY: u16 = 0x1000;
pub const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEATURE_ADJUSTABLE_DPI: u16 = 0x2201;
pub const FEATURE_REPORT_RATE: u16 = 0x8060;
pub const FEATURE_EXT_REPORT_RATE: u16 = 0x8061;
pub const FEATURE_RGB_EFFECTS: u16 = 0x8071;
pub const FEATURE_ONBOARD_PROFILES: u16 = 0x8100;
pub const FEATURE_REPROG_CONTROLS: u16 = 0x1B04;

pub fn hidpp_long_request(device_index: u8, feature_index: u8, function: u8, params: &[u8; 16]) -> [u8; 20] {
    let mut req = [0u8; 20];
    req[0] = 0x11;
    req[1] = device_index;
    req[2] = feature_index;
    req[3] = (function << 4) | 1; // software id 1
    req[4..20].copy_from_slice(params);
    req
}

/// Parse one HID++ long reply for the request we sent. Returns the 16 reply payload bytes.
pub fn parse_hidpp_reply(report: &[u8; 20], feature_index: u8, function: u8) -> Result<[u8; 16], String> {
    if report[0] != 0x11 {
        return Err(format!("Unexpected HID++ report ID 0x{:02X}.", report[0]));
    }
    if report[2] == 0xFF {
        return Err(format!(
            "HID++ error 0x{:02X} (feature index {}, function {}).",
            report[6],
            report[4],
            report[5] >> 4
        ));
    }
    if report[2] != feature_index || (report[3] >> 4) != (function & 0x0F) {
        return Err(format!(
            "HID++ reply does not match the request (got feature index {}, function {}).",
            report[2],
            report[3] >> 4
        ));
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(&report[4..20]);
    Ok(out)
}

pub fn parse_feature_index(reply: &[u8; 16]) -> u8 {
    reply[0]
}

/// Battery from BATTERY (0x1000) `getBatteryLevelStatus`.
pub fn parse_battery_1000(reply: &[u8; 16]) -> Option<(u8, bool)> {
    let level = reply[0];
    if level > 100 {
        return None;
    }
    Some((level, reply[2] == 1))
}

/// Battery from UNIFIED_BATTERY (0x1004) `getStatus`.
pub fn parse_battery_1004(reply: &[u8; 16]) -> Option<(u8, bool)> {
    let soc = reply[0];
    let charging = matches!(reply[2], 1 | 2);
    if reply[1] == 0 && soc == 0 {
        return None; // state-of-charge percentage not supported
    }
    let level = match reply[1] {
        1 => 5,
        2 => 20,
        4 => 70,
        8 => 100,
        _ => soc,
    };
    if level > 100 {
        return None;
    }
    Some((if soc > 0 && soc <= 100 { soc } else { level }, charging))
}

/// DPI from ADJUSTABLE_DPI `getSensorDpi` (sensor echo, DPI big-endian, default DPI big-endian).
pub fn parse_dpi_2201(reply: &[u8; 16]) -> Option<u32> {
    let dpi = ((reply[1] as u32) << 8) | reply[2] as u32;
    if (50..=50_000).contains(&dpi) { Some(dpi) } else { None }
}

/// DPI limits from ADJUSTABLE_DPI getSensorDpiList (fn 1). Reply: sensor byte, then big-endian
/// u16 values until 0x0000. A value with top bits 111 (0xE000 | step) marks a range from the
/// previous value to the next value with that step. Example G502 HERO reply:
/// 00 0064 E032 6400 -> 100..25600 in 50 DPI steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DpiRange {
    pub min: u32,
    pub max: u32,
    pub step: u32,
}

pub fn parse_dpi_list_2201(reply: &[u8; 16]) -> Option<DpiRange> {
    let mut vals: Vec<u16> = Vec::new();
    let mut i = 1;
    while i + 1 < 16 {
        let v = u16::from_be_bytes([reply[i], reply[i + 1]]);
        i += 2;
        if v == 0 {
            break;
        }
        vals.push(v);
    }
    if vals.is_empty() {
        return None;
    }
    for j in 0..vals.len() {
        let v = vals[j];
        if (v & 0xE000) == 0xE000 && j > 0 && j + 1 < vals.len() {
            let step = (v & 0x1FFF) as u32;
            let lo = vals[j - 1] as u32;
            let hi = vals[j + 1] as u32;
            if step > 0 && hi > lo && (50..=50_000).contains(&lo) && (50..=50_000).contains(&hi) {
                return Some(DpiRange { min: lo, max: hi, step });
            }
        }
    }
    let mut disc: Vec<u32> = vals
        .iter()
        .filter(|v| (**v & 0xE000) != 0xE000)
        .map(|v| *v as u32)
        .filter(|v| (50..=50_000).contains(v))
        .collect();
    disc.sort_unstable();
    disc.dedup();
    if disc.len() >= 2 {
        let min = disc[0];
        let max = *disc.last().unwrap_or(&disc[0]);
        let step = disc.windows(2).map(|w| w[1].saturating_sub(w[0])).filter(|d| *d > 0).min().unwrap_or(50).max(1);
        return Some(DpiRange { min, max, step });
    }
    None
}

/// Polling rates in Hz from the ADJUSTABLE_REPORT_RATE (0x8060) millisecond mask (bit n = n+1 ms).
pub fn parse_report_rate_mask_8060(reply: &[u8; 16]) -> Vec<u16> {
    let mask = reply[0];
    let mut rates: Vec<u16> = (0..8u8)
        .filter(|n| mask & (1 << n) != 0)
        .map(|n| 1000 / (u16::from(n) + 1))
        .collect();
    rates.sort_unstable();
    rates.dedup();
    rates
}

/// Polling rates in Hz from the extended report rate mask (0x8061, bits 0..6 = 125..8000 Hz).
pub fn parse_report_rate_mask_8061(mask: u8) -> Vec<u16> {
    const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
    RATES.iter().enumerate().filter(|(bit, _)| mask & (1 << bit) != 0).map(|(_, hz)| *hz).collect()
}

pub fn parse_report_rate_ms_8060(reply: &[u8; 16]) -> Option<u16> {
    let ms = u16::from(reply[0]);
    if (1..=8).contains(&ms) { Some(1000 / ms) } else { None }
}

pub fn report_rate_enum_to_hz(code: u8) -> Option<u16> {
    const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
    RATES.get(code as usize).copied()
}

pub fn hz_to_report_rate_enum(hz: u16) -> Option<u8> {
    const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
    RATES.iter().position(|r| *r == hz).map(|i| i as u8)
}

fn bcd_pair(x: u8) -> String {
    format!("{}{}", (x >> 4) & 0x0F, x & 0x0F)
}

// ---------------------------------------------------------------------------
// Logitech device state
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogitechDevice {
    pub device_index: u8,
    pub receiver: bool,
    pub name: Option<String>,
    pub firmware: Option<String>,
    pub battery: Option<(u8, bool)>,
    pub dpi: Option<u32>,
    pub polling_hz: Option<u16>,
    pub polling_rates: Vec<u16>,
    pub dpi_supported: bool,
    pub polling_feature: Option<u16>,
    pub has_lighting_feature: bool,
    pub onboard_profiles: u8,
    /// Sector size in bytes from 0x8100 GetInfo (usually 255).
    pub onboard_sector_size: u16,
    /// DPI limits read from ADJUSTABLE_DPI getSensorDpiList (0 = not reported).
    pub dpi_min: u32,
    pub dpi_max: u32,
    pub dpi_step: u32,
    /// True only when the onboard directory and at least one enabled profile sector
    /// passed a read-only CRC check. Onboard controls are hidden otherwise.
    pub onboard_usable: bool,
    pub button_count: u8,
    pub kind: Option<DeviceCategory>,
    pub features: Vec<(u16, u8)>,
}

impl LogitechDevice {
    fn feature(&self, id: u16) -> Option<u8> {
        self.features.iter().find(|(f, _)| *f == id).map(|(_, i)| *i)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BrandData {
    /// Human-readable backend name, for example "Logitech HID++ 2.0 · device 2".
    pub protocol: String,
    /// Real connection state text, for example "Connected (USB receiver, device 2)".
    pub connection: String,
    pub logitech: Option<LogitechDevice>,
    pub usage_page: u16,
    pub usage: u16,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
    pub hid_buttons: u16,
    pub led_output_len: u16,
    pub note: String,
}

fn hidpp_call(path: &str, device_index: u8, feature_index: u8, function: u8, params: &[u8; 16]) -> Result<[u8; 16], String> {
    let req = hidpp_long_request(device_index, feature_index, function, params);
    let report = platform::logitech_hidpp_exchange(path, &req)?;
    parse_hidpp_reply(&report, feature_index, function)
}

fn hidpp_get_feature(path: &str, device_index: u8, feature_id: u16) -> Result<u8, String> {
    let mut params = [0u8; 16];
    params[0] = (feature_id >> 8) as u8;
    params[1] = feature_id as u8;
    let reply = hidpp_call(path, device_index, 0, 0, &params)?;
    Ok(parse_feature_index(&reply))
}

fn hidpp_ping(path: &str, device_index: u8) -> Result<(), String> {
    let mut params = [0u8; 16];
    params[2] = 0x5A;
    let reply = hidpp_call(path, device_index, 0, 1, &params)?;
    let proto = reply[0];
    if proto == 0 || proto == 0x8F {
        return Err(format!("HID++ 1.0 device (protocol 0x{proto:02X}) is not supported by the HID++ 2.0 backend."));
    }
    if reply[2] != 0x5A {
        return Err("HID++ ping reply did not echo the ping byte.".into());
    }
    Ok(())
}

/// Probe one Logitech device `device_index` on a HID++ interface. Fills only values the device
/// actually answered. Returns Err when no HID++ 2.0 device answers at that index.
pub fn probe_logitech(path: &str, device_index: u8, receiver: bool, product_hint: &str) -> Result<LogitechDevice, String> {
    hidpp_ping(path, device_index)?;
    let mut out = LogitechDevice { device_index, receiver, ..Default::default() };
    let mut have = |id: u16| -> Option<u8> {
        match hidpp_get_feature(path, device_index, id) {
            Ok(idx) if idx != 0 => {
                out.features.push((id, idx));
                Some(idx)
            }
            _ => None,
        }
    };
    have(FEATURE_ROOT);
    have(FEATURE_FEATURE_SET);
    let fw = have(FEATURE_DEVICE_FW_VERSION);
    let name = have(FEATURE_DEVICE_NAME);
    let bat = have(FEATURE_BATTERY);
    let ubat = have(FEATURE_UNIFIED_BATTERY);
    let dpi = have(FEATURE_ADJUSTABLE_DPI);
    let rr = have(FEATURE_REPORT_RATE);
    let err = have(FEATURE_EXT_REPORT_RATE);
    let rgb = have(FEATURE_RGB_EFFECTS);
    let onboard = have(FEATURE_ONBOARD_PROFILES);
    let reprog = have(FEATURE_REPROG_CONTROLS);
    out.has_lighting_feature = rgb.is_some();

    if let Some(idx) = fw {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            let entities = r[0];
            if (1..=8).contains(&entities) {
                let mut p = [0u8; 16];
                p[0] = 0;
                if let Ok(info) = hidpp_call(path, device_index, idx, 1, &p) {
                    let prefix: String = info[1..4].iter().map(|b| if b.is_ascii_graphic() { *b as char } else { ' ' }).collect();
                    let prefix = prefix.trim();
                    let version = format!("{}.{}", bcd_pair(info[4]), bcd_pair(info[5]));
                    out.firmware = Some(if prefix.is_empty() { version } else { format!("{prefix} {version}") });
                }
            }
        }
    }
    if let Some(idx) = name {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            let len = r[0] as usize;
            if (1..=48).contains(&len) {
                let mut bytes = Vec::new();
                let mut offset = 0u8;
                while bytes.len() < len && offset < 48 {
                    let mut p = [0u8; 16];
                    p[0] = offset;
                    match hidpp_call(path, device_index, idx, 1, &p) {
                        Ok(chunk) => {
                            let take = (len - bytes.len()).min(16);
                            bytes.extend_from_slice(&chunk[..take]);
                            offset += 16;
                        }
                        Err(_) => break,
                    }
                }
                let s = String::from_utf8_lossy(&bytes).trim_matches(char::from(0)).trim().to_string();
                if !s.is_empty() {
                    out.name = Some(s);
                }
            }
        }
        let mut p = [0u8; 16];
        p[0] = 0;
        if let Ok(r) = hidpp_call(path, device_index, idx, 2, &p) {
            out.kind = match r[0] {
                0 => Some(DeviceCategory::Keyboard),
                3 => Some(DeviceCategory::Mouse),
                4 | 5 => Some(DeviceCategory::Mouse),
                7 => None, // receiver itself
                _ => None,
            };
        }
    }
    if let Some(idx) = ubat {
        let zeros = [0u8; 16];
        let mut p = [0u8; 16];
        p[0] = 0;
        let soc_supported = hidpp_call(path, device_index, idx, 0, &zeros).map(|r| r[1] & 0x02 != 0).unwrap_or(true);
        if soc_supported {
            if let Ok(r) = hidpp_call(path, device_index, idx, 1, &p) {
                out.battery = parse_battery_1004(&r);
            }
        }
        if out.battery.is_none() {
            if let Some(b) = bat {
                if let Ok(r) = hidpp_call(path, device_index, b, 0, &zeros) {
                    out.battery = parse_battery_1000(&r);
                }
            }
        }
    } else if let Some(idx) = bat {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            out.battery = parse_battery_1000(&r);
        }
    }
    if let Some(idx) = dpi {
        let zeros = [0u8; 16];
        if hidpp_call(path, device_index, idx, 0, &zeros).is_ok() {
            let mut p = [0u8; 16];
            p[0] = 0;
            if let Ok(r) = hidpp_call(path, device_index, idx, 2, &p) {
                if let Some(v) = parse_dpi_2201(&r) {
                    out.dpi = Some(v);
                    out.dpi_supported = true;
                }
            }
            if let Ok(r) = hidpp_call(path, device_index, idx, 1, &p) {
                if let Some(range) = parse_dpi_list_2201(&r) {
                    out.dpi_min = range.min;
                    out.dpi_max = range.max;
                    out.dpi_step = range.step;
                }
            }
        }
    }
    if let Some(idx) = err {
        let zeros = [0u8; 16];
        let mut mask = 0u8;
        if let Ok(r) = hidpp_call(path, device_index, idx, 1, &zeros) {
            mask = r[1];
        }
        let rates = parse_report_rate_mask_8061(mask);
        if !rates.is_empty() {
            out.polling_rates = rates;
            out.polling_feature = Some(FEATURE_EXT_REPORT_RATE);
            for conn in [1u8, 0u8] {
                let mut p = [0u8; 16];
                p[0] = conn;
                if let Ok(r) = hidpp_call(path, device_index, idx, 2, &p) {
                    if let Some(hz) = report_rate_enum_to_hz(r[0]) {
                        out.polling_hz = Some(hz);
                        break;
                    }
                }
            }
        }
    }
    if out.polling_rates.is_empty() {
        if let Some(idx) = rr {
            let zeros = [0u8; 16];
            if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
                let rates = parse_report_rate_mask_8060(&r);
                if !rates.is_empty() {
                    out.polling_rates = rates;
                    out.polling_feature = Some(FEATURE_REPORT_RATE);
                    let mut p = [0u8; 16];
                    p[0] = 0;
                    if let Ok(cur) = hidpp_call(path, device_index, idx, 1, &p) {
                        out.polling_hz = parse_report_rate_ms_8060(&cur);
                    }
                }
            }
        }
    }
    if let Some(idx) = onboard {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            out.onboard_profiles = r[3].min(16);
            let size = u16::from_be_bytes([r[7], r[8]]);
            out.onboard_sector_size = if size >= 16 { size } else { 0 };
        }
        if out.onboard_profiles > 0 {
            out.onboard_usable = onboard_profiles_verified(path, &out);
        }
    }
    if let Some(idx) = reprog {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            out.button_count = r[0];
        }
    }
    let _ = product_hint;
    Ok(out)
}

/// Set DPI on a Logitech device through ADJUSTABLE_DPI setSensorDpi (sensor 0).
pub fn logitech_set_dpi(path: &str, dev: &LogitechDevice, dpi: u32) -> Result<String, String> {
    let lo = if dev.dpi_min >= 50 { dev.dpi_min } else { 100 };
    let hi = if dev.dpi_max >= lo { dev.dpi_max } else { 50_000 };
    let dpi = dpi.clamp(lo, hi);
    let idx = hidpp_get_feature(path, dev.device_index, FEATURE_ADJUSTABLE_DPI)
        .map_err(|e| format!("ADJUSTABLE_DPI feature lookup failed: {e}"))?;
    if idx == 0 {
        return Err("This Logitech device has no ADJUSTABLE_DPI feature.".into());
    }
    let mut p = [0u8; 16];
    p[0] = 0;
    p[1] = (dpi >> 8) as u8;
    p[2] = dpi as u8;
    hidpp_call(path, dev.device_index, idx, 3, &p).map_err(|e| format!("HID++ setSensorDpi failed: {e}"))?;
    let mut q = [0u8; 16];
    q[0] = 0;
    let back = hidpp_call(path, dev.device_index, idx, 2, &q)?;
    let read = parse_dpi_2201(&back).ok_or_else(|| "DPI read-back returned an invalid value.".to_string())?;
    if (read as i64 - dpi as i64).abs() > 1 {
        return Err(format!("DPI read-back mismatch: read {read}, wrote {dpi}."));
    }
    Ok(format!("DPI {read} set and read back from the device."))
}

/// CRC-16/CCITT-FALSE (init 0xFFFF, polynomial 0x1021) used by Logitech onboard memory sectors.
pub fn onboard_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn onboard_feature(path: &str, dev: &LogitechDevice) -> Result<u8, String> {
    if dev.onboard_profiles == 0 {
        return Err("This Logitech device did not report the onboard profiles feature (0x8100).".into());
    }
    let idx = hidpp_get_feature(path, dev.device_index, FEATURE_ONBOARD_PROFILES)
        .map_err(|e| format!("ONBOARD_PROFILES feature lookup failed: {e}"))?;
    if idx == 0 {
        return Err("This Logitech device has no ONBOARD_PROFILES feature.".into());
    }
    Ok(idx)
}

fn onboard_read_sector(path: &str, dev: &LogitechDevice, sector: u16) -> Result<Vec<u8>, String> {
    let idx = onboard_feature(path, dev)?;
    let len = if dev.onboard_sector_size >= 16 { dev.onboard_sector_size } else { 255usize as u16 };
    let mut buf = vec![0u8; len as usize];
    let mut off: u16 = 0;
    while off < len {
        let ask = off.min(len - 16);
        let mut p = [0u8; 16];
        p[0] = 0;
        p[1] = (sector >> 8) as u8;
        p[2] = sector as u8;
        p[3] = (ask >> 8) as u8;
        p[4] = ask as u8;
        let r = hidpp_call(path, dev.device_index, idx, 5, &p).map_err(|e| format!("onboard memory read failed: {e}"))?;
        if r.len() < 16 {
            return Err("onboard memory read returned fewer than 16 bytes.".into());
        }
        buf[ask as usize..ask as usize + 16].copy_from_slice(&r[..16]);
        if ask + 16 >= len {
            break;
        }
        off = off.saturating_add(16);
    }
    Ok(buf)
}

fn onboard_write_sector(path: &str, dev: &LogitechDevice, sector: u16, data: &[u8]) -> Result<(), String> {
    let idx = onboard_feature(path, dev)?;
    let len = data.len() as u16;
    let mut p = [0u8; 16];
    p[0] = 0;
    p[1] = (sector >> 8) as u8;
    p[2] = sector as u8;
    p[3] = 0;
    p[4] = 0;
    p[5] = (len >> 8) as u8;
    p[6] = len as u8;
    hidpp_call(path, dev.device_index, idx, 6, &p).map_err(|e| format!("onboard write start failed: {e}"))?;
    let mut off = 0usize;
    while off < data.len() {
        let mut chunk = [0u8; 16];
        let take = (data.len() - off).min(16);
        chunk[..take].copy_from_slice(&data[off..off + take]);
        hidpp_call(path, dev.device_index, idx, 7, &chunk).map_err(|e| format!("onboard write data failed at offset {off}: {e}"))?;
        off += 16;
    }
    let zeros = [0u8; 16];
    hidpp_call(path, dev.device_index, idx, 8, &zeros).map_err(|e| format!("onboard write end failed: {e}"))?;
    Ok(())
}

/// Read-only safety check: read the directory and confirm at least one enabled profile sector
/// passes the CRC check. Onboard controls are shown and onboard mode is allowed only then.
fn onboard_profiles_verified(path: &str, dev: &LogitechDevice) -> bool {
    if dev.onboard_profiles == 0 {
        return false;
    }
    let Ok(dir) = onboard_read_sector(path, dev, 0) else {
        return false;
    };
    let mut seen: Vec<u16> = Vec::new();
    for i in 0..dev.onboard_profiles as usize {
        let o = i * 4;
        if o + 4 > dir.len() {
            break;
        }
        let sector = u16::from_be_bytes([dir[o], dir[o + 1]]);
        let enabled = dir[o + 2] != 0;
        if !enabled || sector == 0 || seen.contains(&sector) {
            continue;
        }
        seen.push(sector);
        if let Ok(sec) = onboard_read_sector(path, dev, sector) {
            let len = sec.len();
            if len >= 16 {
                let stored = u16::from_be_bytes([sec[len - 2], sec[len - 1]]);
                if stored == onboard_crc16(&sec[..len - 2]) {
                    return true;
                }
            }
        }
    }
    false
}

/// Read the sector directory (sector 0) and return (profile number 1..N, sector, enabled).
pub fn logitech_onboard_directory(path: &str, dev: &LogitechDevice) -> Result<Vec<(u8, u16, bool)>, String> {
    let dir = onboard_read_sector(path, dev, 0)?;
    let mut out = Vec::new();
    for i in 0..dev.onboard_profiles {
        let o = (i as usize) * 4;
        if o + 4 > dir.len() {
            break;
        }
        let sector = u16::from_be_bytes([dir[o], dir[o + 1]]);
        let enabled = dir[o + 2] != 0;
        out.push((i + 1, sector, enabled));
    }
    Ok(out)
}

/// Set the onboard mode: true = onboard (1), false = host/software mode (2). Verifies with GetOnboardMode.
pub fn logitech_set_onboard_mode(path: &str, dev: &LogitechDevice, onboard: bool) -> Result<String, String> {
    let idx = onboard_feature(path, dev)?;
    let mut p = [0u8; 16];
    p[0] = if onboard { 1 } else { 2 };
    hidpp_call(path, dev.device_index, idx, 1, &p).map_err(|e| format!("setOnboardMode failed: {e}"))?;
    let mut q = [0u8; 16];
    q[0] = 0;
    let r = hidpp_call(path, dev.device_index, idx, 2, &q).map_err(|e| format!("getOnboardMode failed: {e}"))?;
    let mode = r[0];
    let want = if onboard { 1 } else { 2 };
    if mode != want {
        return Err(format!("onboard mode read-back mismatch: read {mode}, wanted {want}."));
    }
    Ok(if onboard { "Onboard mode is ON: settings stay on the device with Synapsis closed.".into() } else { "Software mode is ON: the device follows Synapsis live settings.".into() })
}

/// Switch the device to an onboard profile sector (0x8100 SetCurrentProfile).
pub fn logitech_set_current_profile(path: &str, dev: &LogitechDevice, sector: u16) -> Result<String, String> {
    let idx = onboard_feature(path, dev)?;
    let mut p = [0u8; 16];
    p[0] = (sector >> 8) as u8;
    p[1] = sector as u8;
    hidpp_call(path, dev.device_index, idx, 3, &p).map_err(|e| format!("setCurrentProfile failed: {e}"))?;
    Ok(format!("Profile sector 0x{sector:04X} is active on the device."))
}

/// Write DPI stages, the active DPI stage and polling rate into one initialized onboard profile.
/// Buttons and lighting are written only when the device exposes controls for them, which the
/// current Logitech probe does not report. Reads the sector first and verifies the write-back.
pub fn logitech_write_onboard_profile(path: &str, dev: &LogitechDevice, profile: u8, settings: &crate::core::model::DeviceSettings) -> Result<String, String> {
    let _ = onboard_feature(path, dev)?;
    let dir = logitech_onboard_directory(path, dev)?;
    let (_, sector, enabled) = dir
        .iter()
        .find(|(n, _, _)| *n == profile.clamp(1, dev.onboard_profiles.max(1)))
        .copied()
        .ok_or_else(|| format!("Onboard profile {profile} does not exist on this device."))?;
    if sector == 0 || !enabled {
        return Err(format!("Onboard profile {profile} is not initialized on the device (disabled or empty directory entry). Open Logitech G HUB once to create the onboard profiles, then try again. Synapsis does not invent a profile layout."));
    }
    let mut buf = onboard_read_sector(path, dev, sector)?;
    let len = buf.len();
    if len < 16 {
        return Err("Onboard sector is too small.".into());
    }
    let stored = u16::from_be_bytes([buf[len - 2], buf[len - 1]]);
    let calc = onboard_crc16(&buf[..len - 2]);
    if stored != calc {
        return Err(format!("Onboard profile {profile} (sector 0x{sector:04X}) has an invalid CRC (stored 0x{stored:04X}, calculated 0x{calc:04X}). Synapsis will not overwrite it."));
    }
    // Byte 0: report rate period in ms. Byte 1: default DPI index. Bytes 3..12: five DPI stages LE.
    match settings.performance.polling_rate {
        1000 => buf[0] = 1,
        500 => buf[0] = 2,
        250 => buf[0] = 4,
        125 => buf[0] = 8,
        _ => {}
    }
    buf[1] = settings.performance.active_dpi_stage.min(4) as u8;
    for i in 0..5usize {
        let dpi = settings.performance.dpi_stages.get(i).copied().unwrap_or_else(|| *settings.performance.dpi_stages.last().unwrap_or(&1600)).clamp(100, 32000) as u16;
        buf[3 + i * 2] = dpi as u8;
        buf[4 + i * 2] = (dpi >> 8) as u8;
    }
    let crc = onboard_crc16(&buf[..len - 2]);
    buf[len - 2] = (crc >> 8) as u8;
    buf[len - 1] = crc as u8;
    onboard_write_sector(path, dev, sector, &buf)?;
    let back = onboard_read_sector(path, dev, sector)?;
    if back.len() != len || back != buf {
        return Err(format!("Onboard profile {profile} read-back does not match the written data."));
    }
    let back_crc = u16::from_be_bytes([back[len - 2], back[len - 1]]);
    if back_crc != onboard_crc16(&back[..len - 2]) {
        return Err(format!("Onboard profile {profile} read-back CRC is invalid."));
    }
    Ok(format!("Onboard profile {profile} written and verified: DPI stages, active stage and polling rate stored in sector 0x{sector:04X}."))
}

/// Apply onboard or software mode for a Logitech device. In onboard mode the current settings are
/// first written into the selected profile (when `write_profile`), then the profile is made
/// current and onboard mode is enabled and verified.
pub fn logitech_apply_onboard(path: &str, dev: &LogitechDevice, settings: &crate::core::model::DeviceSettings, write_profile: bool) -> Result<String, String> {
    if !settings.onboard_mode {
        return logitech_set_onboard_mode(path, dev, false);
    }
    if !dev.onboard_usable {
        return Err("Onboard memory on this device did not pass the read-only profile CRC check, so onboard mode is disabled. Open Logitech G HUB once to initialize the onboard profiles, then rescan.".into());
    }
    let profile = settings.onboard_profile.clamp(1, dev.onboard_profiles.max(1));
    let mut msgs: Vec<String> = Vec::new();
    if write_profile {
        msgs.push(logitech_write_onboard_profile(path, dev, profile, settings)?);
    }
    let dir = logitech_onboard_directory(path, dev)?;
    let sector = dir.iter().find(|(n, _, _)| *n == profile).map(|(_, s, _)| *s).unwrap_or(profile as u16);
    if sector == 0 {
        return Err(format!("Onboard profile {profile} has no sector assigned."));
    }
    msgs.push(logitech_set_current_profile(path, dev, sector)?);
    msgs.push(logitech_set_onboard_mode(path, dev, true)?);
    Ok(msgs.join(" "))
}

/// Set report rate in Hz on a Logitech device through 0x8060 or 0x8061.
pub fn logitech_set_polling(path: &str, dev: &LogitechDevice, hz: u16) -> Result<String, String> {
    let mut p = [0u8; 16];
    let (idx, read_idx, read_param) = if dev.polling_feature == Some(FEATURE_EXT_REPORT_RATE) {
        let idx = hidpp_get_feature(path, dev.device_index, FEATURE_EXT_REPORT_RATE)
            .map_err(|e| format!("extended report rate feature lookup failed: {e}"))?;
        if idx == 0 {
            return Err("This Logitech device has no extended report rate feature.".into());
        }
        let code = hz_to_report_rate_enum(hz).ok_or_else(|| format!("{hz} Hz is not a Logitech extended report rate."))?;
        p[0] = code;
        hidpp_call(path, dev.device_index, idx, 3, &p).map_err(|e| format!("HID++ setReportRate failed: {e}"))?;
        let mut q = [0u8; 16];
        q[0] = 1; // gaming wireless connection type query; falls back to wired below
        let mut back = hidpp_call(path, dev.device_index, idx, 2, &q)?;
        if report_rate_enum_to_hz(back[0]).is_none() {
            q[0] = 0;
            back = hidpp_call(path, dev.device_index, idx, 2, &q)?;
        }
        let read = report_rate_enum_to_hz(back[0]).ok_or_else(|| "Report rate read-back returned an invalid value.".to_string())?;
        if read != hz {
            return Err(format!("Report rate read-back mismatch: read {read} Hz, wrote {hz} Hz."));
        }
        return Ok(format!("Report rate {read} Hz set and read back from the device."));
    } else {
        let idx = hidpp_get_feature(path, dev.device_index, FEATURE_REPORT_RATE)
            .map_err(|e| format!("report rate feature lookup failed: {e}"))?;
        if idx == 0 {
            return Err("This Logitech device has no report rate feature.".into());
        }
        let ms = 1000 / hz.max(1);
        if !(1..=8).contains(&ms) {
            return Err(format!("{hz} Hz is not a report rate this device can use."));
        }
        p[0] = ms as u8;
        hidpp_call(path, dev.device_index, idx, 2, &p).map_err(|e| format!("HID++ setReportRate failed: {e}"))?;
        let zeros = [0u8; 16];
        let back = hidpp_call(path, dev.device_index, idx, 1, &zeros)?;
        let read = parse_report_rate_ms_8060(&back).ok_or_else(|| "Report rate read-back returned an invalid value.".to_string())?;
        if read != hz {
            return Err(format!("Report rate read-back mismatch: read {read} Hz, wrote {hz} Hz."));
        }
        (idx, 0, 0)
    };
    let _ = (read_idx, read_param);
    let _ = idx;
    Ok("Report rate set.".into())
}

// ---------------------------------------------------------------------------
// Specs and capability detection
// ---------------------------------------------------------------------------

fn split_words(name: &str) -> String {
    name.trim().to_string()
}

pub fn logitech_name(dev: &LogitechDevice, product_hint: &str) -> String {
    if let Some(n) = &dev.name {
        if !n.trim().is_empty() {
            return split_words(n);
        }
    }
    let p = product_hint.trim();
    if !p.is_empty() && !p.eq_ignore_ascii_case("HID-compliant device") && !p.eq_ignore_ascii_case("USB Input Device") {
        return p.to_string();
    }
    let kind = dev.kind.map(|k| k.label()).unwrap_or("device");
    format!("Logitech {kind}")
}

/// Build a capability-driven spec from real HID++ probe answers. No guessed controls.
pub fn logitech_spec(dev: &LogitechDevice, product_hint: &str) -> DeviceSpec {
    let category = dev
        .kind
        .or_else(|| {
            let n = format!("{} {}", product_hint, dev.name.clone().unwrap_or_default()).to_ascii_lowercase();
            if n.contains("keyboard") || n.contains(" k3") || n.contains(" k4") || n.contains(" k8") || n.contains(" k6") || n.contains(" k5") {
                Some(DeviceCategory::Keyboard)
            } else if n.contains("mouse") || n.contains("mx ") || n.contains("g pro") || n.contains("g5") || n.contains("g7") || n.contains("g9") {
                Some(DeviceCategory::Mouse)
            } else {
                None
            }
        })
        .unwrap_or(DeviceCategory::Other);
    let mut caps = Capabilities {
        lighting: false,
        per_key: false,
        zones: 0,
        dpi: dev.dpi_supported,
        polling_rates: dev.polling_rates.clone(),
        remap: false,
        macros: false,
        game_mode: false,
        hypershift: false,
        rapid_trigger: false,
        analog: false,
        onboard_profiles: dev.onboard_profiles,
        audio: false,
        spatial_audio: false,
        haptics: false,
        microphone: false,
        battery: dev.battery.is_some(),
        wireless: dev.receiver,
        scroll_wheel: category == DeviceCategory::Mouse,
        calibration: false,
        standard_leds: false,
        buttons: dev.button_count,
    };
    if !dev.dpi_supported {
        caps.dpi = false;
    }
    DeviceSpec {
        pid: 0,
        name: logitech_name(dev, product_hint),
        category,
        layout: match category {
            DeviceCategory::Mouse => LayoutKind::Mouse,
            DeviceCategory::Keyboard => LayoutKind::Keyboard,
            _ => LayoutKind::Generic,
        },
        capabilities: caps,
        catalog_source: "Logitech HID++ 2.0 probe".into(),
        brand: Brand::Logitech,
        vendor_id: LOGITECH_VENDOR_ID,
    }
}

/// RedDragon device spec from the real HID caps only. Standard keyboard LED output report is
/// offered only when the descriptor exposes a one-byte output report on a keyboard collection.
pub fn reddragon_spec(iface: &HidInterface, caps: Option<HidCaps>, product_override: Option<&str>) -> (DeviceSpec, BrandData) {
    let product = product_override.map(|s| s.to_string()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| iface.product.clone());
    let lower = format!("{} {} {}", product, iface.product, iface.manufacturer).to_ascii_lowercase();
    let (page, usage, in_len, out_len, feat_len, buttons) = match caps {
        Some(c) => (c.usage_page, c.usage, c.input_report_len, c.output_report_len, c.feature_report_len, c.buttons),
        None => (iface.usage_page, iface.usage, iface.input_report_len, iface.output_report_len, iface.feature_report_len, 0),
    };
    // When the report descriptor answers, its top-level usage decides the device type.
    // Product names are used only when no usage page is available (for example a snapshot).
    let usage_known = page != 0;
    let is_keyboard = if usage_known { page == 0x01 && usage == 0x06 } else { lower.contains("keyboard") || lower.contains("gaming kb") || lower.contains(" k552") || lower.contains(" k556") || lower.contains(" k617") || lower.contains("kumara") };
    let is_mouse = if usage_known { page == 0x01 && usage == 0x02 } else { lower.contains("mouse") || lower.contains(" cobra") || lower.contains("m711") || lower.contains(" impact") || lower.contains(" invader") };
    let category = if is_keyboard {
        DeviceCategory::Keyboard
    } else if is_mouse {
        DeviceCategory::Mouse
    } else {
        DeviceCategory::Other
    };
    let led_report = category == DeviceCategory::Keyboard && out_len == 1;
    let mut caps_out = Capabilities {
        lighting: false,
        per_key: false,
        zones: 0,
        dpi: false,
        polling_rates: Vec::new(),
        remap: false,
        macros: false,
        game_mode: false,
        hypershift: false,
        rapid_trigger: false,
        analog: false,
        onboard_profiles: 0,
        audio: false,
        spatial_audio: false,
        haptics: false,
        microphone: false,
        battery: false,
        wireless: false,
        scroll_wheel: category == DeviceCategory::Mouse,
        calibration: false,
        standard_leds: led_report,
        buttons: buttons.min(u8::MAX as u16) as u8,
    };
    if category == DeviceCategory::Other {
        caps_out.scroll_wheel = false;
    }
    caps_out.onboard_profiles = 0;
    let name = if product.trim().is_empty() { "RedDragon HID device".to_string() } else { product.trim().to_string() };
    let spec = DeviceSpec {
        pid: iface.product_id,
        name,
        category,
        layout: match category {
            DeviceCategory::Keyboard => LayoutKind::Keyboard,
            DeviceCategory::Mouse => LayoutKind::Mouse,
            _ => LayoutKind::Generic,
        },
        capabilities: caps_out,
        catalog_source: "Standard USB HID descriptor (RedDragon)".into(),
        brand: Brand::RedDragon,
        vendor_id: iface.vendor_id,
    };
    let data = BrandData {
        protocol: "Standard USB HID".into(),
        connection: "Connected (USB HID)".into(),
        logitech: None,
        usage_page: page,
        usage,
        input_report_len: in_len,
        output_report_len: out_len,
        feature_report_len: feat_len,
        hid_buttons: buttons,
        led_output_len: if led_report { out_len } else { 0 },
        note: if led_report {
            "Standard HID keyboard LED output report (Num Lock, Caps Lock, Scroll Lock). The device exposes no standard-HID RGB lighting control.".into()
        } else if category == DeviceCategory::Mouse {
            "Standard HID mouse: buttons and movement only. No vendor RGB/DPI protocol was verified for this device, so no extra controls are shown.".into()
        } else {
            "Standard HID device. Only the capabilities in the report descriptor are shown.".into()
        },
    };
    (spec, data)
}

/// One non-Razer device found by the live HID scan and its brand backend.
#[derive(Clone, Debug)]
pub struct BrandScanResult {
    pub key: String,
    pub spec: DeviceSpec,
    pub data: BrandData,
    pub interfaces: Vec<String>,
    pub selected_interface: usize,
    pub battery: Option<(u8, bool)>,
    pub firmware: Option<String>,
}

fn logitech_key(pid: u16, receiver: bool, index: u8) -> String {
    if receiver {
        format!("det-046D-{pid:04X}-{index}")
    } else {
        format!("det-046D-{pid:04X}")
    }
}

/// Scan all supported non-Razer interfaces (read-only enumeration results). Logitech devices
/// are probed with real HID++ 2.0 requests when the live transport is available; RedDragon
/// devices use only their real HID descriptor caps. `active_probe` is false under the HID
/// snapshot check hook, where device paths are not real handles.
pub fn scan_brand_devices(interfaces: &[HidInterface], active_probe: bool) -> Vec<BrandScanResult> {
    let filtered: Vec<HidInterface> = interfaces.iter().filter(|i| !is_ignored_interface(i)).cloned().collect();
    let interfaces: &[HidInterface] = &filtered;
    let mut out: Vec<BrandScanResult> = Vec::new();
    let group_paths = |group: &[&HidInterface]| -> Vec<String> { group.iter().map(|i| i.device_path.clone()).collect() };

    // ---- Logitech HID++ -------------------------------------------------
    let mut logi_pids: Vec<u16> = interfaces
        .iter()
        .filter(|i| i.vendor_id == LOGITECH_VENDOR_ID && i.vendor_id != 0 && i.product_id != 0)
        .map(|i| i.product_id)
        .collect();
    logi_pids.sort_unstable();
    logi_pids.dedup();
    for pid in logi_pids {
        let group: Vec<&HidInterface> = interfaces.iter().filter(|i| i.vendor_id == LOGITECH_VENDOR_ID && i.product_id == pid).collect();
        let product_hint = group.iter().map(|i| i.product.as_str()).find(|p| !p.trim().is_empty()).unwrap_or("");
        let mut candidates: Vec<&HidInterface> = group
            .iter()
            .copied()
            .filter(|i| logitech_interface_score(i) > 0 || i.usage_page == 0x01)
            .collect();
        candidates.sort_by_key(|i| std::cmp::Reverse(logitech_interface_score(i)));
        let receiver = is_logitech_receiver(pid);
        if receiver {
            if !active_probe {
                continue;
            }
            let mut found_any = false;
            'slots: for idx in 1u8..=6 {
                for iface in &candidates {
                    if let Ok(mut dev) = probe_logitech(&iface.device_path, idx, true, product_hint) {
                        let mut spec = logitech_spec(&dev, product_hint);
                        spec.pid = pid;
                        spec.catalog_source = format!("Logitech HID++ 2.0 probe (receiver 0x{pid:04X}, device {idx})");
                        let data = BrandData {
                            protocol: format!("Logitech HID++ 2.0 · receiver 0x{pid:04X} · device index {idx}"),
                            connection: format!("Connected (Logitech USB receiver 0x{pid:04X}, device {idx})"),
                            logitech: Some(dev.clone()),
                            usage_page: iface.usage_page,
                            usage: iface.usage,
                            input_report_len: iface.input_report_len,
                            output_report_len: iface.output_report_len,
                            feature_report_len: iface.feature_report_len,
                            hid_buttons: 0,
                            led_output_len: 0,
                            note: "Controls appear only for features the device answered. Paired device names, battery, DPI and report rate come from HID++ 2.0 replies.".into(),
                        };
                        dev.receiver = true;
                        let all_paths = group_paths(&group);
                        let selected = all_paths.iter().position(|p| p == &iface.device_path).unwrap_or(0);
                        out.push(BrandScanResult {
                            key: logitech_key(pid, true, idx),
                            spec,
                            data,
                            interfaces: all_paths,
                            selected_interface: selected,
                            battery: dev.battery,
                            firmware: dev.firmware.clone(),
                        });
                        found_any = true;
                        let _ = found_any;
                        break 'slots; // one interface path answers for this slot; move to next slot
                    }
                }
            }
        } else {
            let mut probed: Option<(LogitechDevice, &HidInterface)> = None;
            if active_probe {
                for iface in &candidates {
                    if let Ok(dev) = probe_logitech(&iface.device_path, 0xFF, false, product_hint) {
                        probed = Some((dev, iface));
                        break;
                    }
                }
            }
            let primary = candidates.first().copied();
            if let Some((dev, iface)) = probed {
                let mut spec = logitech_spec(&dev, product_hint);
                spec.pid = pid;
                spec.catalog_source = "Logitech HID++ 2.0 probe (direct device)".into();
                let data = BrandData {
                    protocol: "Logitech HID++ 2.0 · device index 0xFF".into(),
                    connection: "Connected (USB cable, Logitech HID++)".into(),
                    logitech: Some(dev.clone()),
                    usage_page: iface.usage_page,
                    usage: iface.usage,
                    input_report_len: iface.input_report_len,
                    output_report_len: iface.output_report_len,
                    feature_report_len: iface.feature_report_len,
                    hid_buttons: 0,
                    led_output_len: 0,
                    note: "Controls appear only for features the device answered.".into(),
                };
                let all_paths = group_paths(&group);
                let selected = all_paths.iter().position(|p| p == &iface.device_path).unwrap_or(0);
                out.push(BrandScanResult {
                    key: logitech_key(pid, false, 0xFF),
                    spec,
                    data,
                    interfaces: all_paths,
                    selected_interface: selected,
                    battery: dev.battery,
                    firmware: dev.firmware.clone(),
                });
            } else if let Some(iface) = primary {
                // Basic HID fallback: list the real Logitech device (Info only) when no HID++
                // 2.0 answer came back or probing is disabled (check hook).
                let lower = format!("{} {}", product_hint, iface.product).to_ascii_lowercase();
                let is_kb = (iface.usage_page == 0x01 && iface.usage == 0x06) || lower.contains("keyboard");
                let is_mouse = (iface.usage_page == 0x01 && iface.usage == 0x02) || lower.contains("mouse");
                if is_kb || is_mouse {
                    let category = if is_kb { DeviceCategory::Keyboard } else { DeviceCategory::Mouse };
                    let name = if product_hint.trim().is_empty() { "Logitech HID device".into() } else { product_hint.trim().to_string() };
                    let spec = DeviceSpec {
                        pid,
                        name,
                        category,
                        layout: if is_kb { LayoutKind::Keyboard } else { LayoutKind::Mouse },
                        capabilities: Capabilities { lighting: false, zones: 0, onboard_profiles: 0, scroll_wheel: is_mouse, ..Capabilities::default() },
                        catalog_source: "Standard USB HID (Logitech HID++ 2.0 did not answer)".into(),
                        brand: Brand::Logitech,
                        vendor_id: LOGITECH_VENDOR_ID,
                    };
                    let data = BrandData {
                        protocol: "Standard USB HID (HID++ 2.0 not available on this interface)".into(),
                        connection: "Connected (USB HID)".into(),
                        logitech: None,
                        usage_page: iface.usage_page,
                        usage: iface.usage,
                        input_report_len: iface.input_report_len,
                        output_report_len: iface.output_report_len,
                        feature_report_len: iface.feature_report_len,
                        hid_buttons: 0,
                        led_output_len: 0,
                        note: "This interface did not answer HID++ 2.0 feature discovery, so only basic device information is shown.".into(),
                    };
                    let all_paths = group_paths(&group);
                    let selected = all_paths.iter().position(|p| p == &iface.device_path).unwrap_or(0);
                    out.push(BrandScanResult {
                        key: logitech_key(pid, false, 0xFF),
                        spec,
                        data,
                        interfaces: all_paths,
                        selected_interface: selected,
                        battery: None,
                        firmware: None,
                    });
                }
            }
        }
    }

    // ---- RedDragon standard USB HID ------------------------------------
    let mut rd_keys: Vec<(u16, u16)> = Vec::new();
    for iface in interfaces {
        if iface.vendor_id == LOGITECH_VENDOR_ID || iface.vendor_id == 0x1532 || iface.vendor_id == 0x068E || iface.vendor_id == 0 {
            continue;
        }
        if !is_reddragon(iface.vendor_id, iface.product_id, &iface.product, &iface.manufacturer) {
            continue;
        }
        let pair = (iface.vendor_id, iface.product_id);
        if !rd_keys.contains(&pair) {
            rd_keys.push(pair);
        }
    }
    for (vid, pid) in rd_keys {
        let group: Vec<&HidInterface> = interfaces.iter().filter(|i| i.vendor_id == vid && i.product_id == pid && is_reddragon(i.vendor_id, i.product_id, &i.product, &i.manufacturer)).collect();
        if group.is_empty() {
            continue;
        }
        let is_kb_usage = |i: &&HidInterface| i.usage_page == 0x01 && i.usage == 0x06;
        let is_mouse_usage = |i: &&HidInterface| i.usage_page == 0x01 && i.usage == 0x02;
        let primary = group
            .iter()
            .copied()
            .find(is_kb_usage)
            .or_else(|| group.iter().copied().find(is_mouse_usage))
            .unwrap_or(group[0]);
        let caps = platform::hid_caps(&primary.device_path);
        let product_override = group
            .iter()
            .map(|i| i.product.trim())
            .find(|p| p.to_ascii_lowercase().contains("redragon"))
            .or_else(|| group.iter().map(|i| i.product.trim()).find(|p| !p.is_empty() && !p.to_ascii_lowercase().starts_with("hid-compliant") && !p.to_ascii_lowercase().starts_with("usb input")));
        let (spec, mut data) = reddragon_spec(primary, caps, product_override);
        let lower = format!("{} {}", primary.product, primary.manufacturer).to_ascii_lowercase();
        if spec.category == DeviceCategory::Other && !lower.contains("redragon") {
            continue;
        }
        if let Some(c) = caps {
            data.hid_buttons = c.buttons;
            data.usage_page = c.usage_page;
            data.usage = c.usage;
            data.input_report_len = c.input_report_len;
            data.output_report_len = c.output_report_len;
            data.feature_report_len = c.feature_report_len;
            if let Some(ref mut d) = data.note.is_empty().then_some(&mut data) { let _ = d; }
        }
        let paths: Vec<String> = group.iter().map(|i| i.device_path.clone()).collect();
        let selected = paths.iter().position(|p| p == &primary.device_path).unwrap_or(0);
        out.push(BrandScanResult {
            key: format!("det-{vid:04X}-{pid:04X}"),
            spec,
            data,
            interfaces: paths,
            selected_interface: selected,
            battery: None,
            firmware: None,
        });
    }
    out
}

/// Write the standard HID keyboard LED output report (bit 0 Num Lock, bit 1 Caps Lock,
/// bit 2 Scroll Lock) to a RedDragon keyboard.
pub fn write_standard_leds(path: &str, vid: u16, led_byte: u8) -> Result<String, String> {
    platform::hid_send_output_report(path, REDDRAGON_VENDOR_IDS, &[led_byte & 0x07])?;
    Ok(format!(
        "Standard keyboard LED report 0x{:02X} sent (Num Lock {}, Caps Lock {}, Scroll Lock {}).",
        led_byte & 0x07,
        if led_byte & 1 != 0 { "on" } else { "off" },
        if led_byte & 2 != 0 { "on" } else { "off" },
        if led_byte & 4 != 0 { "on" } else { "off" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_frames_and_parsers_follow_the_spec() {
        let mut p = [0u8; 16];
        p[0] = 0x22;
        p[1] = 0x01;
        let req = hidpp_long_request(2, 0, 0, &p);
        assert_eq!(&req[..5], &[0x11, 0x02, 0x00, 0x01, 0x22]);
        let mut rep = [0u8; 20];
        rep[0] = 0x11;
        rep[1] = 0x02;
        rep[2] = 0x05;
        rep[3] = 0x31;
        rep[4] = 0x2A;
        let out = parse_hidpp_reply(&rep, 5, 3).unwrap();
        assert_eq!(out[0], 0x2A);
        rep[2] = 0xFF;
        rep[4] = 0x05;
        rep[5] = 0x31;
        rep[6] = 0x07;
        let err = parse_hidpp_reply(&rep, 5, 3).unwrap_err();
        assert!(err.contains("0x07"), "{err}");
    }

    #[test]
    fn feature_index_and_dpi_battery_parsing() {
        let mut r = [0u8; 16];
        r[0] = 0x0B;
        assert_eq!(parse_feature_index(&r), 0x0B);
        r = [0u8; 16];
        r[1] = 0x0C;
        r[2] = 0x80; // 3200 DPI
        assert_eq!(parse_dpi_2201(&r), Some(3200));
        r[1] = 0;
        r[2] = 10;
        assert_eq!(parse_dpi_2201(&r), None);
        let mut b = [0u8; 16];
        b[0] = 64;
        b[2] = 1;
        assert_eq!(parse_battery_1000(&b), Some((64, true)));
        let mut u = [0u8; 16];
        u[0] = 0;
        u[1] = 4;
        u[2] = 0;
        assert_eq!(parse_battery_1004(&u), Some((70, false)));
        u[1] = 0;
        assert_eq!(parse_battery_1004(&u), None);
    }

    #[test]
    fn report_rate_masks_map_to_real_rates() {
        let mut r = [0u8; 16];
        r[0] = 0b0000_0101; // 1 ms and 3 ms
        assert_eq!(parse_report_rate_mask_8060(&r), vec![333, 1000]);
        assert_eq!(parse_report_rate_mask_8061(0b0000_1011), vec![125, 250, 1000]);
        assert_eq!(hz_to_report_rate_enum(8000), Some(6));
        assert_eq!(report_rate_enum_to_hz(3), Some(1000));
        assert_eq!(report_rate_enum_to_hz(9), None);
        r[0] = 2;
        assert_eq!(parse_report_rate_ms_8060(&r), Some(500));
    }

    #[test]
    fn brand_detection_uses_real_vendor_ids_and_names() {
        assert_eq!(detect_brand(0x1532, 0x056B, "", ""), Some(Brand::Razer));
        assert_eq!(detect_brand(0x046D, 0xC52B, "", ""), Some(Brand::Logitech));
        assert_eq!(detect_brand(0x258A, 0x002A, "Gaming KB", ""), Some(Brand::RedDragon));
        assert_eq!(detect_brand(0x04D9, 0xFC30, "Gaming Mouse", ""), Some(Brand::RedDragon));
        assert_eq!(detect_brand(0x1234, 0x0001, "Other", ""), None);
        assert!(is_logitech_receiver(0xC52B));
        assert!(!is_logitech_receiver(0xC548 + 1));
    }

    #[test]
    fn logitech_caps_show_only_what_the_probe_found() {
        let mut dev = LogitechDevice::default();
        dev.name = Some("MX Master 3S".into());
        dev.kind = Some(DeviceCategory::Mouse);
        dev.dpi = Some(8000);
        dev.dpi_supported = true;
        dev.polling_rates = vec![125, 250, 500, 1000];
        dev.battery = Some((80, false));
        dev.has_lighting_feature = true;
        dev.receiver = true;
        let spec = logitech_spec(&dev, "");
        assert_eq!(spec.brand, Brand::Logitech);
        assert_eq!(spec.vendor_id, 0x046D);
        assert_eq!(spec.name, "MX Master 3S");
        assert!(spec.capabilities.dpi);
        assert!(spec.capabilities.battery);
        assert!(!spec.capabilities.lighting, "unverified RGB is not exposed as a control");
        assert!(spec.capabilities.remap == false && spec.capabilities.audio == false);
        assert_eq!(spec.capabilities.polling_rates, vec![125, 250, 500, 1000]);
    }

    #[test]
    fn reddragon_keyboard_gets_only_the_real_standard_led_report() {
        let mut iface = HidInterface::default();
        iface.vendor_id = 0x258A;
        iface.product_id = 0x002A;
        iface.product = "Gaming KB".into();
        let caps = HidCaps { usage_page: 1, usage: 6, input_report_len: 9, output_report_len: 1, feature_report_len: 0, buttons: 6 };
        let (spec, data) = reddragon_spec(&iface, Some(caps), Some("Redragon K552"));
        assert_eq!(spec.brand, Brand::RedDragon);
        assert_eq!(spec.name, "Redragon K552");
        assert_eq!(spec.category, DeviceCategory::Keyboard);
        assert!(spec.capabilities.standard_leds);
        assert!(!spec.capabilities.lighting);
        assert_eq!(data.led_output_len, 1);
        // A mouse has no standard LED output report and no fake RGB controls.
        let mouse_caps = HidCaps { usage_page: 1, usage: 2, input_report_len: 8, output_report_len: 1, feature_report_len: 0, buttons: 8 };
        let (mouse, mdata) = reddragon_spec(&iface, Some(mouse_caps), Some("Redragon M711"));
        assert_eq!(mouse.category, DeviceCategory::Mouse);
        assert!(!mouse.capabilities.standard_leds);
        assert!(!mouse.capabilities.lighting && !mouse.capabilities.dpi);
        assert_eq!(mdata.led_output_len, 0);
    }

    #[test]
    fn dpi_list_parses_g502_hero_range_from_device_reply() {
        let mut reply = [0u8; 16];
        reply[..7].copy_from_slice(&[0x00, 0x00, 0x64, 0xE0, 0x32, 0x64, 0x00]);
        assert_eq!(
            parse_dpi_list_2201(&reply),
            Some(DpiRange { min: 100, max: 25_600, step: 50 })
        );
        // Plain discrete list without a range marker.
        let mut discrete = [0u8; 16];
        discrete[..7].copy_from_slice(&[0x00, 0x01, 0x90, 0x03, 0x20, 0x06, 0x40]);
        assert_eq!(
            parse_dpi_list_2201(&discrete),
            Some(DpiRange { min: 400, max: 1600, step: 400 })
        );
        assert_eq!(parse_dpi_list_2201(&[0u8; 16]), None);
    }

    #[test]
    fn logitech_ghub_virtual_endpoints_are_ignored() {
        assert!(is_logitech_virtual(0xC231, "HID-compliant mouse", ""));
        assert!(is_logitech_virtual(0xC232, "HID Keyboard Device", ""));
        assert!(is_logitech_virtual(0xC08B, "Logitech G HUB Virtual Mouse", ""));
        assert!(is_logitech_virtual(0xC08B, "", "LGHUBDEVICE\\VID_046D&PID_C231"));
        assert!(!is_logitech_virtual(0xC08B, "G502 HERO Gaming Mouse", "USB\\VID_046D&PID_C08B"));
        assert!(!is_logitech_virtual(0x5000, "RGB Keyboard", ""));
    }

    #[test]
    fn composite_devices_merge_hid_paths_into_one_entry_and_hide_ghub_virtual() {
        let mk = |vid: u16, pid: u16, product: &str, page: u16, usage: u16, path: &str| {
            let mut i = HidInterface::default();
            i.vendor_id = vid;
            i.product_id = pid;
            i.product = product.into();
            i.usage_page = page;
            i.usage = usage;
            i.device_path = path.into();
            i
        };
        let ifaces = vec![
            mk(0x046D, 0xC08B, "G502 HERO Gaming Mouse", 1, 2, "\\\\?\\hid#mouse-col1"),
            mk(0x046D, 0xC08B, "G502 HERO Gaming Mouse", 1, 6, "\\\\?\\hid#mouse-col2"),
            mk(0x046D, 0xC08B, "G502 HERO Gaming Mouse", 0xFF00, 1, "\\\\?\\hid#mouse-vendor"),
            mk(0x046D, 0xC231, "HID-compliant mouse", 1, 2, "\\\\?\\hid#ghub-virtual-mouse"),
            mk(0x046D, 0xC232, "HID Keyboard Device", 1, 6, "\\\\?\\hid#ghub-virtual-kb"),
            mk(0x320F, 0x5000, "RGB Keyboard", 1, 6, "\\\\?\\hid#rd-kbd1"),
            mk(0x320F, 0x5000, "RGB Keyboard", 1, 2, "\\\\?\\hid#rd-kbd2"),
        ];
        let results = scan_brand_devices(&ifaces, false);
        assert_eq!(results.len(), 2, "one entry per physical device");
        let mouse = results.iter().find(|r| r.key == "det-046D-C08B").expect("mouse entry");
        assert_eq!(mouse.interfaces.len(), 3, "all mouse HID paths stay internal on one entry");
        let kb = results.iter().find(|r| r.key == "det-320F-5000").expect("keyboard entry");
        assert_eq!(kb.interfaces.len(), 2);
        assert!(!results.iter().any(|r| r.key.contains("C231") || r.key.contains("C232")));
    }
}
