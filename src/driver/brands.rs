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

use crate::core::model::{
    hid_key_usage_name, media_usage_name, Brand, ButtonAction, Capabilities, DeviceCategory,
    DeviceSpec, LayoutKind, MouseZoneEffect, MouseZoneLighting, RedDragonSettings, Rgb,
};
use crate::driver::platform::{self, HidCaps, HidInterface};

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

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
pub const FEATURE_COLOR_LED_EFFECTS: u16 = 0x8070;
pub const FEATURE_ONBOARD_PROFILES: u16 = 0x8100;
pub const FEATURE_REPROG_CONTROLS: u16 = 0x1B04;
pub const FEATURE_BUTTON_SPY: u16 = 0x8110;

/// RedDragon EVision vendor collection: usage page 0xFF1C, usage 0x0092, 64-byte reports.
pub const EVISION_USAGE_PAGE: u16 = 0xFF1C;
pub const EVISION_USAGE: u16 = 0x0092;
/// EVision keyboard matrix has 126 LED/key entries (row * 21 + column).
pub const EVISION_LED_COUNT: usize = 126;
/// EVision key table has 128 entries (384 bytes at offset 0xC0). The live colour frame
/// (command 0x12) has one RGB entry per key-table entry, in key-table order.
pub const EVISION_KEY_TABLE_ENTRIES: usize = 128;
/// One live-colour frame: 128 entries x 3 bytes.
pub const EVISION_LIVE_BYTES: usize = EVISION_KEY_TABLE_ENTRIES * 3;
/// EVision live colour command (RAM only) and end command.
pub const EVISION_CMD_LIVE: u8 = 0x12;
pub const EVISION_CMD_LIVE_END: u8 = 0x13;
/// EVision lighting mode codes and their English names (RedDragon Lang0409 order).
pub const REDDRAGON_MODES: &[(u8, &str)] = &[
    (1, "Go with the stream"),
    (2, "Clouds fly"),
    (3, "Winding paths"),
    (4, "The trial of light"),
    (5, "Breathing"),
    (6, "Normally on"),
    (7, "Pass without trace"),
    (8, "Ripple graff"),
    (9, "Fast run without trace"),
    (10, "Snow winter jasmine"),
    (11, "Flowers blooming"),
    (12, "Swift action"),
    (13, "Hurricane"),
    (14, "Accumulate"),
    (15, "Digital Times"),
    (16, "Both ways"),
    (17, "Surmount"),
    (18, "Fast and the Furious"),
    (20, "Custom per-key"),
];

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
    /// HID++ 0x8100 profile format (2 on the G502 HERO).
    pub profile_format: u8,
    /// True when the device answered the G-Shift / DPI-shift layout (0x8100 GetInfo layout 0x0A)
    /// or an onboard profile stores G-Shift button entries.
    pub has_gshift: bool,
    pub has_dpi_shift: bool,
    /// Current 0x8100 onboard mode: 1 = onboard, 2 = host/software.
    pub onboard_mode: u8,
    /// Current 0x8100 profile number (1-based).
    pub current_profile: u8,
    /// Lighting zones answered by COLOR_LED_EFFECTS 0x8070, with their effect IDs and current state.
    pub lighting_zones: Vec<LogitechLightingZone>,
    /// Parsed 0x8100 onboard profiles (one per directory slot).
    pub onboard_data: Vec<LogitechProfile>,
}

/// One 0x8070 lighting zone: location 1 = primary/DPI indicator, location 2 = logo.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogitechLightingZone {
    pub index: u8,
    /// Location code from getZoneInfo (1 = primary, 2 = logo on the G502 HERO).
    pub location: u16,
    /// Firmware effect IDs available on this zone (0 = off, 1 = fixed, 0x0A = breathing, 3 = cycle).
    pub effects: Vec<u16>,
    /// Effect state read from the zone at scan time, when the device answered.
    pub current: Option<MouseZoneLighting>,
}

/// One parsed Logitech onboard profile from 0x8100 memory.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogitechProfile {
    pub number: u8,
    pub sector: u16,
    pub enabled: bool,
    pub valid_crc: bool,
    pub name: String,
    pub report_rate_hz: u16,
    /// Five DPI slots from the profile; 0 = unused slot.
    pub dpi_slots: Vec<u32>,
    pub default_dpi_index: usize,
    pub shift_dpi_index: usize,
    pub buttons: Vec<ButtonAction>,
    pub shifted_buttons: Vec<ButtonAction>,
    /// Raw LED blocks 0 and 1 (11 bytes each).
    pub led_blocks: Vec<[u8; 11]>,
}

/// RedDragon EVision keyboard state read over the vendor HID collection.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RedDragonDevice {
    pub evision: bool,
    /// Index of the vendor interface path inside RuntimeDevice.interfaces.
    pub vendor_interface: usize,
    pub caps: Vec<u8>,
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
    pub multicolor: u8,
    pub color: Rgb,
    pub keys: Vec<Rgb>,
    pub keys_table: Vec<[u8; 3]>,
    /// Full 128-entry key table read at scan. Live colour entry i (command 0x12) lights the
    /// key whose code is entry i, so this table maps live entries to physical keys.
    pub live_table: Vec<[u8; 3]>,
}

pub fn is_reddragon_evision_interface(iface: &HidInterface) -> bool {
    iface.usage_page == EVISION_USAGE_PAGE && iface.input_report_len >= 64 && iface.output_report_len >= 64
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
    pub reddragon: Option<RedDragonDevice>,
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
    let cled = have(FEATURE_COLOR_LED_EFFECTS);
    let onboard = have(FEATURE_ONBOARD_PROFILES);
    let reprog = have(FEATURE_REPROG_CONTROLS);
    let spy = have(FEATURE_BUTTON_SPY);
    out.has_lighting_feature = rgb.is_some() || cled.is_some();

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
    if let Some(idx) = cled {
        probe_logitech_lighting(path, device_index, idx, &mut out);
    }
    if let Some(idx) = spy {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            out.button_count = r[0];
        }
    }
    if let Some(idx) = reprog {
        if out.button_count == 0 {
            let zeros = [0u8; 16];
            if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
                out.button_count = r[0];
            }
        }
    }
    if let Some(idx) = onboard {
        let zeros = [0u8; 16];
        if let Ok(r) = hidpp_call(path, device_index, idx, 0, &zeros) {
            out.onboard_profiles = r[3].min(16);
            out.profile_format = r[1];
            let size = u16::from_be_bytes([r[7], r[8]]);
            out.onboard_sector_size = if size >= 16 { size } else { 0 };
            out.has_gshift = r[9] == 0x0A;
            let mut p = [0u8; 16];
            if let Ok(mode) = hidpp_call(path, device_index, idx, 2, &p) {
                out.onboard_mode = mode[0];
            }
            if let Ok(cur) = hidpp_call(path, device_index, idx, 4, &p) {
                let n = u16::from_be_bytes([cur[0], cur[1]]) as u8;
                if n >= 1 && n <= out.onboard_profiles {
                    out.current_profile = n;
                }
            }
        }
        if out.onboard_profiles > 0 {
            out.onboard_usable = onboard_profiles_verified(path, &out);
            if out.onboard_usable {
                if let Ok(profs) = logitech_read_profiles(path, &out) {
                    for prof in &profs {
                        if prof.valid_crc && prof.shifted_buttons.iter().any(|b| !matches!(b, ButtonAction::Disabled | ButtonAction::Raw(_))) {
                            out.has_gshift = true;
                        }
                        if prof.valid_crc && prof.buttons.iter().any(|b| matches!(b, ButtonAction::DpiShift))
                            || prof.shifted_buttons.iter().any(|b| matches!(b, ButtonAction::DpiShift))
                        {
                            out.has_dpi_shift = true;
                        }
                    }
                    out.onboard_data = profs;
                }
            }
            if out.current_profile == 0 {
                out.current_profile = 1;
            }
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

/// Read the live sensor DPI (ADJUSTABLE_DPI getSensorDpi, sensor 0).
pub fn logitech_dpi_live(path: &str, dev: &LogitechDevice) -> Result<u32, String> {
    let idx = hidpp_get_feature(path, dev.device_index, FEATURE_ADJUSTABLE_DPI)
        .map_err(|e| format!("ADJUSTABLE_DPI feature lookup failed: {e}"))?;
    if idx == 0 {
        return Err("This Logitech device has no ADJUSTABLE_DPI feature.".into());
    }
    let mut q = [0u8; 16];
    q[0] = 0;
    let back = hidpp_call(path, dev.device_index, idx, 2, &q)?;
    parse_dpi_2201(&back).ok_or_else(|| "DPI read-back returned an invalid value.".to_string())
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

/// HID++ 0x8100 readMemory (fn 5): params p[0]=sectorHi, p[1]=sectorLo, p[2]=offsetHi,
/// p[3]=offsetLo. Each reply carries the 16 raw bytes at that offset (not shifted by a header).
fn onboard_read_sector(path: &str, dev: &LogitechDevice, sector: u16) -> Result<Vec<u8>, String> {
    let idx = onboard_feature(path, dev)?;
    let len = if dev.onboard_sector_size >= 16 { dev.onboard_sector_size } else { 255 };
    let mut buf = vec![0u8; len as usize];
    let mut off: u16 = 0;
    loop {
        // The mouse rejects an offset past len - 16, so the last 16-byte read overlaps the
        // previous packet (same clamp Logitech G HUB uses for a 255-byte sector).
        let ask = off.min(len - 16);
        let mut p = [0u8; 16];
        p[0] = (sector >> 8) as u8;
        p[1] = sector as u8;
        p[2] = (ask >> 8) as u8;
        p[3] = ask as u8;
        let r = hidpp_call(path, dev.device_index, idx, 5, &p).map_err(|e| format!("onboard memory read failed (sector 0x{sector:04X}, offset {ask}): {e}"))?;
        buf[ask as usize..ask as usize + 16].copy_from_slice(&r[..16]);
        if ask + 16 >= len {
            break;
        }
        off = off.saturating_add(16);
    }
    Ok(buf)
}

/// HID++ 0x8100 writeMemory (fn 6 start, fn 7 data, fn 8 end). The offset is 0 and the
/// length follows the 4-byte sector header. Data packets carry 16 bytes in p[0..16].
fn onboard_write_sector(path: &str, dev: &LogitechDevice, sector: u16, data: &[u8]) -> Result<(), String> {
    let idx = onboard_feature(path, dev)?;
    let len = data.len() as u16;
    let mut p = [0u8; 16];
    p[0] = (sector >> 8) as u8;
    p[1] = sector as u8;
    p[2] = 0;
    p[3] = 0;
    p[4] = (len >> 8) as u8;
    p[5] = len as u8;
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

fn decode_utf16le_name(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::new();
    for pair in bytes.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 || u == 0xFFFF {
            break;
        }
        units.push(u);
    }
    let s = String::from_utf16_lossy(&units);
    s.trim_end_matches('\0').trim().to_string()
}

/// Parse one Logitech onboard profile sector (format 2 layout stored on the G502 HERO).
/// Returns None when the buffer is too short. `valid_crc` tells whether the stored CRC matches.
pub fn parse_logitech_profile(number: u8, sector: u16, enabled: bool, bytes: &[u8]) -> Option<LogitechProfile> {
    if bytes.len() < 255 {
        return None;
    }
    let len = bytes.len();
    let stored = u16::from_be_bytes([bytes[len - 2], bytes[len - 1]]);
    let valid_crc = stored == onboard_crc16(&bytes[..len - 2]);
    let report_rate_hz = match bytes[0] {
        1 => 1000,
        2 => 500,
        4 => 250,
        8 => 125,
        _ => 0,
    };
    let mut dpi_slots = Vec::new();
    for i in 0..5usize {
        dpi_slots.push(u16::from_le_bytes([bytes[3 + i * 2], bytes[4 + i * 2]]) as u32);
    }
    let mut buttons = Vec::new();
    for i in 0..11usize {
        let o = 32 + i * 4;
        let mut b = [0u8; 4];
        b.copy_from_slice(&bytes[o..o + 4]);
        buttons.push(ButtonAction::decode(b));
    }
    let mut shifted_buttons = Vec::new();
    for i in 0..11usize {
        let o = 96 + i * 4;
        let mut b = [0u8; 4];
        b.copy_from_slice(&bytes[o..o + 4]);
        shifted_buttons.push(ButtonAction::decode(b));
    }
    let mut led_blocks = Vec::new();
    for o in [208usize, 219usize] {
        let mut b = [0u8; 11];
        b.copy_from_slice(&bytes[o..o + 11]);
        led_blocks.push(b);
    }
    Some(LogitechProfile {
        number,
        sector,
        enabled,
        valid_crc,
        name: decode_utf16le_name(&bytes[160..208]),
        report_rate_hz,
        dpi_slots,
        default_dpi_index: (bytes[1] as usize).min(4),
        shift_dpi_index: (bytes[2] as usize).min(4),
        buttons,
        shifted_buttons,
        led_blocks,
    })
}

/// Read one raw onboard sector with CRC verification. Used for backups and hardware tests.
pub fn logitech_read_sector_bytes(path: &str, dev: &LogitechDevice, sector: u16) -> Result<Vec<u8>, String> {
    let bytes = onboard_read_sector(path, dev, sector)?;
    if bytes.len() >= 16 {
        let stored = u16::from_be_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]);
        let calc = onboard_crc16(&bytes[..bytes.len() - 2]);
        if stored != calc {
            return Err(format!("Sector 0x{sector:04X} CRC mismatch: stored 0x{stored:04X}, calculated 0x{calc:04X}."));
        }
    }
    Ok(bytes)
}

/// Write one raw onboard sector after checking its CRC and length, then verify the read-back.
pub fn logitech_write_sector_bytes(path: &str, dev: &LogitechDevice, sector: u16, data: &[u8]) -> Result<(), String> {
    let expect = if dev.onboard_sector_size >= 16 { dev.onboard_sector_size as usize } else { 255 };
    if data.len() != expect || data.len() < 16 {
        return Err(format!("Sector data length {} does not match the device sector size {expect}.", data.len()));
    }
    let stored = u16::from_be_bytes([data[data.len() - 2], data[data.len() - 1]]);
    let calc = onboard_crc16(&data[..data.len() - 2]);
    if stored != calc {
        return Err(format!("Refusing to write sector 0x{sector:04X}: CRC 0x{stored:04X} does not match data 0x{calc:04X}."));
    }
    onboard_write_sector(path, dev, sector, data)?;
    let back = onboard_read_sector(path, dev, sector)?;
    if back != data {
        return Err(format!("Sector 0x{sector:04X} read-back does not match the written data."));
    }
    Ok(())
}

/// Read every onboard profile listed in the sector directory. Disabled or empty entries are
/// returned with valid_crc = false and no controls.
pub fn logitech_read_profiles(path: &str, dev: &LogitechDevice) -> Result<Vec<LogitechProfile>, String> {
    let dir = logitech_onboard_directory(path, dev)?;
    let mut out = Vec::new();
    for (number, sector, enabled) in dir {
        if sector == 0 {
            out.push(LogitechProfile { number, sector, enabled, ..Default::default() });
            continue;
        }
        match onboard_read_sector(path, dev, sector) {
            Ok(bytes) => {
                let prof = parse_logitech_profile(number, sector, enabled, &bytes).unwrap_or_default();
                out.push(prof);
            }
            Err(_) => out.push(LogitechProfile { number, sector, enabled, ..Default::default() }),
        }
    }
    Ok(out)
}

/// Encode a lighting state into the 11-byte 0x8070 LED block stored in an onboard profile.
/// Returns (effect ID, block): block[0] = effect ID, block[1..] = effect params p0..p9.
pub fn encode_led_block(l: &MouseZoneLighting) -> [u8; 11] {
    let mut b = [0u8; 11];
    b[0] = (l.effect.id() & 0xFF) as u8;
    match l.effect {
        MouseZoneEffect::Off => {}
        MouseZoneEffect::Static => {
            b[1] = l.color[0];
            b[2] = l.color[1];
            b[3] = l.color[2];
            b[4] = 0; // default ramp
        }
        MouseZoneEffect::Breathing => {
            b[1] = l.color[0];
            b[2] = l.color[1];
            b[3] = l.color[2];
            let p = l.period_ms.clamp(100, 20_000);
            b[4] = (p >> 8) as u8;
            b[5] = p as u8;
            b[6] = 0; // waveform
            b[7] = l.intensity.clamp(1, 100);
        }
        MouseZoneEffect::Cycle => {
            let p = l.period_ms.clamp(100, 20_000);
            b[6] = (p >> 8) as u8;
            b[7] = p as u8;
            b[8] = l.intensity.clamp(1, 100);
        }
    }
    b
}

/// Parse an 11-byte 0x8070 LED block into a lighting state.
pub fn parse_led_block(b: &[u8]) -> MouseZoneLighting {
    let mut out = MouseZoneLighting::default();
    if b.len() < 11 {
        return out;
    }
    out.effect = match b[0] {
        0x01 => MouseZoneEffect::Static,
        0x0A => MouseZoneEffect::Breathing,
        0x03 => MouseZoneEffect::Cycle,
        _ => MouseZoneEffect::Off,
    };
    out.color = [b[1], b[2], b[3]];
    out.period_ms = match out.effect {
        MouseZoneEffect::Breathing => u16::from_be_bytes([b[4], b[5]]).clamp(100, 20_000),
        MouseZoneEffect::Cycle => u16::from_be_bytes([b[6], b[7]]).clamp(100, 20_000),
        _ => out.period_ms,
    };
    out.intensity = match out.effect {
        MouseZoneEffect::Breathing => b[7].clamp(1, 100),
        MouseZoneEffect::Cycle => b[8].clamp(1, 100),
        _ => out.intensity,
    };
    out
}

/// Read the sections of COLOR_LED_EFFECTS 0x8070 that this app controls: zone list, effect IDs
/// per zone and the live effect/colour of each zone. Only real answers are stored.
fn probe_logitech_lighting(path: &str, device_index: u8, idx: u8, out: &mut LogitechDevice) {
    let zeros = [0u8; 16];
    let Ok(info) = hidpp_call(path, device_index, idx, 0, &zeros) else { return };
    let zones = info[0].min(8);
    for z in 0..zones {
        let mut p = [0u8; 16];
        p[0] = z;
        let Ok(zi) = hidpp_call(path, device_index, idx, 1, &p) else { continue };
        let location = u16::from_be_bytes([zi[1], zi[2]]);
        let count = zi[3].min(12);
        let mut effects = Vec::new();
        for e in 0..count {
            let mut q = [0u8; 16];
            q[0] = z;
            q[1] = e;
            if let Ok(ei) = hidpp_call(path, device_index, idx, 2, &q) {
                let id = u16::from_be_bytes([ei[2], ei[3]]);
                if !effects.contains(&id) {
                    effects.push(id);
                }
            }
        }
        let mut current = None;
        let mut q = [0u8; 16];
        q[0] = z;
        q[1] = 0; // RAM source
        if let Ok(cur) = hidpp_call(path, device_index, idx, 14, &q) {
            let eff_idx = cur[1] as usize;
            let id = if cur[0] == z { effects.get(eff_idx).copied().unwrap_or(0) } else { 0 };
            let mut l = match id {
                0x0001 => {
                    let mut l = MouseZoneLighting { effect: MouseZoneEffect::Static, color: [cur[2], cur[3], cur[4]], ..MouseZoneLighting::default() };
                    let mut c = [0u8; 16];
                    c[0] = z;
                    if let Ok(col) = hidpp_call(path, device_index, idx, 12, &c) {
                        l.color = [col[1], col[2], col[3]];
                    }
                    l
                }
                0x000A => MouseZoneLighting {
                    effect: MouseZoneEffect::Breathing,
                    color: [cur[2], cur[3], cur[4]],
                    period_ms: u16::from_be_bytes([cur[5], cur[6]]).clamp(100, 20_000),
                    intensity: cur[8].clamp(1, 100),
                },
                0x0003 => MouseZoneLighting {
                    effect: MouseZoneEffect::Cycle,
                    period_ms: u16::from_be_bytes([cur[7], cur[8]]).clamp(100, 20_000),
                    intensity: cur[9].clamp(1, 100),
                    ..MouseZoneLighting::default()
                },
                _ => MouseZoneLighting { effect: MouseZoneEffect::Off, ..MouseZoneLighting::default() },
            };
            if l.intensity == 0 {
                l.intensity = 100;
            }
            current = Some(l);
        }
        out.lighting_zones.push(LogitechLightingZone { index: z, location, effects, current });
    }
}

fn onboarding_profile(dev: &LogitechDevice, number: u8) -> Option<&LogitechProfile> {
    dev.onboard_data.iter().find(|p| p.number == number && p.valid_crc)
}

/// True when the profile has DPI stages, button entries or LED blocks that can be used.
pub fn logitech_profile_ready(dev: &LogitechDevice, number: u8) -> bool {
    onboarding_profile(dev, number).is_some() && dev.onboard_usable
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

/// Switch the device to an onboard profile sector (0x8100 SetCurrentProfile) and read back the
/// current profile number with GetCurrentProfile.
pub fn logitech_set_current_profile(path: &str, dev: &LogitechDevice, sector: u16) -> Result<String, String> {
    let idx = onboard_feature(path, dev)?;
    let mut p = [0u8; 16];
    p[0] = (sector >> 8) as u8;
    p[1] = sector as u8;
    hidpp_call(path, dev.device_index, idx, 3, &p).map_err(|e| format!("setCurrentProfile failed: {e}"))?;
    let dir = logitech_onboard_directory(path, dev)?;
    if let Some((number, _, _)) = dir.iter().find(|(_, s, _)| *s == sector) {
        let mut q = [0u8; 16];
        let cur = hidpp_call(path, dev.device_index, idx, 4, &q).map_err(|e| format!("getCurrentProfile failed: {e}"))?;
        let read = u16::from_be_bytes([cur[0], cur[1]]);
        if read as u8 != *number {
            return Err(format!("Current profile read-back mismatch: read {read}, wanted {number}."));
        }
        return Ok(format!("Profile {number} (sector 0x{sector:04X}) is active and read back from the device."));
    }
    Ok(format!("Profile sector 0x{sector:04X} is active on the device."))
}

/// Set the active DPI index inside the current onboard profile (0x8100 fn 12) and read it back
/// with fn 11.
pub fn logitech_set_current_dpi_index(path: &str, dev: &LogitechDevice, index: u8) -> Result<String, String> {
    let idx = onboard_feature(path, dev)?;
    let mut p = [0u8; 16];
    p[0] = index.min(4);
    hidpp_call(path, dev.device_index, idx, 12, &p).map_err(|e| format!("setCurrentDpiIndex failed: {e}"))?;
    let mut q = [0u8; 16];
    q[0] = 0;
    let r = hidpp_call(path, dev.device_index, idx, 11, &q).map_err(|e| format!("getCurrentDpiIndex failed: {e}"))?;
    if r[0] != index.min(4) {
        return Err(format!("Current DPI index read-back mismatch: read {}, wanted {}.", r[0], index.min(4)));
    }
    Ok(format!("Active DPI index {} set and read back.", r[0]))
}

/// Enable or disable an onboard profile directory entry (sector 0 byte 2 of the 4-byte entry)
/// and verify the directory CRC and read-back. Refuses to disable the current profile.
pub fn logitech_enable_profile(path: &str, dev: &LogitechDevice, number: u8, enable: bool) -> Result<String, String> {
    let _ = onboard_feature(path, dev)?;
    if number < 1 || number > dev.onboard_profiles {
        return Err(format!("Onboard profile {number} does not exist."));
    }
    if !enable && dev.current_profile == number {
        return Err(format!("Profile {number} is the current profile. Switch to another profile before disabling it."));
    }
    let mut dir = onboard_read_sector(path, dev, 0)?;
    let len = dir.len();
    if len < 16 {
        return Err("Onboard directory sector is too small.".into());
    }
    let stored = u16::from_be_bytes([dir[len - 2], dir[len - 1]]);
    if stored != onboard_crc16(&dir[..len - 2]) {
        return Err("Onboard directory CRC is invalid; Synapsis will not change it.".into());
    }
    let o = (number as usize - 1) * 4;
    let sector = u16::from_be_bytes([dir[o], dir[o + 1]]);
    if sector == 0 || sector == 0xFFFF {
        return Err(format!("Profile {number} has no sector assigned in the directory."));
    }
    dir[o + 2] = if enable { 1 } else { 0 };
    let crc = onboard_crc16(&dir[..len - 2]);
    dir[len - 2] = (crc >> 8) as u8;
    dir[len - 1] = crc as u8;
    onboard_write_sector(path, dev, 0, &dir)?;
    let back = onboard_read_sector(path, dev, 0)?;
    if back != dir {
        return Err("Onboard directory read-back does not match the written data.".into());
    }
    Ok(format!("Onboard profile {number} {} and verified.", if enable { "enabled" } else { "disabled" }))
}

/// Rename one onboard profile (UTF-16LE name at bytes 160..207 of its sector; up to 24 UTF-16
/// units, zero padded). Preserves every other byte, updates the CRC and verifies the read-back.
pub fn logitech_rename_profile(path: &str, dev: &LogitechDevice, number: u8, name: &str) -> Result<String, String> {
    let _ = onboard_feature(path, dev)?;
    if number < 1 || number > dev.onboard_profiles {
        return Err(format!("Onboard profile {number} does not exist."));
    }
    let dir = logitech_onboard_directory(path, dev)?;
    let (_, sector, enabled) = dir
        .iter()
        .find(|(n, _, _)| *n == number)
        .copied()
        .ok_or_else(|| format!("Onboard profile {number} has no directory entry."))?;
    if sector == 0 || !enabled {
        return Err(format!("Onboard profile {number} is disabled or has no sector; enable it first."));
    }
    let mut buf = onboard_read_sector(path, dev, sector)?;
    let len = buf.len();
    if len < 208 {
        return Err("Onboard sector is too small for a profile name.".into());
    }
    let stored = u16::from_be_bytes([buf[len - 2], buf[len - 1]]);
    if stored != onboard_crc16(&buf[..len - 2]) {
        return Err(format!("Onboard profile {number} has an invalid CRC; the name was not changed."));
    }
    let mut region = [0u8; 48];
    let clean: String = name.trim().chars().filter(|c| !c.is_control()).take(23).collect();
    for (i, u) in clean.encode_utf16().take(24).enumerate() {
        let b = u.to_le_bytes();
        region[i * 2] = b[0];
        region[i * 2 + 1] = b[1];
    }
    buf[160..208].copy_from_slice(&region);
    let crc = onboard_crc16(&buf[..len - 2]);
    buf[len - 2] = (crc >> 8) as u8;
    buf[len - 1] = crc as u8;
    onboard_write_sector(path, dev, sector, &buf)?;
    let back = onboard_read_sector(path, dev, sector)?;
    if back != buf {
        return Err(format!("Onboard profile {number} read-back does not match the renamed data."));
    }
    let parsed = parse_logitech_profile(number, sector, enabled, &back).ok_or("renamed profile could not be parsed")?;
    if !parsed.valid_crc || parsed.name != clean {
        return Err(format!("Onboard profile {number} name read-back mismatch: got '{}'.", parsed.name));
    }
    Ok(format!("Onboard profile {number} renamed to '{}' and read back.", if clean.is_empty() { "(empty)" } else { clean.as_str() }))
}

/// Write DPI stages, the active stage, DPI-shift stage, polling rate, both button layers and
/// the two lighting-zone blocks into one initialized onboard profile. Reads the sector first,
/// keeps all unmodified bytes, updates the CRC and verifies the write-back byte for byte.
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
    // Byte 0: report rate period in ms. Byte 1: default DPI index. Byte 2: DPI-shift index.
    match settings.performance.polling_rate {
        1000 => buf[0] = 1,
        500 => buf[0] = 2,
        250 => buf[0] = 4,
        125 => buf[0] = 8,
        _ => {}
    }
    let stage_count = settings.performance.dpi_stages.len().min(5).max(1);
    buf[1] = settings.performance.active_dpi_stage.min(stage_count - 1) as u8;
    buf[2] = settings.logitech.dpi_shift_stage.min(stage_count - 1) as u8;
    for i in 0..5usize {
        let dpi = settings
            .performance
            .dpi_stages
            .get(i)
            .copied()
            .map(|v| v.clamp(100, 25_600))
            .unwrap_or(0) as u16;
        buf[3 + i * 2] = dpi as u8;
        buf[4 + i * 2] = (dpi >> 8) as u8;
    }
    // Normal button layer at 32..96, G-Shift layer at 96..160 (11 slots x 4 bytes).
    let slots = (dev.button_count.max(11) as usize).min(11);
    for i in 0..slots.min(settings.logitech.buttons.len()) {
        let b = settings.logitech.buttons[i].encode();
        buf[32 + i * 4..36 + i * 4].copy_from_slice(&b);
    }
    if dev.has_gshift {
        for i in 0..slots.min(settings.logitech.shifted_buttons.len()) {
            let b = settings.logitech.shifted_buttons[i].encode();
            buf[96 + i * 4..100 + i * 4].copy_from_slice(&b);
        }
    }
    // LED block 0 (offset 208) is the logo zone (location 2); block 1 (offset 219) is the
    // primary / DPI indicator zone (location 1).
    for (zi, zone) in settings.logitech.zones.iter().enumerate() {
        let location = dev.lighting_zones.iter().find(|z| z.index as usize == zi).map(|z| z.location).unwrap_or(0);
        let off = if location == 2 || zi == 1 { 208 } else { 219 };
        let block = encode_led_block(zone);
        buf[off..off + 11].copy_from_slice(&block);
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
    Ok(format!("Onboard profile {profile} written and verified: DPI stages, DPI shift, report rate, buttons and lighting stored in sector 0x{sector:04X}."))
}

/// Apply one lighting state to a 0x8070 zone (live RAM, persistence 0) and read it back with
/// GetZoneEffect / GetZoneColor. The zone must list the matching firmware effect ID.
pub fn logitech_apply_zone(path: &str, dev: &LogitechDevice, zone_index: u8, l: &MouseZoneLighting) -> Result<String, String> {
    let Some(idx) = dev.feature(FEATURE_COLOR_LED_EFFECTS) else {
        return Err("This device has no COLOR_LED_EFFECTS (0x8070) feature.".into());
    };
    let zone = dev
        .lighting_zones
        .iter()
        .find(|z| z.index == zone_index)
        .ok_or_else(|| format!("Lighting zone {zone_index} was not reported by the device."))?;
    let effect_idx = zone
        .effects
        .iter()
        .position(|id| *id == l.effect.id())
        .ok_or_else(|| format!("{} (effect 0x{:04X}) is not available on lighting zone {}.", l.effect.label(), l.effect.id(), zone_index))? as u8;
    let block = encode_led_block(l);
    let mut p = [0u8; 16];
    p[0] = zone_index;
    p[1] = effect_idx;
    p[2..12].copy_from_slice(&block[1..11]);
    p[12] = 0; // volatile RAM only; the onboard profile stores the persistent copy
    hidpp_call(path, dev.device_index, idx, 3, &p).map_err(|e| format!("setZoneEffect failed on zone {zone_index}: {e}"))?;
    let mut q = [0u8; 16];
    q[0] = zone_index;
    q[1] = 0;
    let back = hidpp_call(path, dev.device_index, idx, 14, &q).map_err(|e| format!("getZoneEffect failed on zone {zone_index}: {e}"))?;
    if back[0] != zone_index || back[1] != effect_idx {
        return Err(format!(
            "Lighting zone {zone_index} read-back mismatch: effect index {} (wanted {effect_idx}).",
            back[1]
        ));
    }
    match l.effect {
        MouseZoneEffect::Off => {}
        MouseZoneEffect::Static => {
            let mut c = [0u8; 16];
            c[0] = zone_index;
            let col = hidpp_call(path, dev.device_index, idx, 12, &c).map_err(|e| format!("getZoneColor failed on zone {zone_index}: {e}"))?;
            if col[1..4] != l.color[..] {
                // Some firmware reports intensity-scaled colours; compare the effect params too.
                if back[2..5] != l.color[..] {
                    return Err(format!(
                        "Lighting zone {zone_index} colour read-back mismatch: got RGB {}, wanted {}.",
                        format!("{},{},{}", col[1], col[2], col[3]),
                        format!("{},{},{}", l.color[0], l.color[1], l.color[2])
                    ));
                }
            }
        }
        MouseZoneEffect::Breathing => {
            let period = u16::from_be_bytes([back[5], back[6]]);
            if period != l.period_ms.clamp(100, 20_000) {
                return Err(format!("Lighting zone {zone_index} period read-back mismatch: got {period} ms."));
            }
            if back[2..5] != l.color[..] {
                return Err(format!(
                    "Lighting zone {zone_index} breathing colour read-back mismatch: got RGB {}, wanted {}.",
                    format!("{},{},{}", back[2], back[3], back[4]),
                    format!("{},{},{}", l.color[0], l.color[1], l.color[2])
                ));
            }
            let intensity = l.intensity.clamp(1, 100);
            if back[8] != intensity {
                return Err(format!("Lighting zone {zone_index} breathing intensity read-back mismatch: got {}, wanted {intensity}.", back[8]));
            }
        }
        MouseZoneEffect::Cycle => {
            let period = u16::from_be_bytes([back[7], back[8]]);
            if period != l.period_ms.clamp(100, 20_000) {
                return Err(format!("Lighting zone {zone_index} cycle period read-back mismatch: got {period} ms."));
            }
            let intensity = l.intensity.clamp(1, 100);
            if back[9] != intensity {
                return Err(format!("Lighting zone {zone_index} cycle intensity read-back mismatch: got {}, wanted {intensity}.", back[9]));
            }
        }
    }
    Ok(format!("Lighting zone {zone_index} set to {} and read back.", l.effect.label()))
}

/// Send setZoneEffect (COLOR_LED_EFFECTS 0x8070 function 3) for one zone: live RAM only
/// (persistence 0), with no read-back. Used for the Color On Click fade frames; the final
/// restore reads the zone back. `effect_index` is the zone's effect-list index for the effect.
pub fn logitech_set_zone_raw(
    path: &str,
    device_index: u8,
    feature_index: u8,
    zone_index: u8,
    effect_index: u8,
    l: &MouseZoneLighting,
) -> Result<(), String> {
    let block = encode_led_block(l);
    let mut p = [0u8; 16];
    p[0] = zone_index;
    p[1] = effect_index;
    p[2..12].copy_from_slice(&block[1..11]);
    p[12] = 0; // volatile RAM only; no onboard profile write
    hidpp_call(path, device_index, feature_index, 3, &p)
        .map(|_| ())
        .map_err(|e| format!("setZoneEffect failed on zone {zone_index}: {e}"))
}

/// Read the live RAM effect of one 0x8070 zone (function 14, source 0) and return the 16-byte
/// reply: byte 0 = zone, byte 1 = effect index, bytes 2..5 = colour for a Solid effect.
pub fn logitech_get_zone_raw(path: &str, device_index: u8, feature_index: u8, zone_index: u8) -> Result<[u8; 16], String> {
    let mut q = [0u8; 16];
    q[0] = zone_index;
    q[1] = 0;
    hidpp_call(path, device_index, feature_index, 14, &q).map_err(|e| format!("getZoneEffect failed on zone {zone_index}: {e}"))
}

/// Apply onboard or software mode for a Logitech device. In onboard mode the current settings are
/// first written into the selected profile (when `write_profile`), then the profile is made
/// current, the active DPI index is selected and onboard mode is enabled and verified.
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
    // Onboard mode must be active before SetCurrentProfile: the mouse refuses a profile
    // switch while it is in software / host mode.
    msgs.push(logitech_set_onboard_mode(path, dev, true)?);
    msgs.push(logitech_set_current_profile(path, dev, sector)?);
    let stage_count = settings.performance.dpi_stages.len().min(5).max(1);
    let dpi_index = settings.performance.active_dpi_stage.min(stage_count - 1) as u8;
    match logitech_set_current_dpi_index(path, dev, dpi_index) {
        Ok(m) => msgs.push(m),
        Err(_) => {
            let dpi = settings.performance.current_dpi();
            msgs.push(logitech_set_dpi(path, dev, dpi).map_err(|e| format!("active DPI could not be applied: {e}"))?);
        }
    }
    let want = settings.performance.current_dpi();
    let read = logitech_dpi_live(path, dev)?;
    if (read as i64 - want as i64).abs() > 1 {
        return Err(format!("Active DPI read-back mismatch after selecting the profile: read {read}, wanted {want}."));
    }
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
    if !dev.lighting_zones.is_empty() {
        caps.lighting = true;
        caps.zones = dev.lighting_zones.len().min(u8::MAX as usize) as u8;
    }
    if dev.onboard_usable && dev.button_count > 0 {
        caps.remap = true;
        caps.buttons = dev.button_count;
        caps.hypershift = dev.has_gshift;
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
        reddragon: None,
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
                            reddragon: None,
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
                    reddragon: None,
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
                        reddragon: None,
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
        let (mut spec, mut data) = reddragon_spec(primary, caps, product_override);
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
        // EVision layout 1 vendor collection: usage page 0xFF1C, usage 0x0092, 64-byte reports.
        // It lives on its own HID path beside the normal keyboard collection.
        if active_probe {
            if let Some(vpos) = group.iter().position(|i| is_reddragon_evision_interface(i)) {
                let vpath = &group[vpos].device_path;
                match reddragon_read_state(vpath, vpos) {
                    Ok(rd) => {
                        spec.capabilities.lighting = true;
                        spec.capabilities.per_key = true;
                        spec.capabilities.zones = 1;
                        spec.capabilities.remap = true;
                        spec.capabilities.macros = false;
                        spec.catalog_source = "RedDragon EVision vendor HID probe (usage FF1C/0092)".into();
                        data.protocol = "RedDragon EVision HID · 64-byte vendor reports (command 0x04)".into();
                        data.note = "Lighting, per-key colours and single-key remaps use the EVision vendor protocol. Onboard macros and hardware profiles are not documented for this layout and are not shown. The keyboard has no verified polling-rate command.".into();
                        data.reddragon = Some(rd);
                    }
                    Err(e) => {
                        data.note = format!(
                            "EVision vendor interface answered but the lighting state read failed ({e}); only standard HID controls are shown."
                        );
                    }
                }
            }
        }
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

// ---------------------------------------------------------------------------
// RedDragon EVision 64-byte vendor protocol (usage page FF1C, usage 0092)
// ---------------------------------------------------------------------------

/// Build one EVision 64-byte request. byte 0 = report ID 4, bytes 1..3 = LE16 checksum of
/// bytes 3..64, byte 3 = command, byte 4 = length (read: requested byte count, write: data
/// length), bytes 5..7 = LE16 memory offset, byte 7 = status (0 on requests), bytes 8.. data.
pub fn evision_packet(cmd: u8, param: u8, offset: u16, data: &[u8]) -> [u8; 64] {
    let mut p = [0u8; 64];
    p[0] = 0x04;
    p[3] = cmd;
    p[4] = if data.is_empty() { param } else { data.len() as u8 };
    p[5] = (offset & 0xFF) as u8;
    p[6] = (offset >> 8) as u8;
    let take = data.len().min(56);
    p[8..8 + take].copy_from_slice(&data[..take]);
    let sum: u16 = p[3..64].iter().map(|b| *b as u16).sum();
    p[1] = (sum & 0xFF) as u8;
    p[2] = (sum >> 8) as u8;
    p
}

static EVISION_IO: Mutex<()> = Mutex::new(());
thread_local! {
    static EVISION_IO_DEPTH: Cell<u32> = Cell::new(0);
    static EVISION_IO_GUARD: RefCell<Option<std::sync::MutexGuard<'static, ()>>> = RefCell::new(None);
}

/// Re-entrant EVision I/O lock. One command, or a whole multi-packet operation, holds it so
/// live colour frames from the animation thread never interleave with flash writes.
fn evision_lock() -> EvisLock {
    let depth = EVISION_IO_DEPTH.with(|d| d.get());
    if depth == 0 {
        let guard = EVISION_IO.lock().unwrap_or_else(|e| e.into_inner());
        EVISION_IO_GUARD.with(|slot| *slot.borrow_mut() = Some(guard));
    }
    EVISION_IO_DEPTH.with(|d| d.set(depth + 1));
    EvisLock
}

struct EvisLock;

impl Drop for EvisLock {
    fn drop(&mut self) {
        let depth = EVISION_IO_DEPTH.with(|d| {
            let n = d.get().saturating_sub(1);
            d.set(n);
            n
        });
        if depth == 0 {
            EVISION_IO_GUARD.with(|slot| {
                let _ = slot.borrow_mut().take();
            });
        }
    }
}

fn evision_command(path: &str, cmd: u8, param: u8, offset: u16, data: &[u8]) -> Result<Vec<u8>, String> {
    let _io = evision_lock();
    let req = evision_packet(cmd, param, offset, data);
    let reply = platform::reddragon_hid_exchange(path, &req)?;
    if reply[0] != 0x04 {
        return Err(format!("EVision reply has report ID 0x{:02X} (wanted 0x04).", reply[0]));
    }
    if reply[7] != 0 {
        return Err(format!("EVision command 0x{cmd:02X} failed with status 0x{:02X}.", reply[7]));
    }
    let n = (reply[4] as usize).min(56).min(reply.len().saturating_sub(8));
    Ok(reply[8..8 + n].to_vec())
}

fn evision_read(path: &str, cmd: u8, offset: u16, total: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while out.len() < total {
        let want = (total - out.len()).min(56);
        let off = offset.saturating_add(out.len() as u16);
        let chunk = evision_command(path, cmd, want as u8, off, &[])?;
        if chunk.is_empty() {
            return Err(format!("EVision read returned no data at offset 0x{off:04X}."));
        }
        out.extend_from_slice(&chunk);
        if chunk.len() > want {
            out.truncate(total);
        }
    }
    out.truncate(total);
    Ok(out)
}

fn evision_write(path: &str, cmd: u8, offset: u16, data: &[u8]) -> Result<(), String> {
    if data.len() > 56 {
        return Err("EVision write packet is longer than 56 data bytes.".into());
    }
    evision_command(path, cmd, data.len() as u8, offset, data)?;
    Ok(())
}

/// Decode and validate an 8-byte EVision lighting header.
pub fn parse_evision_header(hdr: &[u8]) -> Result<(u8, u8, u8, u8, u8, Rgb), String> {
    if hdr.len() < 8 {
        return Err("EVision lighting header is shorter than 8 bytes.".into());
    }
    let mode = hdr[0];
    if !(REDDRAGON_MODES.iter().any(|(m, _)| *m == mode)) {
        return Err(format!("Unsupported EVision lighting mode 0x{mode:02X} in the lighting header."));
    }
    if hdr[1] > 5 {
        return Err(format!("EVision brightness {} is outside 0..5.", hdr[1]));
    }
    if hdr[2] > 5 {
        return Err(format!("EVision speed {} is outside 0..5.", hdr[2]));
    }
    Ok((mode, hdr[1], hdr[2], hdr[3], hdr[4], [hdr[5], hdr[6], hdr[7]]))
}

fn evision_header_bytes(s: &RedDragonSettings) -> [u8; 8] {
    [s.mode, s.brightness.min(5), s.speed.min(5), s.direction, s.multicolor, s.color[0], s.color[1], s.color[2]]
}

/// Read the lighting header (offset 0, 8 bytes) from an EVision keyboard.
pub fn reddragon_read_header(path: &str) -> Result<Vec<u8>, String> {
    evision_read(path, 0x05, 0, 8)
}

/// Read the 126 per-key colours (378 bytes) with command 0x10.
pub fn reddragon_read_colors(path: &str) -> Result<Vec<Rgb>, String> {
    let raw = evision_read(path, 0x10, 0, EVISION_LED_COUNT * 3)?;
    if raw.len() < EVISION_LED_COUNT * 3 {
        return Err(format!("EVision per-key colour read returned {} bytes; expected 378.", raw.len()));
    }
    Ok(raw.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Read the 126-entry key table at offset 0xC0 (378 bytes).
pub fn reddragon_read_key_table(path: &str) -> Result<Vec<[u8; 3]>, String> {
    let raw = evision_read(path, 0x05, 0xC0, EVISION_LED_COUNT * 3)?;
    if raw.len() < EVISION_LED_COUNT * 3 {
        return Err(format!("EVision key table read returned {} bytes; expected 378.", raw.len()));
    }
    Ok(raw.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Read the full 128-entry key table (384 bytes at offset 0xC0). Entries 126 and 127 hold
/// Keypad Enter (02 02 58) and Keypad Comma on the K582RGB V2 board; the live colour frame
/// (command 0x12) uses these same 128 indices.
pub fn reddragon_read_live_table(path: &str) -> Result<Vec<[u8; 3]>, String> {
    let _io = evision_lock();
    let raw = evision_read(path, 0x05, 0xC0, EVISION_LIVE_BYTES)?;
    if raw.len() < EVISION_LIVE_BYTES {
        return Err(format!("EVision live key-table read returned {} bytes; expected {}.", raw.len(), EVISION_LIVE_BYTES));
    }
    Ok(raw.chunks_exact(3).take(EVISION_KEY_TABLE_ENTRIES).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Read caps (command 0x03) and the full lighting/key state. The caller only gets a result
/// when the header validates, so a random vendor collection can never turn on controls.
pub fn reddragon_read_state(path: &str, vendor_interface: usize) -> Result<RedDragonDevice, String> {
    let _io = evision_lock();
    let caps = evision_command(path, 0x03, 7, 0, &[])?;
    let hdr = reddragon_read_header(path)?;
    let (mode, brightness, speed, direction, multicolor, color) = parse_evision_header(&hdr)?;
    let table = reddragon_read_key_table(path)?;
    let live_table = reddragon_read_live_table(path)?;
    let keys = reddragon_read_colors(path)?;
    Ok(RedDragonDevice {
        evision: true,
        vendor_interface,
        caps,
        mode,
        brightness,
        speed,
        direction,
        multicolor,
        color,
        keys,
        keys_table: table,
        live_table,
    })
}

/// Write the lighting header between begin (0x01) and end (0x02) commands, then read it back.
pub fn reddragon_write_header(path: &str, s: &RedDragonSettings) -> Result<String, String> {
    let _io = evision_lock();
    let hdr = evision_header_bytes(s);
    evision_command(path, 0x01, 0, 0, &[]).map_err(|e| format!("EVision begin failed: {e}"))?;
    let res = evision_write(path, 0x06, 0, &hdr);
    let end = evision_command(path, 0x02, 0, 0, &[]);
    res.map_err(|e| format!("EVision header write failed: {e}"))?;
    end.map_err(|e| format!("EVision end failed: {e}"))?;
    let back = reddragon_read_header(path)?;
    if back.len() < 8 || back[..8] != hdr {
        return Err(format!("Lighting header read-back mismatch: read {:02X?}, wrote {:02X?}.", &back[..back.len().min(8)], hdr));
    }
    let name = REDDRAGON_MODES.iter().find(|(m, _)| *m == s.mode).map(|(_, n)| *n).unwrap_or("mode");
    Ok(format!("Keyboard lighting read back: {name}, brightness {}, speed {}, RGB {},{} ,{}.", s.brightness.min(5), s.speed.min(5), s.color[0], s.color[1], s.color[2]))
}

/// True for each 54-byte LED packet whose RGB bytes differ between two colour lists.
pub fn evision_changed_packets(old: &[Rgb], new: &[Rgb]) -> [bool; 7] {
    let mut out = [false; 7];
    for (p, flag) in out.iter_mut().enumerate() {
        let start = p * 18;
        let end = (start + 18).min(EVISION_LED_COUNT);
        for i in start..end {
            if old.get(i) != new.get(i) {
                *flag = true;
            }
        }
    }
    out
}

/// Write the changed 54-byte per-key colour packets (command 0x11, offsets 0, 54, ... 324)
/// between begin/end, then read all 126 colours back and compare.
pub fn reddragon_write_colors(path: &str, keys: &[Rgb], changed: Option<&[bool; 7]>) -> Result<String, String> {
    reddragon_write_colors_bracket(path, keys, changed, None)
}

/// Same as `reddragon_write_colors`, optionally writing the lighting header (mode 20 and its
/// fields) inside the same begin/end bracket as the colour packets, as the EVision layout
/// expects when switching to per-key colours. Both colours and header are read back.
pub fn reddragon_write_colors_bracket(path: &str, keys: &[Rgb], changed: Option<&[bool; 7]>, header: Option<&RedDragonSettings>) -> Result<String, String> {
    if keys.len() != EVISION_LED_COUNT {
        return Err(format!("Per-key colour list has {} entries; expected 126.", keys.len()));
    }
    let _io = evision_lock();
    let mut any = false;
    let mut flat = Vec::with_capacity(EVISION_LED_COUNT * 3);
    for c in keys {
        flat.extend_from_slice(c);
    }
    evision_command(path, 0x01, 0, 0, &[]).map_err(|e| format!("EVision begin failed: {e}"))?;
    let mut write_err = None;
    for p in 0..7usize {
        if let Some(ch) = changed {
            if !ch[p] {
                continue;
            }
        }
        any = true;
        let off = (p * 54) as u16;
        if let Err(e) = evision_write(path, 0x11, off, &flat[p * 54..p * 54 + 54]) {
            write_err = Some(format!("EVision colour write failed at offset {off}: {e}"));
            break;
        }
    }
    let mut header_written = false;
    if write_err.is_none() {
        if let Some(h) = header {
            if let Err(e) = evision_write(path, 0x06, 0, &evision_header_bytes(h)) {
                write_err = Some(format!("EVision header write inside the colour bracket failed: {e}"));
            } else {
                header_written = true;
            }
        }
    }
    let end = evision_command(path, 0x02, 0, 0, &[]);
    if let Some(e) = write_err {
        return Err(e);
    }
    end.map_err(|e| format!("EVision end failed: {e}"))?;
    if !any && !header_written {
        return Ok("No per-key colour packet changed.".into());
    }
    if any {
        let back = reddragon_read_colors(path)?;
        if back != keys {
            let bad = back.iter().zip(keys.iter()).position(|(a, b)| a != b).unwrap_or(0);
            return Err(format!("Per-key colour read-back mismatch at LED {bad}: device has {:?}, wrote {:?}.", back[bad], keys[bad]));
        }
    }
    if let Some(h) = header {
        let want = evision_header_bytes(h);
        let back = reddragon_read_header(path)?;
        if back.len() < 8 || back[..8] != want {
            return Err(format!("Lighting header read-back mismatch after per-key write: read {:02X?}, wrote {:02X?}.", &back[..back.len().min(8)], want));
        }
    }
    Ok(if any {
        if header_written { "Per-key colours and lighting mode written and read back from the keyboard.".into() } else { "Per-key colours written and read back from the keyboard.".into() }
    } else {
        "Lighting header written and read back from the keyboard.".into()
    })
}

/// Write changed key-table entries (3 bytes each) at 0xC0 + index * 3, then read them back.
pub fn reddragon_write_key_entries(path: &str, changed: &[(usize, [u8; 3])]) -> Result<String, String> {
    if changed.is_empty() {
        return Ok("No key-table entry changed.".into());
    }
    let _io = evision_lock();
    evision_command(path, 0x01, 0, 0, &[]).map_err(|e| format!("EVision begin failed: {e}"))?;
    let mut write_err = None;
    for (idx, entry) in changed {
        if *idx >= EVISION_LED_COUNT {
            write_err = Some(format!("Key-table index {idx} is outside 0..126."));
            break;
        }
        let off = 0xC0u16 + (*idx * 3) as u16;
        if let Err(e) = evision_write(path, 0x06, off, entry) {
            write_err = Some(format!("Key-table write failed at index {idx}: {e}"));
            break;
        }
    }
    let end = evision_command(path, 0x02, 0, 0, &[]);
    if let Some(e) = write_err {
        return Err(e);
    }
    end.map_err(|e| format!("EVision end failed: {e}"))?;
    let table = reddragon_read_key_table(path)?;
    for (idx, entry) in changed {
        if table.get(*idx) != Some(entry) {
            return Err(format!("Key-table read-back mismatch at index {idx}: device has {:02X?}, wrote {:02X?}.", table.get(*idx), entry));
        }
    }
    Ok(format!("{} key-table {} written and read back.", changed.len(), if changed.len() == 1 { "entry" } else { "entries" }))
}

/// Packet layout of a live-colour frame write (command 0x12): (offset, start, length) for
/// slices of at most 56 bytes, in order.
pub fn evision_live_chunks(total: usize) -> Vec<(u16, usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < total {
        let n = (total - pos).min(56);
        out.push((pos as u16, pos, n));
        pos += n;
    }
    out
}

/// Write one 384-byte live-colour frame (command 0x12, RAM only) in 56-byte packets. The
/// animation thread re-sends a frame about every 40 ms and ends with command 0x13.
pub fn reddragon_write_live_frame(path: &str, frame: &[u8]) -> Result<(), String> {
    if frame.len() != EVISION_LIVE_BYTES {
        return Err(format!("EVision live frame has {} bytes; expected {}.", frame.len(), EVISION_LIVE_BYTES));
    }
    let _io = evision_lock();
    for (off, start, len) in evision_live_chunks(frame.len()) {
        evision_command(path, EVISION_CMD_LIVE, len as u8, off, &frame[start..start + len])?;
    }
    Ok(())
}

/// End EVision live colours (command 0x13). The keyboard returns to its stored lighting:
/// the mode 20 per-key colours or the active firmware effect.
pub fn reddragon_end_live(path: &str) -> Result<(), String> {
    let _io = evision_lock();
    evision_command(path, EVISION_CMD_LIVE_END, 0, 0, &[])?;
    Ok(())
}

/// Human-readable label for a 3-byte EVision key-table entry.
pub fn reddragon_key_label(e: [u8; 3]) -> String {
    match e[0] {
        0x02 => match e[1] {
            0x02 => {
                if e[2] == 0 {
                    "(empty)".into()
                } else {
                    hid_key_usage_name(e[2])
                }
            }
            0x01 => {
                if e[2] == 0 {
                    "(empty)".into()
                } else {
                    let names: Vec<&str> = REDDRAGON_MODIFIER_CHOICES
                        .iter()
                        .filter(|(b, _)| e[2] & *b != 0)
                        .map(|(_, n)| *n)
                        .collect();
                    if names.is_empty() {
                        format!("Modifier 0x{:02X}", e[2])
                    } else {
                        format!("{} (modifier)", names.join(" + "))
                    }
                }
            }
            _ => format!("Key entry {:02X} {:02X} {:02X}", e[0], e[1], e[2]),
        },
        0x03 => media_usage_name(((e[1] as u16) << 8) | e[2] as u16),
        0x05 => format!("Fn 0x{:02X} {:02X}", e[1], e[2]),
        0xD0 => format!("Special D0 {:02X} {:02X}", e[1], e[2]),
        _ => format!("Entry {:02X} {:02X} {:02X}", e[0], e[1], e[2]),
    }
}

pub const REDDRAGON_MODIFIER_CHOICES: &[(u8, &str)] = &[
    (0x01, "Left Ctrl"),
    (0x02, "Left Shift"),
    (0x04, "Left Alt"),
    (0x08, "Left Win"),
    (0x10, "Right Ctrl"),
    (0x20, "Right Shift"),
    (0x40, "Right Alt"),
    (0x80, "Right Win"),
];

pub const REDDRAGON_MEDIA_CHOICES: &[(u16, &str)] = &[
    (0x00CD, "Play / Pause"),
    (0x00B5, "Next track"),
    (0x00B6, "Previous track"),
    (0x00B7, "Stop"),
    (0x00E2, "Mute"),
    (0x00E9, "Volume up"),
    (0x00EA, "Volume down"),
    (0x0183, "Media player"),
    (0x018A, "E-mail"),
    (0x0192, "Calculator"),
    (0x0194, "My computer"),
    (0x0196, "Browser home"),
    (0x0221, "Browser search"),
    (0x0223, "Browser back"),
    (0x0224, "Browser forward"),
    (0x0225, "Browser stop"),
    (0x0226, "Browser refresh"),
    (0x0227, "Browser favorites"),
];

/// HID keyboard usages offered in the key-remap list.
pub fn reddragon_key_usage_choices() -> Vec<u8> {
    let mut v: Vec<u8> = Vec::new();
    v.extend(0x04u8..=0x38);
    v.push(0x39);
    v.extend(0x3A..=0x52);
    v.extend(0x53..=0x67);
    v.extend(0x68..=0x73);
    v
}

pub fn reddragon_entry_is_win(e: [u8; 3]) -> bool {
    e[0] == 0x02 && e[1] == 0x01 && (e[2] == 0x08 || e[2] == 0x80)
}

pub fn reddragon_disabled_entry() -> [u8; 3] {
    [0x02, 0x02, 0x00]
}

/// Write the standard HID keyboard LED output report (bit 0 Num Lock, bit 1 Caps Lock,
/// bit 2 Scroll Lock) to a RedDragon keyboard.
pub fn write_standard_leds(path: &str, _vid: u16, led_byte: u8) -> Result<String, String> {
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

    #[test]
    fn logitech_button_actions_and_led_blocks_roundtrip() {
        let actions = vec![
            ButtonAction::Disabled,
            ButtonAction::MouseClick(5),
            ButtonAction::Key { modifiers: 0x05, key: 0x06 },
            ButtonAction::Media(0x00CD),
            ButtonAction::DpiShift,
            ButtonAction::DpiUp,
            ButtonAction::DpiDown,
            ButtonAction::DpiCycle,
            ButtonAction::DpiDefault,
            ButtonAction::CycleProfile,
            ButtonAction::GShift,
            ButtonAction::TiltLeft,
            ButtonAction::TiltRight,
            ButtonAction::ScrollUp,
            ButtonAction::ScrollDown,
            ButtonAction::Raw([0x90, 0x0C, 0xFF, 0xFF]),
        ];
        for a in actions {
            let bytes = a.encode();
            assert_eq!(ButtonAction::decode(bytes), a, "round trip {a:?}");
        }
        assert_eq!(ButtonAction::decode([0x80, 0x01, 0x00, 0x01]), ButtonAction::MouseClick(1));
        assert_eq!(ButtonAction::decode([0x90, 0x00, 0x00, 0x00]), ButtonAction::Disabled);
        assert_eq!(ButtonAction::decode([0x90, 0x07, 0x00, 0x00]), ButtonAction::DpiShift);
        assert_eq!(ButtonAction::decode([0x90, 0x0A, 0x00, 0x00]), ButtonAction::CycleProfile);
        assert!(ButtonAction::Key { modifiers: 0x01, key: 0x04 }.label().contains("Ctrl + A"));
        assert_eq!(ButtonAction::Media(0x00B5).label(), "Next track");

        let static_l = MouseZoneLighting { effect: MouseZoneEffect::Static, color: [1, 2, 3], period_ms: 8000, intensity: 100 };
        let b = encode_led_block(&static_l);
        assert_eq!(&b[..5], &[1, 1, 2, 3, 0]);
        assert_eq!(parse_led_block(&b).effect, MouseZoneEffect::Static);
        assert_eq!(parse_led_block(&b).color, [1, 2, 3]);
        let cycle_l = MouseZoneLighting { effect: MouseZoneEffect::Cycle, color: [0, 0, 0], period_ms: 8000, intensity: 100 };
        let cb = encode_led_block(&cycle_l);
        assert_eq!(cb, [3, 0, 0, 0, 0, 0, 0x1F, 0x40, 100, 0, 0], "matches the G HUB cycle block read from the mouse");
        let parsed = parse_led_block(&cb);
        assert_eq!(parsed.effect, MouseZoneEffect::Cycle);
        assert_eq!(parsed.period_ms, 8000);
        assert_eq!(parsed.intensity, 100);
        let breath = MouseZoneLighting { effect: MouseZoneEffect::Breathing, color: [9, 8, 7], period_ms: 3000, intensity: 50 };
        let bb = encode_led_block(&breath);
        let pb = parse_led_block(&bb);
        assert_eq!((pb.effect, pb.color, pb.period_ms, pb.intensity), (MouseZoneEffect::Breathing, [9, 8, 7], 3000, 50));
        assert_eq!(parse_led_block(&[0; 11]).effect, MouseZoneEffect::Off);
    }

    #[test]
    fn logitech_profile_parser_reads_the_real_sector_layout() {
        let mut buf = vec![0xFFu8; 255];
        buf[0] = 2; // 500 Hz
        buf[1] = 2; // default stage 3
        buf[2] = 0; // shift stage 1
        for (i, dpi) in [1200u16, 2400, 3200, 6400, 0].iter().enumerate() {
            buf[3 + i * 2] = (*dpi & 0xFF) as u8;
            buf[4 + i * 2] = (*dpi >> 8) as u8;
        }
        buf[32..36].copy_from_slice(&[0x80, 0x01, 0x00, 0x01]);
        buf[32 + 20..32 + 24].copy_from_slice(&[0x90, 0x07, 0x00, 0x00]);
        buf[32 + 24..32 + 28].copy_from_slice(&[0x90, 0x00, 0x00, 0x00]);
        buf[32 + 32..32 + 36].copy_from_slice(&[0x90, 0x0A, 0x00, 0x00]);
        for i in 0..11 {
            buf[96 + i * 4..100 + i * 4].copy_from_slice(&[0x80, 0x00, 0xFF, 0xFF]);
        }
        buf[96 + 20..96 + 24].copy_from_slice(&[0x80, 0x02, 0x05, 0x06]);
        for (i, ch) in "Test".encode_utf16().enumerate() {
            buf[160 + i * 2] = (ch & 0xFF) as u8;
            buf[160 + i * 2 + 1] = (ch >> 8) as u8;
        }
        buf[160 + 8] = 0;
        buf[160 + 9] = 0;
        buf[208..219].copy_from_slice(&[3, 0, 0, 0, 0, 0, 0x1F, 0x40, 100, 0, 0]);
        buf[219..230].copy_from_slice(&[1, 0, 108, 255, 0, 0, 0, 0, 0, 0, 0]);
        let crc = onboard_crc16(&buf[..253]);
        buf[253] = (crc >> 8) as u8;
        buf[254] = crc as u8;
        let p = parse_logitech_profile(1, 1, true, &buf).expect("parse");
        assert!(p.valid_crc);
        assert_eq!(p.name, "Test");
        assert_eq!(p.report_rate_hz, 500);
        assert_eq!(p.dpi_slots, vec![1200, 2400, 3200, 6400, 0]);
        assert_eq!(p.default_dpi_index, 2);
        assert_eq!(p.shift_dpi_index, 0);
        assert_eq!(p.buttons[0], ButtonAction::MouseClick(1));
        assert_eq!(p.buttons[5], ButtonAction::DpiShift);
        assert_eq!(p.buttons[6], ButtonAction::Disabled);
        assert_eq!(p.buttons[8], ButtonAction::CycleProfile);
        assert_eq!(p.shifted_buttons[5], ButtonAction::Key { modifiers: 0x05, key: 0x06 });
        assert_eq!(p.led_blocks[0][0], 3);
        assert_eq!(p.led_blocks[1], [1, 0, 108, 255, 0, 0, 0, 0, 0, 0, 0]);
        // Corrupt one data byte: CRC must fail and the parser must mark it invalid.
        buf[40] ^= 0xFF;
        assert!(!parse_logitech_profile(1, 1, true, &buf).unwrap().valid_crc);
    }

    #[test]
    fn evision_packets_header_and_colour_packets_follow_the_protocol() {
        let p = evision_packet(0x06, 0, 0xC0, &[0x02, 0x02, 0x04]);
        assert_eq!(p[0], 0x04);
        assert_eq!(p[3], 0x06);
        assert_eq!(p[4], 3);
        assert_eq!(p[5], 0xC0);
        assert_eq!(p[6], 0x00);
        assert_eq!(&p[8..11], &[0x02, 0x02, 0x04]);
        let sum: u16 = p[3..64].iter().map(|b| *b as u16).sum();
        assert_eq!(u16::from_le_bytes([p[1], p[2]]), sum, "LE16 checksum covers bytes 3..63");
        let r = evision_packet(0x10, 56, 0x38, &[]);
        assert_eq!((r[3], r[4], r[5], r[6]), (0x10, 56, 0x38, 0));

        let hdr = [3u8, 2, 5, 255, 0, 160, 160, 164];
        let parsed = parse_evision_header(&hdr).unwrap();
        assert_eq!(parsed, (3, 2, 5, 255, 0, [160, 160, 164]));
        assert!(parse_evision_header(&[0, 2, 5, 0, 0, 0, 0, 0]).is_err());
        assert!(parse_evision_header(&[19, 2, 5, 0, 0, 0, 0, 0]).is_err());
        assert!(parse_evision_header(&[6, 6, 5, 0, 0, 0, 0, 0]).is_err());
        assert!(parse_evision_header(&[6, 2, 6, 0, 0, 0, 0, 0]).is_err());
        assert!(parse_evision_header(&[6, 2, 5, 0]).is_err());
        assert!(parse_evision_header(&[20, 0, 0, 0, 0, 0, 0, 0]).is_ok());

        let old = vec![[0u8, 0, 0]; 126];
        let mut new = old.clone();
        new[0] = [1, 0, 0];
        new[55] = [0, 1, 0];
        new[125] = [0, 0, 1];
        assert_eq!(evision_changed_packets(&old, &new), [true, false, false, true, false, false, true]);
        assert_eq!(evision_changed_packets(&new, &new), [false; 7]);
    }

    #[test]
    fn reddragon_key_labels_and_win_detection() {
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x29]), "Esc");
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x04]), "A");
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x00]), "(empty)");
        assert_eq!(reddragon_key_label([0x03, 0x00, 0xCD]), "Play / Pause");
        assert_eq!(reddragon_key_label([0x02, 0x01, 0x02]), "Left Shift (modifier)");
        assert!(reddragon_key_label([0xD0, 0xA2, 0x01]).contains("Special"));
        assert!(reddragon_entry_is_win([0x02, 0x01, 0x08]));
        assert!(reddragon_entry_is_win([0x02, 0x01, 0x80]));
        assert!(!reddragon_entry_is_win([0x02, 0x01, 0x04]));
        assert_eq!(reddragon_disabled_entry(), [0x02, 0x02, 0x00]);
        // Real K582RGB V2 base entries observed on this PC.
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x2B]), "Tab");
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x1E]), "1");
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x14]), "Q");
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x3A]), "F1");
    }

    #[test]
    fn live_colour_frame_is_128_entries_in_56_byte_packets() {
        assert_eq!(EVISION_KEY_TABLE_ENTRIES, 128);
        assert_eq!(EVISION_LIVE_BYTES, 384);
        let chunks = evision_live_chunks(EVISION_LIVE_BYTES);
        assert_eq!(
            chunks,
            vec![(0, 0, 56), (56, 56, 56), (112, 112, 56), (168, 168, 56), (224, 224, 56), (280, 280, 56), (336, 336, 48)]
        );
        assert_eq!(chunks.iter().map(|(_, _, n)| *n).sum::<usize>(), EVISION_LIVE_BYTES);
        // Command 0x12 packet: report ID 4, command 0x12, length = data length, little-endian offset.
        let req = evision_packet(EVISION_CMD_LIVE, 56, 336, &[7u8; 56]);
        assert_eq!(req[0], 0x04);
        assert_eq!(req[3], 0x12);
        assert_eq!(req[4], 56);
        assert_eq!(req[5], 0x50);
        assert_eq!(req[6], 0x01);
        // End command 0x13 carries no data.
        let end = evision_packet(EVISION_CMD_LIVE_END, 0, 0, &[]);
        assert_eq!(end[3], 0x13);
        assert_eq!(end[4], 0);
        // Keypad Enter is key-table entry 126 (02 02 58) and the label function names it.
        assert_eq!(reddragon_key_label([0x02, 0x02, 0x58]), "Keypad Enter");
    }
}
