//! Clean-room Razer control protocol.
//!
//! USB HID: 90-byte feature report, little-endian host, CRC = XOR of bytes 2..=87.
//! BLE: 8-byte framed protocol used by newer wireless models (v3.0 V2 layout),
//! plus the legacy header-only discovery frames captured in the public notes.

use crate::core::macro_engine::parse_keystroke;
use crate::core::model::{DeviceSpec, EffectKind, EffectSpec, MappingAction, Rgb, WaveDirection};

pub const REPORT_LEN: usize = 90;
pub const ARG_LEN: usize = 80;
pub const REPORT_ID: u8 = 0x00;

pub const STATUS_NEW: u8 = 0x00;
pub const STATUS_BUSY: u8 = 0x01;
pub const STATUS_SUCCESS: u8 = 0x02;
pub const STATUS_FAILURE: u8 = 0x03;
pub const STATUS_TIMEOUT: u8 = 0x04;
pub const STATUS_UNSUPPORTED: u8 = 0x05;

pub fn status_name(status: u8) -> &'static str {
    match status {
        STATUS_NEW => "New command",
        STATUS_BUSY => "Busy",
        STATUS_SUCCESS => "Success",
        STATUS_FAILURE => "Failure",
        STATUS_TIMEOUT => "Timeout",
        STATUS_UNSUPPORTED => "Not supported",
        _ => "Unknown status",
    }
}

/// XOR checksum over a slice. For a full report, pass bytes 2..88.
pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, b| acc ^ *b)
}

/// Report checksum: XOR of bytes 2 through 87 inclusive.
pub fn report_checksum(bytes: &[u8; REPORT_LEN]) -> u8 {
    checksum(&bytes[2..88])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RazerReport {
    pub status: u8,
    pub transaction_id: u8,
    pub remaining_packets: u16,
    pub protocol_type: u8,
    pub data_size: u8,
    pub command_class: u8,
    pub command_id: u8,
    pub arguments: [u8; ARG_LEN],
    pub crc: u8,
    pub reserved: u8,
}

impl RazerReport {
    pub fn request(transaction_id: u8, command_class: u8, command_id: u8, args: &[u8]) -> Result<Self, String> {
        Self::build(STATUS_NEW, transaction_id, command_class, command_id, args)
    }

    pub fn response(transaction_id: u8, command_class: u8, command_id: u8, args: &[u8]) -> Result<Self, String> {
        Self::build(STATUS_SUCCESS, transaction_id, command_class, command_id, args)
    }

    fn build(status: u8, transaction_id: u8, command_class: u8, command_id: u8, args: &[u8]) -> Result<Self, String> {
        if args.len() > ARG_LEN {
            return Err(format!(
                "Razer report arguments are limited to {ARG_LEN} bytes; got {}",
                args.len()
            ));
        }
        let mut arguments = [0u8; ARG_LEN];
        arguments[..args.len()].copy_from_slice(args);
        let mut report = Self {
            status,
            transaction_id,
            remaining_packets: 0,
            protocol_type: 0,
            data_size: args.len() as u8,
            command_class,
            command_id,
            arguments,
            crc: 0,
            reserved: 0,
        };
        report.crc = report.compute_crc();
        Ok(report)
    }

    pub fn with_data_size(mut self, data_size: u8) -> Self {
        self.data_size = data_size;
        self.crc = self.compute_crc();
        self
    }

    pub fn with_transaction(mut self, transaction_id: u8) -> Self {
        self.transaction_id = transaction_id;
        self.crc = self.compute_crc();
        self
    }

    pub fn compute_crc(&self) -> u8 {
        let bytes = self.to_bytes();
        report_checksum(&bytes)
    }

    pub fn to_bytes(&self) -> [u8; REPORT_LEN] {
        let mut out = [0u8; REPORT_LEN];
        out[0] = self.status;
        out[1] = self.transaction_id;
        out[2..4].copy_from_slice(&self.remaining_packets.to_be_bytes());
        out[4] = self.protocol_type;
        out[5] = self.data_size;
        out[6] = self.command_class;
        out[7] = self.command_id;
        out[8..88].copy_from_slice(&self.arguments);
        out[88] = self.crc;
        out[89] = self.reserved;
        out
    }

    pub fn from_bytes(bytes: &[u8; REPORT_LEN]) -> Self {
        let mut arguments = [0u8; ARG_LEN];
        arguments.copy_from_slice(&bytes[8..88]);
        Self {
            status: bytes[0],
            transaction_id: bytes[1],
            remaining_packets: u16::from_be_bytes([bytes[2], bytes[3]]),
            protocol_type: bytes[4],
            data_size: bytes[5],
            command_class: bytes[6],
            command_id: bytes[7],
            arguments,
            crc: bytes[88],
            reserved: bytes[89],
        }
    }

    pub fn crc_valid(&self) -> bool {
        let bytes = self.to_bytes();
        report_checksum(&bytes) == self.crc
    }

    /// Response payload limited by the advertised data size.
    pub fn response_args(&self) -> &[u8] {
        let n = (self.data_size as usize).min(ARG_LEN);
        &self.arguments[..n]
    }

    pub fn response_bytes(&self) -> &[u8] {
        let n = ((self.data_size as usize) + 8).min(REPORT_LEN);
        // Cannot return a slice of a temporary, so callers that need exact
        // bytes use `to_bytes()`. Keep this helper for full argument slices.
        &self.arguments[..n.saturating_sub(8)]
    }
}

/// Format a slice as space-separated lower-case hex.
pub fn hex_compact(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// Multi-line hex dump with 16-byte rows and offsets.
pub fn hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:04x}  ", row * 16));
        for (i, b) in chunk.iter().enumerate() {
            out.push_str(&format!("{b:02x} "));
            if i == 7 {
                out.push(' ');
            }
        }
        for _ in chunk.len()..16 {
            out.push_str("   ");
        }
        out.push_str(" |");
        for b in chunk {
            let c = *b as char;
            out.push(if c.is_ascii_graphic() || c == ' ' { c } else { '.' });
        }
        out.push_str("|\n");
    }
    out
}

pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if cleaned.len() % 2 != 0 {
        return Err("Hex input needs an even number of digits.".into());
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

// ---------------------------------------------------------------------------
// Transaction ID helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionPolicy {
    Auto,
    Fixed(u8),
}

impl TransactionPolicy {
    pub fn label(self) -> String {
        match self {
            Self::Auto => "Auto (device family)".into(),
            Self::Fixed(tx) => format!("0x{tx:02X}"),
        }
    }
}

pub fn auto_transaction_id(pid: u16) -> u8 {
    // OpenRazer facts win: the transaction id from the model's confirmed command switch.
    if let Some(f) = crate::driver::openrazer_facts::facts(pid) {
        if let Some(l) = f.lighting {
            return l.tx;
        }
    }
    match pid {
        // Modern wired/wireless families seen with 0x1F in public captures.
        0x008A | 0x0098 | 0x009C | 0x0099 | 0x00A5 | 0x00A6 | 0x00AB | 0x00B2 | 0x00B6 | 0x00B8
        | 0x00B9 | 0x00C0 | 0x00C1 | 0x00CC | 0x00CD | 0x00D6 | 0x00D7 | 0x00D9 | 0x0555
        | 0x0556 | 0x056B | 0x056C | 0x0497 | 0x0498 | 0x04A4 | 0x04A5 | 0x04B2 => 0x1F,
        // Extended-protocol legacy group.
        0x0016 | 0x003E | 0x0084 | 0x0085 | 0x0086 | 0x0088 | 0x0089 | 0x0040 | 0x004C | 0x004F => 0x3F,
        // Wireless keyboard dongles.
        0x025C | 0x0290 | 0x0296 | 0x02D2 | 0x02D5 => 0x9F,
        _ => 0xFF,
    }
}

// ---------------------------------------------------------------------------
// USB HID command builders
// ---------------------------------------------------------------------------

/// Variable-store and LED selectors from the public OpenRazer protocol tables.
pub const NOSTORE: u8 = 0x00;
pub const VARSTORE: u8 = 0x01;
pub const ZERO_LED: u8 = 0x00;
/// Backlight LED selector that keyboards use for extended-matrix effect and brightness commands.
pub const BACKLIGHT_LED: u8 = 0x05;

pub fn get_firmware(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x00, 0x81, &[0x00, 0x00])
}

pub fn get_serial(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x00, 0x82, &[0u8; 22])
}

pub fn get_device_mode(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x00, 0x84, &[0x00, 0x00])
}

pub fn set_device_mode(transaction_id: u8, driver_mode: bool) -> Result<RazerReport, String> {
    let mode = if driver_mode { 0x03 } else { 0x00 };
    RazerReport::request(transaction_id, 0x00, 0x04, &[mode, 0x00])
}

pub fn polling_rate_code(hz: u16) -> Option<u8> {
    match hz {
        1000 => Some(0x01),
        500 => Some(0x02),
        125 => Some(0x08),
        _ => None,
    }
}

pub fn high_polling_code(hz: u16) -> Option<u8> {
    match hz {
        8000 => Some(0x01),
        4000 => Some(0x02),
        2000 => Some(0x04),
        1000 => Some(0x08),
        500 => Some(0x10),
        250 => Some(0x20),
        125 => Some(0x40),
        _ => None,
    }
}

pub fn high_polling_hz(code: u8) -> Option<u16> {
    match code {
        0x01 => Some(8000),
        0x02 => Some(4000),
        0x04 => Some(2000),
        0x08 => Some(1000),
        0x10 => Some(500),
        0x20 => Some(250),
        0x40 => Some(125),
        _ => None,
    }
}

pub fn std_polling_hz(code: u8) -> Option<u16> {
    match code {
        0x01 => Some(1000),
        0x02 => Some(500),
        0x08 => Some(125),
        _ => None,
    }
}

pub fn get_polling_rate(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x00, 0x85, &[0x00])
}

pub fn set_polling_rate(transaction_id: u8, hz: u16) -> Result<RazerReport, String> {
    let code = polling_rate_code(hz).ok_or_else(|| format!("{hz} Hz is not a standard polling rate (125, 500, 1000)."))?;
    RazerReport::request(transaction_id, 0x00, 0x05, &[code])
}

pub fn get_high_polling_rate(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x00, 0xC0, &[0x00])
}

pub fn set_high_polling_rate(transaction_id: u8, hz: u16) -> Result<RazerReport, String> {
    let code = high_polling_code(hz).ok_or_else(|| format!("{hz} Hz is not a HyperPolling rate."))?;
    RazerReport::request(transaction_id, 0x00, 0x40, &[0x00, code])
}

// --- Lighting (extended matrix, class 0x0F) --------------------------------

pub fn set_brightness_extended(transaction_id: u8, var_store: u8, led_id: u8, value: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x0F, 0x04, &[var_store, led_id, value])
}

pub fn get_brightness_extended(transaction_id: u8, var_store: u8, led_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x0F, 0x84, &[var_store, led_id])
}

pub fn set_brightness_standard(transaction_id: u8, var_store: u8, led_id: u8, value: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x03, 0x03, &[var_store, led_id, value])
}

pub fn get_led_state(transaction_id: u8, var_store: u8, led_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x03, 0x80, &[var_store, led_id])
}

pub fn set_led_state(transaction_id: u8, var_store: u8, led_id: u8, on: bool) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x03, 0x00, &[var_store, led_id, on as u8])
}

pub fn set_led_rgb(transaction_id: u8, var_store: u8, led_id: u8, rgb: [u8; 3]) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x03, 0x01, &[var_store, led_id, rgb[0], rgb[1], rgb[2]])
}

fn starlight_speed(effect: &EffectSpec) -> u8 {
    (effect.params.speed * 2.0).round().clamp(1.0, 3.0) as u8
}

/// OpenRazer Wave direction code: 0x01 runs left to right and 0x02 runs right to left.
/// The Razer Ornata V3 firmware shows the two codes the other way round on the keys
/// (checked by eye on a real Ornata V3), so `swap_wave` swaps them for that model:
/// byte 0x02 runs left to right on the Ornata keys, byte 0x01 runs right to left.
fn wave_direction_code(effect: &EffectSpec, swap_wave: bool) -> u8 {
    let code = match effect.params.direction {
        WaveDirection::LeftToRight => 0x01,
        WaveDirection::RightToLeft => 0x02,
    };
    if swap_wave {
        code ^ 0x03
    } else {
        code
    }
}

/// Extended matrix effect arguments starting at the var-store byte. `swap_wave` swaps the
/// Wave direction code for models whose firmware runs it the other way round (Ornata V3).
/// Private: callers go through `extended_effect_args_for`, which takes the swap from the
/// device model so no call site can pass the wrong value.
fn extended_effect_args(var_store: u8, led_id: u8, effect: &EffectSpec, swap_wave: bool) -> Vec<u8> {
    let p = &effect.params;
    let c1 = p.color1;
    let c2 = p.color2;
    let dir = wave_direction_code(effect, swap_wave);
    match effect.kind {
        // OpenRazer extended base sizes: none/spectrum/random-breath are 6 bytes,
        // static/reactive/single-star/dual are 9, wave/wheel 6 with a trailing zero,
        // dual-breath/dual-star are 12.
        EffectKind::Off => vec![var_store, led_id, 0x00, 0x00, 0x00, 0x00],
        EffectKind::Static => vec![var_store, led_id, 0x01, 0x00, 0x00, 0x01, c1[0], c1[1], c1[2]],
        EffectKind::Breathing => {
            if p.random_color {
                vec![var_store, led_id, 0x02, 0x00, 0x00, 0x00]
            } else if p.two_colors {
                vec![
                    var_store, led_id, 0x02, 0x02, 0x00, 0x02, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2],
                ]
            } else {
                vec![var_store, led_id, 0x02, 0x01, 0x00, 0x01, c1[0], c1[1], c1[2]]
            }
        }
        EffectKind::Spectrum => vec![var_store, led_id, 0x03, 0x00, 0x00, 0x00],
        EffectKind::Wave => vec![var_store, led_id, 0x04, dir, 0x28, 0x00],
        EffectKind::Reactive => vec![
            var_store,
            led_id,
            0x05,
            0x00,
            p.reactive_mode.speed_code(),
            0x01,
            c2[0],
            c2[1],
            c2[2],
        ],
        EffectKind::Starlight => {
            let speed = starlight_speed(effect);
            if p.random_color {
                vec![var_store, led_id, 0x07, 0x00, speed, 0x00]
            } else if p.two_colors {
                vec![
                    var_store, led_id, 0x07, 0x00, speed, 0x02, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2],
                ]
            } else {
                vec![var_store, led_id, 0x07, 0x00, speed, 0x01, c1[0], c1[1], c1[2]]
            }
        }
        EffectKind::Wheel => vec![var_store, led_id, 0x0A, dir, 0x28, 0x00],
        // Software-rendered effects are pushed as custom frames and selected
        // with the custom-frame effect id.
        _ => vec![0x00, 0x00, 0x08],
    }
}

/// Extended matrix effect arguments for `spec`: the Wave direction code is swapped for models
/// whose firmware shows it the other way round (Razer Ornata V3, see `wave_direction_code`).
pub fn extended_effect_args_for(spec: &DeviceSpec, var_store: u8, led_id: u8, effect: &EffectSpec) -> Vec<u8> {
    extended_effect_args(var_store, led_id, effect, super::wave_direction_swapped(spec))
}

fn set_effect_extended(transaction_id: u8, var_store: u8, led_id: u8, effect: &EffectSpec, swap_wave: bool) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x0F, 0x02, &extended_effect_args(var_store, led_id, effect, swap_wave))
}

/// Extended matrix effect SET (class 0x0F, command 0x02) for `spec`, encoded with that
/// model's Wave direction mapping.
pub fn set_effect_extended_for(spec: &DeviceSpec, transaction_id: u8, var_store: u8, led_id: u8, effect: &EffectSpec) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x0F, 0x02, &extended_effect_args_for(spec, var_store, led_id, effect))
}

pub fn get_effect_extended(transaction_id: u8, var_store: u8, led_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x0F, 0x82, &[var_store, led_id, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// Standard-matrix effect arguments (class 0x03, command 0x0A).
pub fn standard_effect_args(effect: &EffectSpec) -> Vec<u8> {
    let p = &effect.params;
    let c1 = p.color1;
    let c2 = p.color2;
    match effect.kind {
        EffectKind::Off => vec![0x00],
        EffectKind::Wave | EffectKind::Wheel => vec![0x01, wave_direction_code(effect, false)],
        EffectKind::Reactive => vec![0x02, p.reactive_mode.speed_code(), c2[0], c2[1], c2[2]],
        EffectKind::Breathing => {
            if p.random_color {
                vec![0x03, 0x03, 0, 0, 0, 0, 0, 0]
            } else if p.two_colors {
                vec![0x03, 0x02, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]]
            } else {
                vec![0x03, 0x01, c1[0], c1[1], c1[2], 0, 0, 0]
            }
        }
        EffectKind::Spectrum => vec![0x04],
        EffectKind::Starlight => {
            let speed = starlight_speed(effect);
            if p.random_color {
                vec![0x19, 0x03, speed]
            } else if p.two_colors {
                vec![0x19, 0x02, speed, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]]
            } else {
                vec![0x19, 0x01, speed, c1[0], c1[1], c1[2]]
            }
        }
        // Static and software effects both have a sensible static fallback.
        _ => vec![0x06, c1[0], c1[1], c1[2]],
    }
}

pub fn set_effect_standard(transaction_id: u8, effect: &EffectSpec) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x03, 0x0A, &standard_effect_args(effect))
}

/// Extended per-row custom frame. Splits into chunks of 22 LEDs and returns
/// one report per chunk. `row` is zero-based, columns inclusive.
pub fn custom_frame_row_extended(
    transaction_id: u8,
    row: u8,
    start_col: u8,
    colors: &[[u8; 3]],
) -> Result<Vec<RazerReport>, String> {
    if colors.is_empty() {
        return Ok(Vec::new());
    }
    let mut reports = Vec::new();
    let mut offset = 0usize;
    while offset < colors.len() {
        let take = (colors.len() - offset).min(22);
        let start = start_col as usize + offset;
        let stop = start + take - 1;
        if stop > 255 {
            return Err("Custom frame column index exceeds one byte.".into());
        }
        let mut args = vec![0x00, 0x00, row, start as u8, stop as u8];
        for rgb in &colors[offset..offset + take] {
            args.extend_from_slice(rgb);
        }
        reports.push(RazerReport::request(transaction_id, 0x0F, 0x03, &args)?);
        offset += take;
    }
    Ok(reports)
}

pub fn custom_frame_single_row(
    transaction_id: u8,
    start_index: u8,
    colors: &[[u8; 3]],
) -> Result<Vec<RazerReport>, String> {
    if colors.is_empty() {
        return Ok(Vec::new());
    }
    let mut reports = Vec::new();
    let mut offset = 0usize;
    while offset < colors.len() {
        // OpenRazer standard custom frame row: class 0x03, id 0x0B, data size 0x46,
        // args [0xFF, row 0, start, stop, RGB...] (22 RGB LEDs per report).
        let take = (colors.len() - offset).min(22);
        let start = start_index as usize + offset;
        let stop = start + take - 1;
        if stop > 255 {
            return Err("Custom frame LED index exceeds one byte.".into());
        }
        let mut args = vec![0xFF, 0x00, start as u8, stop as u8];
        for rgb in &colors[offset..offset + take] {
            args.extend_from_slice(rgb);
        }
        args.resize(70, 0);
        reports.push(RazerReport::request(transaction_id, 0x03, 0x0B, &args)?);
        offset += take;
    }
    Ok(reports)
}

// --- Mouse, DPI, power -------------------------------------------------------

pub fn get_dpi(transaction_id: u8, var_store: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x04, 0x85, &[var_store, 0, 0, 0, 0, 0, 0])
}

pub fn set_dpi(transaction_id: u8, var_store: u8, dpi_x: u16, dpi_y: u16) -> Result<RazerReport, String> {
    let x = dpi_x.to_be_bytes();
    let y = dpi_y.to_be_bytes();
    RazerReport::request(transaction_id, 0x04, 0x05, &[var_store, x[0], x[1], y[0], y[1], 0x00, 0x00])
}

pub fn dpi_stages_args(var_store: u8, active_stage: u8, stages: &[u32]) -> Result<Vec<u8>, String> {
    if stages.is_empty() || stages.len() > 5 {
        return Err("DPI stages must contain between 1 and 5 entries.".into());
    }
    let mut args = vec![0u8; 38];
    args[0] = var_store;
    // Published fact: the device takes the active stage as a 1-based number (1 = first stage).
    args[1] = active_stage.clamp(1, stages.len() as u8);
    args[2] = stages.len() as u8;
    for (i, dpi) in stages.iter().enumerate() {
        if *dpi > 50_000 {
            return Err("DPI must be between 100 and 50,000.".into());
        }
        let base = 3 + i * 7;
        let value = (*dpi).clamp(100, 50_000) as u16;
        // Published encoder writes the stage index 0-based (0 = first stage).
        args[base] = i as u8;
        args[base + 1] = (value >> 8) as u8;
        args[base + 2] = value as u8;
        args[base + 3] = (value >> 8) as u8;
        args[base + 4] = value as u8;
        args[base + 5] = 0x00;
        args[base + 6] = 0x00;
    }
    Ok(args)
}

pub fn set_dpi_stages(transaction_id: u8, var_store: u8, active_stage: u8, stages: &[u32]) -> Result<RazerReport, String> {
    let args = dpi_stages_args(var_store, active_stage, stages)?;
    RazerReport::request(transaction_id, 0x04, 0x06, &args).map(|r| r.with_data_size(38))
}

pub fn get_dpi_stages(transaction_id: u8, var_store: u8) -> Result<RazerReport, String> {
    let mut args = vec![0u8; 38];
    args[0] = var_store;
    RazerReport::request(transaction_id, 0x04, 0x86, &args).map(|r| r.with_data_size(38))
}

/// Decode a DPI reply (class 0x04, id 0x85): `[var_store, x_hi, x_lo, y_hi, y_lo, 0, 0]`.
pub fn parse_dpi_response(args: &[u8]) -> Result<(u16, u16), String> {
    if args.len() < 5 {
        return Err("DPI reply was too short.".into());
    }
    Ok((u16::from_be_bytes([args[1], args[2]]), u16::from_be_bytes([args[3], args[4]])))
}

/// Decode a DPI stages reply (class 0x04, id 0x86): `[var_store, active (1-based), count]`
/// followed by 7 bytes per stage (`[stage, x_hi, x_lo, y_hi, y_lo, 0, 0]`).
pub fn parse_dpi_stages_response(args: &[u8]) -> Result<(Vec<u32>, usize), String> {
    if args.len() < 3 {
        return Err("DPI stages reply was too short.".into());
    }
    let count = args[2] as usize;
    if count == 0 || count > 5 {
        return Err(format!("DPI stages reply lists {count} stage(s); expected 1 to 5."));
    }
    if args.len() < 3 + count * 7 {
        return Err("DPI stages reply was too short.".into());
    }
    let mut stages = Vec::with_capacity(count);
    for i in 0..count {
        let base = 3 + i * 7;
        let x = u16::from_be_bytes([args[base + 1], args[base + 2]]);
        stages.push(x.clamp(100, 50_000) as u32);
    }
    let active = (args[1].saturating_sub(1) as usize).min(count - 1);
    Ok((stages, active))
}

/// Decode a polling-rate reply. The standard reply carries its code in byte 0; the
/// HyperPolling reply (class 0x00, id 0xC0) carries it in byte 1.
pub fn parse_polling_rate_response(high: bool, args: &[u8]) -> Result<u16, String> {
    let (code, hz) = if high {
        let code = *args.get(1).ok_or_else(|| "Polling-rate reply was too short.".to_string())?;
        (code, high_polling_hz(code))
    } else {
        let code = *args.first().ok_or_else(|| "Polling-rate reply was empty.".to_string())?;
        (code, std_polling_hz(code))
    };
    hz.ok_or_else(|| format!("Device returned unknown polling-rate code 0x{code:02X}."))
}

pub fn get_battery_level(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x07, 0x80, &[0x00, 0x00])
}

pub fn get_charging_status(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x07, 0x84, &[0x00, 0x00])
}

pub fn set_idle_time(transaction_id: u8, seconds: u16) -> Result<RazerReport, String> {
    let secs = seconds.clamp(60, 900).to_be_bytes();
    RazerReport::request(transaction_id, 0x07, 0x03, &[secs[0], secs[1]])
}

pub fn get_idle_time(transaction_id: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x07, 0x83, &[0x00, 0x00])
}

/// Low-battery blink threshold. Published facts: the argument is an 8-bit level where
/// 0x0C is about 5 %, 0x26 about 15 % and 0x3F about 25 %. Values outside 5-25 % clamp.
pub fn set_low_battery_threshold(transaction_id: u8, percent: u8) -> Result<RazerReport, String> {
    let level = ((percent.clamp(5, 25) as u16 * 255) / 100) as u8;
    RazerReport::request(transaction_id, 0x07, 0x01, &[level])
}

pub fn set_dock_brightness(transaction_id: u8, value: u8) -> Result<RazerReport, String> {
    RazerReport::request(transaction_id, 0x07, 0x02, &[value])
}

// --- Key remapping (class 0x02) ---------------------------------------------

fn action_block(action: &MappingAction, macro_slot: Option<u16>) -> Result<(u8, Vec<u8>), String> {
    Ok(match action {
        MappingAction::Default => return Err("Default bindings do not need a wire write.".into()),
        MappingAction::Disabled => (0x00, vec![]),
        MappingAction::Hypershift => (0x0C, vec![0x01]),
        MappingAction::DpiClutch => (0x06, vec![0x01]),
        MappingAction::DpiCycle => (0x06, vec![0x02]),
        MappingAction::ProfileCycle => (0x07, vec![0x01]),
        MappingAction::ScrollModeToggle => (0x12, vec![0x01]),
        MappingAction::MediaPlayPause => (0x0A, vec![0xCD]),
        MappingAction::MediaNextTrack => (0x0A, vec![0xB5]),
        MappingAction::MediaPreviousTrack => (0x0A, vec![0xB6]),
        MappingAction::MediaMute => (0x0A, vec![0xE2]),
        MappingAction::Keystroke(chord) => {
            let (mods, usage) = parse_keystroke(chord)
                .ok_or_else(|| format!("Keystroke '{chord}' is not supported; use e.g. Ctrl+C."))?;
            (0x02, vec![mods, usage])
        }
        MappingAction::Macro(name) => {
            let slot = macro_slot.ok_or_else(|| format!("Macro '{name}' needs an assigned macro slot."))?;
            (0x03, vec![(slot >> 8) as u8, slot as u8, 0x01])
        }
    })
}

/// Build a non-analog keyboard key-remap record (class 0x02 / command 0x0D).
/// Arguments: `[storage, key_id, hypershift, type, len, data..., pad]`, ten bytes.
pub fn set_key_remap(
    transaction_id: u8,
    storage: u8,
    key_id: u8,
    hypershift: bool,
    action: &MappingAction,
    macro_slot: Option<u16>,
) -> Result<RazerReport, String> {
    let (kind, data) = action_block(action, macro_slot)?;
    let mut args = vec![storage, key_id, hypershift as u8, kind, data.len() as u8];
    args.extend_from_slice(&data);
    args.resize(10, 0);
    RazerReport::request(transaction_id, 0x02, 0x0D, &args).map(|r| r.with_data_size(10))
}

/// Build an analog keyboard key-remap record (class 0x02 / command 0x12).
/// Arguments: storage, key, layer, actuation u16 BE, reset u16 BE, type, len, data.
pub fn set_key_remap_analog(
    transaction_id: u8,
    storage: u8,
    key_id: u8,
    hypershift: bool,
    actuation: u16,
    reset: u16,
    action: &MappingAction,
    macro_slot: Option<u16>,
) -> Result<RazerReport, String> {
    let (kind, data) = action_block(action, macro_slot)?;
    let act = actuation.to_be_bytes();
    let rel = reset.to_be_bytes();
    let mut args = vec![
        storage,
        key_id,
        hypershift as u8,
        act[0],
        act[1],
        rel[0],
        rel[1],
        kind,
        data.len() as u8,
    ];
    args.extend_from_slice(&data);
    RazerReport::request(transaction_id, 0x02, 0x12, &args)
}

/// Build a mouse button mapping record (class 0x02 / command 0x0C).
/// Arguments: `[profile, button_slot, layer, type, len, data..., pad]`, ten bytes.
pub fn set_mouse_button_mapping(
    transaction_id: u8,
    profile: u8,
    button_slot: u8,
    hypershift: bool,
    action: &MappingAction,
    macro_slot: Option<u16>,
) -> Result<RazerReport, String> {
    let (kind, data) = action_block(action, macro_slot)?;
    let mut args = vec![profile, button_slot, hypershift as u8, kind, data.len() as u8];
    args.extend_from_slice(&data);
    args.resize(10, 0);
    RazerReport::request(transaction_id, 0x02, 0x0C, &args).map(|r| r.with_data_size(10))
}

pub fn disable_button_mapping(transaction_id: u8, profile: u8, button_slot: u8, hypershift: bool) -> Result<RazerReport, String> {
    set_mouse_button_mapping(transaction_id, profile, button_slot, hypershift, &MappingAction::Disabled, None)
}

// ---------------------------------------------------------------------------
// BLE frames (Razer wireless protocol)
// ---------------------------------------------------------------------------

pub const BLE_HEADER_LEN: usize = 8;
pub const BLE_V2_DEFAULT_MAX_PACKET: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BleFrame {
    pub transaction_id: u8,
    pub status: u8,
    pub payload: Vec<u8>,
}

impl BleFrame {
    /// Encode as a single v3.0 V2 frame (or chunked frames if it exceeds `max_packet_size`).
    pub fn encode_v2(transaction_id: u8, payload: &[u8], max_packet_size: usize) -> Result<Vec<Vec<u8>>, String> {
        if payload.len() > 0xFF_FFFF {
            return Err("BLE payload exceeds 24-bit length field.".into());
        }
        let max_packet = max_packet_size.max(BLE_HEADER_LEN + 1);
        let len = payload.len() as u32;
        let mut header = [0u8; BLE_HEADER_LEN];
        header[0] = transaction_id;
        header[1] = (len & 0xFF) as u8;
        header[2] = ((len >> 8) & 0xFF) as u8;
        header[3] = ((len >> 16) & 0xFF) as u8;
        // bytes 4..7 reserved, byte 7 status (0 on requests)

        if payload.is_empty() || BLE_HEADER_LEN + payload.len() <= max_packet {
            let mut frame = header.to_vec();
            frame.extend_from_slice(payload);
            return Ok(vec![frame]);
        }
        let chunk_size = max_packet - BLE_HEADER_LEN;
        let mut frames = Vec::new();
        for chunk in payload.chunks(chunk_size) {
            let mut frame = header.to_vec();
            frame.extend_from_slice(chunk);
            frames.push(frame);
        }
        Ok(frames)
    }

    pub fn decode_response(bytes: &[u8], expected_transaction: u8) -> Result<Self, String> {
        if bytes.len() < BLE_HEADER_LEN {
            return Err(format!("BLE response too short: {} bytes.", bytes.len()));
        }
        let tx = bytes[0];
        if tx != expected_transaction {
            return Err(format!("BLE transaction mismatch: got 0x{tx:02X}, expected 0x{expected_transaction:02X}."));
        }
        let len = (bytes[1] as usize) | ((bytes[2] as usize) << 8) | ((bytes[3] as usize) << 16);
        let status = bytes[7];
        if status != STATUS_SUCCESS {
            return Err(format!("BLE command failed: {} (0x{status:02X}).", status_name(status)));
        }
        let end = BLE_HEADER_LEN + len;
        if bytes.len() < end {
            return Err(format!("BLE response incomplete: expected {end} bytes, got {}.", bytes.len()));
        }
        Ok(Self {
            transaction_id: tx,
            status,
            payload: bytes[BLE_HEADER_LEN..end].to_vec(),
        })
    }

    /// Legacy header-only firmware query accepted by older BLE firmwares.
    pub fn legacy_get_firmware(transaction_id: u8) -> Vec<u8> {
        vec![transaction_id, 0x00, 0x00, 0x00, 0x00, 0x81, 0x00, 0x00]
    }
}

pub fn decode_firmware_response(args: &[u8]) -> Option<(u8, u8, u8, u8)> {
    if args.len() >= 4 {
        Some((args[0], args[1], args[2], args[3]))
    } else if args.len() >= 2 {
        Some((0, 0, args[0], args[1]))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Razer 64-byte report-0x02 family (Kraken V4, Kitty V3 Pro and related models)
// Frame: report id 0x02, 5-bit sequence (base 0x60), payload size, class, id,
// wireless flag, 52 argument bytes, XOR checksum at byte 62, reserved byte 63.
// ---------------------------------------------------------------------------

pub const K64_REPORT_ID: u8 = 0x02;
pub const K64_SEQ_BASE: u8 = 0x60;
pub const K64_VENDOR_USAGE_PAGE: u16 = 0xFF14;
pub const K64_VENDOR_USAGE: u16 = 0x0001;
/// Wireless flag in byte 9 of a 64-byte frame: the report goes through a 2.4 GHz dongle.
pub const K64_WIRELESS_FLAG: u8 = 0x80;

/// USB PIDs that use the 64-byte report-0x02 command format.
pub fn k64_pid_supported(pid: u16) -> bool {
    matches!(pid, 0x0567 | 0x0568 | 0x056B | 0x056C | 0x0587 | 0x0588)
}

/// Wireless flag used in byte 9: 0x80 for the 2.4 GHz receiver models.
pub fn k64_wireless_flag(pid: u16) -> u8 {
    match pid {
        0x0568 | 0x056C | 0x0588 => K64_WIRELESS_FLAG,
        _ => 0x00,
    }
}

fn k64_base(seq: u8, class: u8, id: u8, data_size: u8, flag: u8) -> [u8; 64] {
    let mut f = [0u8; 64];
    f[0] = K64_REPORT_ID;
    f[2] = K64_SEQ_BASE | (seq & 0x1F);
    f[6] = data_size;
    f[7] = class;
    f[8] = id;
    f[9] = flag;
    f
}

/// XOR of bytes 0..=61 stored in byte 62 for command frames.
pub fn k64_checksum(frame: &[u8; 64]) -> u8 {
    let mut c = 0u8;
    for b in &frame[..62] {
        c ^= *b;
    }
    c
}

pub fn k64_with_checksum(mut frame: [u8; 64]) -> [u8; 64] {
    frame[62] = k64_checksum(&frame);
    frame
}

/// Device-info family command (firmware 0x02, serial 0x00, battery 0x21, charging 0x2A).
pub fn k64_command_frame(seq: u8, flag: u8, command: u8) -> [u8; 64] {
    let mut f = k64_base(seq, 0x00, 0x00, 0x04, flag);
    f[10] = command;
    k64_with_checksum(f)
}

/// General command shape for the Kraken V4 family (class 0, id 0): the command byte is at
/// byte 10, byte 11 is zero, byte 12 is the payload length, the payload starts at byte 13,
/// byte 6 is the data size (4 + payload length) and byte 62 is the XOR checksum.
pub fn k64_general_frame(seq: u8, flag: u8, command: u8, payload: &[u8]) -> [u8; 64] {
    let n = payload.len().min(48);
    let mut f = k64_base(seq, 0x00, 0x00, (4 + n) as u8, flag);
    f[10] = command;
    f[11] = 0x00;
    f[12] = n as u8;
    f[13..13 + n].copy_from_slice(&payload[..n]);
    k64_with_checksum(f)
}

/// Host connect handshake (command 0x02, no payload). Synapse sends it before lighting commands.
pub fn k64_connect_frame(seq: u8, flag: u8) -> [u8; 64] {
    k64_general_frame(seq, flag, 0x02, &[])
}

/// Lighting control command (command 0xE8): 1 takes host control of the ring, 0 releases it.
pub fn k64_force_chroma_frame(seq: u8, flag: u8, enabled: bool) -> [u8; 64] {
    k64_general_frame(seq, flag, 0xE8, &[u8::from(enabled)])
}

pub fn k64_brightness_frame(seq: u8, flag: u8, brightness: u8) -> [u8; 64] {
    k64_general_frame(seq, flag, 0xC1, &[brightness])
}

/// Hardware lighting mode command. 0x01 is the static effect (shows the colour frame),
/// 0x04 is the wave mode.
pub fn k64_mode_frame(seq: u8, flag: u8, mode: u8) -> [u8; 64] {
    k64_general_frame(seq, flag, 0xC0, &[mode])
}

/// Direct per-LED frame (class 0x0F, id 0x03). Holds up to 15 RGB LEDs.
/// The RGB packet carries no checksum.
pub fn k64_direct_frame(seq: u8, flag: u8, colors: &[Rgb]) -> Result<[u8; 64], String> {
    if colors.is_empty() {
        return Err("No LED colours to send.".into());
    }
    let n = colors.len().min(15);
    let mut f = k64_base(seq, 0x0F, 0x03, (5 + 3 * n) as u8, flag);
    f[12] = 0x00;
    f[13] = 0x00;
    f[14] = (n as u8) - 1;
    for (i, c) in colors.iter().take(n).enumerate() {
        f[15 + i * 3] = c[0];
        f[16 + i * 3] = c[1];
        f[17 + i * 3] = c[2];
    }
    Ok(f)
}

/// Structural match for any 64-byte reply: report id, sequence, wireless flag, command echo,
/// response id 0x01 and checksum. The status byte is left to the caller so a rejected command
/// (status 0x05) is still read and reported by name instead of looking like no reply.
pub fn k64_reply_is_for(raw: &[u8; 64], seq: u8, flag: u8, command: u8) -> bool {
    // Some Windows HID reads keep the report ID in byte 0; strip it when present.
    let payload: &[u8] = if raw[0] == K64_REPORT_ID { &raw[1..] } else { &raw[..] };
    if payload.len() < 62 {
        return false;
    }
    if (payload[1] & 0x1F) != (seq & 0x1F) {
        return false;
    }
    if payload[7] != 0x80 {
        return false;
    }
    if payload[8] != flag && !(flag == 0 && payload[8] == 0x80) {
        return false;
    }
    if payload[9] != command || payload[10] != 0x01 {
        return false;
    }
    let mut sum = 0u8;
    for b in &payload[..61] {
        sum ^= *b;
    }
    payload[61] == sum || payload[61] == (sum ^ K64_REPORT_ID)
}

/// Check a 64-byte reply from the device. Returns the argument bytes starting
/// at arguments[3] (the first data byte used by firmware, serial and battery).
pub fn k64_parse_reply(raw: &[u8; 64], seq: u8, flag: u8, command: u8) -> Option<Vec<u8>> {
    if !k64_reply_is_for(raw, seq, flag, command) {
        return None;
    }
    let payload: &[u8] = if raw[0] == K64_REPORT_ID { &raw[1..] } else { &raw[..] };
    let count = payload[11];
    if !(1..=48).contains(&count) {
        return None;
    }
    Some(payload[12..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{ReactiveMode, Rgb};

    #[test]
    fn report_layout_matches_spec() {
        let r = RazerReport::request(0x1F, 0x0F, 0x02, &[1, 2, 3]).unwrap();
        let bytes = r.to_bytes();
        assert_eq!(bytes.len(), 90);
        assert_eq!(bytes[0], 0x00);
        assert_eq!(bytes[1], 0x1F);
        assert_eq!(&bytes[2..4], &[0, 0]);
        assert_eq!(bytes[4], 0x00);
        assert_eq!(bytes[5], 3);
        assert_eq!(bytes[6], 0x0F);
        assert_eq!(bytes[7], 0x02);
        assert_eq!(&bytes[8..11], &[1, 2, 3]);
        assert!(bytes[11..88].iter().all(|b| *b == 0));
        let expected_crc = bytes[2..88].iter().fold(0u8, |a, b| a ^ b);
        assert_eq!(bytes[88], expected_crc);
        assert_eq!(bytes[89], 0);
        assert_eq!(RazerReport::from_bytes(&bytes), r);
        assert!(r.crc_valid());

        let mut bad = bytes;
        bad[20] ^= 0x01;
        assert!(!RazerReport::from_bytes(&bad).crc_valid());
    }

    #[test]
    fn checksum_is_xor_of_bytes_2_through_87() {
        let mut bytes = [0u8; REPORT_LEN];
        bytes[1] = 0xAA; // excluded
        bytes[2] = 0x0F;
        bytes[40] = 0xF0;
        bytes[87] = 0x55;
        bytes[88] = 0xFF; // excluded from computation
        bytes[89] = 0xEE; // excluded
        assert_eq!(report_checksum(&bytes), 0x0F ^ 0xF0 ^ 0x55);
    }

    #[test]
    fn identity_commands() {
        let fw = get_firmware(0xFF).unwrap();
        assert_eq!((fw.command_class, fw.command_id, fw.data_size), (0x00, 0x81, 2));
        let serial = get_serial(0xFF).unwrap();
        assert_eq!((serial.command_class, serial.command_id, serial.data_size), (0x00, 0x82, 22));
        let mode = set_device_mode(0xFF, true).unwrap();
        assert_eq!(mode.arguments[..2], [0x03, 0x00]);
        assert_eq!(mode.to_bytes()[8], 0x03);
        let get_mode = get_device_mode(0xFF).unwrap();
        assert_eq!(get_mode.command_id, 0x84);
    }

    #[test]
    fn polling_rate_maps() {
        assert_eq!(polling_rate_code(1000), Some(1));
        assert_eq!(polling_rate_code(500), Some(2));
        assert_eq!(polling_rate_code(125), Some(8));
        assert_eq!(polling_rate_code(250), None);
        let r = set_high_polling_rate(0x1F, 8000).unwrap();
        assert_eq!(r.to_bytes()[8..10], [0x00, 0x01]);
        assert_eq!(high_polling_hz(0x40), Some(125));
        assert!(set_polling_rate(0x1F, 250).is_err());
    }

    #[test]
    fn extended_static_breathing_and_wave() {
        let mut fx = EffectSpec::preset(EffectKind::Static);
        fx.params.color1 = [10, 20, 30];
        let args = extended_effect_args(0, 5, &fx, false);
        assert_eq!(args, vec![0, 5, 0x01, 0, 0, 1, 10, 20, 30]);

        let mut breathe = EffectSpec::preset(EffectKind::Breathing);
        breathe.params.two_colors = false;
        breathe.params.random_color = false;
        breathe.params.color1 = [1, 2, 3];
        assert_eq!(extended_effect_args(0, 5, &breathe, false), vec![0, 5, 0x02, 0x01, 0, 0x01, 1, 2, 3]);

        let mut wave = EffectSpec::preset(EffectKind::Wave);
        wave.params.direction = WaveDirection::RightToLeft;
        assert_eq!(extended_effect_args(0, 5, &wave, false), vec![0, 5, 0x04, 0x02, 0x28, 0]);
        // Ornata V3: the firmware shows the two codes the other way round, so the swap
        // makes the app's "Left -> right" send 0x02 and "Right -> left" send 0x01.
        wave.params.direction = WaveDirection::LeftToRight;
        assert_eq!(extended_effect_args(1, 5, &wave, true), vec![1, 5, 0x04, 0x02, 0x28, 0]);
        wave.params.direction = WaveDirection::RightToLeft;
        assert_eq!(extended_effect_args(1, 5, &wave, true), vec![1, 5, 0x04, 0x01, 0x28, 0]);
        // The swap touches Wave direction only.
        assert_eq!(extended_effect_args(0, 5, &fx, true), extended_effect_args(0, 5, &fx, false));
        assert_eq!(extended_effect_args(0, 5, &breathe, true), extended_effect_args(0, 5, &breathe, false));

        // Data sizes match OpenRazer extended base sizes (6 for none/spectrum/random breath).
        assert_eq!(extended_effect_args(1, 5, &EffectSpec::preset(EffectKind::Off), false), vec![1, 5, 0, 0, 0, 0]);
        assert_eq!(extended_effect_args(1, 5, &EffectSpec::preset(EffectKind::Spectrum), false), vec![1, 5, 3, 0, 0, 0]);
        let mut random_breath = EffectSpec::preset(EffectKind::Breathing);
        random_breath.params.random_color = true;
        assert_eq!(extended_effect_args(1, 5, &random_breath, false), vec![1, 5, 2, 0, 0, 0]);
        let mut wheel = EffectSpec::preset(EffectKind::Wheel);
        wheel.params.direction = WaveDirection::LeftToRight;
        assert_eq!(extended_effect_args(1, 0, &wheel, false), vec![1, 0, 0x0A, 1, 0x28, 0]);
        assert_eq!(extended_effect_args(1, 0, &wheel, true), vec![1, 0, 0x0A, 2, 0x28, 0]);

        let mut r = EffectSpec::preset(EffectKind::Reactive);
        r.params.two_colors = true;
        r.params.color2 = [9, 8, 7];
        r.params.reactive_mode = ReactiveMode::Long;
        assert_eq!(extended_effect_args(0, 5, &r, false), vec![0, 5, 0x05, 0, 3, 1, 9, 8, 7]);
    }

    #[test]
    fn standard_matrix_args() {
        let mut wave = EffectSpec::preset(EffectKind::Wave);
        wave.params.direction = WaveDirection::LeftToRight;
        assert_eq!(standard_effect_args(&wave), vec![0x01, 0x01]);
        let mut st = EffectSpec::preset(EffectKind::Static);
        st.params.color1 = [4, 5, 6];
        assert_eq!(standard_effect_args(&st), vec![0x06, 4, 5, 6]);
        assert_eq!(standard_effect_args(&EffectSpec::preset(EffectKind::Spectrum)), vec![0x04]);
        assert_eq!(standard_effect_args(&EffectSpec::preset(EffectKind::Off)), vec![0x00]);
    }

    #[test]
    fn dpi_and_stages_encoding() {
        let r = set_dpi(0x1F, 0x01, 1600, 1600).unwrap();
        assert_eq!(r.arguments[..7], [0x01, 0x06, 0x40, 0x06, 0x40, 0x00, 0x00]);
        let stages = vec![800, 1600, 3200];
        let args = dpi_stages_args(VARSTORE, 2, &stages).unwrap();
        assert_eq!(args.len(), 38);
        // Active stage is 1-based; stage index bytes are 0-based (OpenRazer facts).
        assert_eq!(&args[0..3], &[VARSTORE, 0x02, 0x03]);
        assert_eq!(&args[3..10], &[0, 0x03, 0x20, 0x03, 0x20, 0, 0]);
        assert_eq!(&args[10..17], &[1, 0x06, 0x40, 0x06, 0x40, 0, 0]);
        // Active stage 0 clamps to the first stage, not to an invalid value.
        assert_eq!(dpi_stages_args(VARSTORE, 0, &stages).unwrap()[1], 0x01);
        let r = set_dpi_stages(0x1F, VARSTORE, 1, &stages).unwrap();
        assert_eq!(r.data_size, 38);
        assert_eq!(r.command_id, 0x06);
        assert!(dpi_stages_args(VARSTORE, 1, &[100, 200, 300, 400, 500, 600]).is_err());
        // Modern 35K mice need DPI above 30,000.
        let high = dpi_stages_args(VARSTORE, 1, &[800, 35_000, 50_000]).unwrap();
        assert_eq!(&high[17..24], &[2, 0xC3, 0x50, 0xC3, 0x50, 0, 0]);
        assert!(dpi_stages_args(VARSTORE, 1, &[50_001]).is_err());
    }

    #[test]
    fn mouse_read_reply_decoders() {
        let dpi = parse_dpi_response(&[0x01, 0x06, 0x40, 0x06, 0x40, 0, 0]).unwrap();
        assert_eq!(dpi, (1600, 1600));
        assert!(parse_dpi_response(&[0x01, 0x06]).is_err());

        let mut stages = vec![VARSTORE, 0x02, 0x03];
        for (i, dpi) in [800u16, 1600, 35_000].iter().enumerate() {
            stages.push(i as u8);
            stages.extend_from_slice(&dpi.to_be_bytes());
            stages.extend_from_slice(&dpi.to_be_bytes());
            stages.extend_from_slice(&[0, 0]);
        }
        let (read, active) = parse_dpi_stages_response(&stages).unwrap();
        assert_eq!(read, vec![800, 1600, 35_000]);
        assert_eq!(active, 1);
        // A 1-based active stage of 9 clamps to the last listed stage.
        stages[1] = 9;
        assert_eq!(parse_dpi_stages_response(&stages).unwrap().1, 2);
        assert!(parse_dpi_stages_response(&[VARSTORE, 1, 0]).is_err());
        assert!(parse_dpi_stages_response(&stages[..12]).is_err());

        assert_eq!(parse_polling_rate_response(false, &[0x01]).unwrap(), 1000);
        assert_eq!(parse_polling_rate_response(false, &[0x02]).unwrap(), 500);
        assert_eq!(parse_polling_rate_response(false, &[0x08]).unwrap(), 125);
        assert!(parse_polling_rate_response(false, &[0x03]).is_err());
        assert_eq!(parse_polling_rate_response(true, &[0x00, 0x01]).unwrap(), 8000);
        assert_eq!(parse_polling_rate_response(true, &[0x00, 0x08]).unwrap(), 1000);
        assert!(parse_polling_rate_response(true, &[0x08]).is_err());
    }

    #[test]
    fn power_commands() {
        let b = get_battery_level(0x1F).unwrap();
        assert_eq!((b.command_class, b.command_id), (0x07, 0x80));
        let idle = set_idle_time(0x1F, 300).unwrap();
        assert_eq!(idle.arguments[..2], [0x01, 0x2C]);
        let idle_clamped = set_idle_time(0x1F, 5).unwrap();
        assert_eq!(idle_clamped.arguments[..2], [60u16.to_be_bytes()[0], 60]);
        // Low-battery threshold is an 8-bit level: 5 % -> 0x0C, 15 % -> 0x26, 25 % -> 0x3F.
        assert_eq!(set_low_battery_threshold(0x1F, 5).unwrap().arguments[0], 0x0C);
        assert_eq!(set_low_battery_threshold(0x1F, 15).unwrap().arguments[0], 0x26);
        assert_eq!(set_low_battery_threshold(0x1F, 25).unwrap().arguments[0], 0x3F);
        assert_eq!(set_low_battery_threshold(0x1F, 50).unwrap().arguments[0], 0x3F);
    }

    #[test]
    fn key_remap_standard_and_mouse() {
        let r = set_key_remap(0x1F, 1, 0x1E, false, &MappingAction::Keystroke("Ctrl+C".into()), None).unwrap();
        assert_eq!(r.data_size, 10);
        assert_eq!(r.arguments[..7], [0x01, 0x1E, 0x00, 0x02, 0x02, 0x01, 0x06]);
        assert_eq!(&r.arguments[7..10], &[0, 0, 0]);

        let r = set_mouse_button_mapping(0x1F, 1, 0x48, false, &MappingAction::Hypershift, None).unwrap();
        assert_eq!(r.command_id, 0x0C);
        assert_eq!(r.arguments[..6], [0x01, 0x48, 0x00, 0x0C, 0x01, 0x01]);

        let r = set_mouse_button_mapping(0x1F, 1, 0x04, true, &MappingAction::Macro("Play".into()), Some(0x0007)).unwrap();
        assert_eq!(r.data_size, 10);
        assert_eq!(r.arguments[..8], [0x01, 0x04, 0x01, 0x03, 0x03, 0x00, 0x07, 0x01]);

        assert!(set_key_remap(0x1F, 1, 0x1E, false, &MappingAction::Default, None).is_err());
        assert!(set_key_remap(0x1F, 1, 0x1E, false, &MappingAction::Keystroke("Ctrl+NotAKey".into()), None).is_err());
    }

    #[test]
    fn analog_remap_layout() {
        let r = set_key_remap_analog(0x1F, 1, 0x7F, false, 0, 0, &MappingAction::Hypershift, None).unwrap();
        assert_eq!(r.command_id, 0x12);
        assert_eq!(r.arguments[..10], [0x01, 0x7F, 0x00, 0, 0, 0, 0, 0x0C, 0x01, 0x01]);
    }

    #[test]
    fn custom_frame_chunking() {
        let colors: Vec<Rgb> = (0..30).map(|i| [i as u8, 0, 0]).collect();
        let reports = custom_frame_row_extended(0x1F, 2, 3, &colors).unwrap();
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].data_size, 5 + 22 * 3);
        assert_eq!(reports[0].arguments[..5], [0, 0, 2, 3, 24]);
        assert_eq!(reports[1].arguments[..5], [0, 0, 2, 25, 32]);
        assert_eq!(reports[1].data_size, 5 + 8 * 3);
        // Standard row command (class 0x03, id 0x0B): [0xFF, row 0, start, stop, RGB...],
        // data size 0x46 (70) with 22 LEDs per report.
        let single = custom_frame_single_row(0x1F, 0, &colors).unwrap();
        assert_eq!(single.len(), 2);
        assert_eq!((single[0].command_class, single[0].command_id, single[0].data_size), (0x03, 0x0B, 70));
        assert_eq!(single[0].arguments[..6], [0xFF, 0x00, 0x00, 0x15, 0, 0]);
        assert_eq!(single[1].arguments[..6], [0xFF, 0x00, 0x16, 0x1D, 22, 0]);
        assert_eq!(single[1].data_size, 70);
    }

    #[test]
    fn ble_v2_single_and_fragmented_frames() {
        let payload: Vec<u8> = (0..40).collect();
        let frames = BleFrame::encode_v2(0x07, &payload, 24).unwrap();
        // 8-byte header => 16 payload bytes per chunk.
        assert_eq!(frames.len(), 3);
        assert!(frames.iter().all(|f| f.len() <= 24));
        assert_eq!(&frames[0][..8], &[0x07, 40, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&frames[1][8..], &payload[16..32]);
        assert_eq!(&frames[2][8..], &payload[32..40]);

        let single = BleFrame::encode_v2(0x01, &[0xAA, 0xBB], 256).unwrap();
        assert_eq!(single, vec![vec![0x01, 2, 0, 0, 0, 0, 0, 0, 0xAA, 0xBB]]);
    }

    #[test]
    fn ble_response_decoding_and_legacy_frame() {
        let legacy = BleFrame::legacy_get_firmware(0x00);
        assert_eq!(legacy, vec![0, 0, 0, 0, 0, 0x81, 0, 0]);

        // Header: tx=0, len=4, reserved, status=2; payload: 00 00 05 04.
        let response = [0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x05, 0x04];
        let frame = BleFrame::decode_response(&response, 0x00).unwrap();
        assert_eq!(frame.payload, vec![0x00, 0x00, 0x05, 0x04]);
        assert_eq!(decode_firmware_response(&frame.payload), Some((0, 0, 5, 4)));

        let bad_status = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03];
        assert!(BleFrame::decode_response(&bad_status, 0x00).is_err());
        assert!(BleFrame::decode_response(&response, 0x01).is_err());
        let short = [0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00];
        assert!(BleFrame::decode_response(&short, 0x00).is_err());
    }

    #[test]
    fn hex_helpers_roundtrip() {
        let bytes = [0xDE, 0xAD, 0xBE, 0xEF];
        assert_eq!(hex_compact(&bytes), "de ad be ef");
        assert_eq!(parse_hex("de ad be ef").unwrap(), bytes);
        assert_eq!(parse_hex("deadbeef").unwrap(), bytes);
        assert!(parse_hex("abc").is_err());
        let dump = hex_dump(&bytes);
        assert!(dump.contains("0000"));
        assert!(dump.contains("de ad be ef"));
    }
}

#[cfg(test)]
mod k64_tests {
    use super::*;

    #[test]
    fn k64_command_checksum_and_fields() {
        let f = k64_command_frame(1, 0x80, 0x2A);
        assert_eq!(f[0], 0x02);
        assert_eq!(f[2], 0x61);
        assert_eq!(f[6], 0x04);
        assert_eq!(f[7], 0x00);
        assert_eq!(f[8], 0x00);
        assert_eq!(f[9], 0x80);
        assert_eq!(f[10], 0x2A);
        assert_eq!(f[62], k64_checksum(&f));
        assert_eq!(f[63], 0x00);
    }

    #[test]
    fn k64_direct_frame_layout() {
        let colors: Vec<Rgb> = (0..9).map(|i| [i as u8, 100 + i as u8, 200]).collect();
        let f = k64_direct_frame(5, 0x00, &colors).unwrap();
        assert_eq!(f[0], 0x02);
        assert_eq!(f[2], 0x65);
        assert_eq!(f[6], 32);
        assert_eq!(f[7], 0x0F);
        assert_eq!(f[8], 0x03);
        assert_eq!(f[9], 0x00);
        assert_eq!(&f[12..15], &[0, 0, 8]);
        assert_eq!(&f[15..18], &[0, 100, 200]);
        assert_eq!(&f[39..42], &[8, 108, 200]);
        assert_eq!(f[62], 0x00);
    }

    #[test]
    fn k64_connect_force_chroma_and_general_frames() {
        let c = k64_connect_frame(0, 0x00);
        assert_eq!(c[0], 0x02);
        assert_eq!(c[2], 0x60);
        assert_eq!(c[6], 0x04);
        assert_eq!(&c[7..10], &[0, 0, 0]);
        assert_eq!(&c[10..13], &[0x02, 0x00, 0x00]);
        assert_eq!(c[62], k64_checksum(&c));
        assert_eq!(c[63], 0x00);

        let force = k64_force_chroma_frame(1, 0x00, true);
        assert_eq!(force[2], 0x61);
        assert_eq!(force[6], 0x05);
        assert_eq!(&force[10..14], &[0xE8, 0x00, 0x01, 0x01]);
        assert_eq!(force[62], k64_checksum(&force));
        let release = k64_force_chroma_frame(1, 0x80, false);
        assert_eq!(&release[9..14], &[0x80, 0xE8, 0x00, 0x01, 0x00]);

        // Static effect (0xC0 0x01 0x01) and brightness (0xC1 0x01 0xFF) use the same shape.
        let static_fx = k64_mode_frame(2, 0x00, 0x01);
        assert_eq!(static_fx[6], 0x05);
        assert_eq!(&static_fx[10..14], &[0xC0, 0x00, 0x01, 0x01]);
        assert_eq!(static_fx[62], k64_checksum(&static_fx));
        let bright = k64_brightness_frame(2, 0x00, 0xFF);
        assert_eq!(bright, k64_general_frame(2, 0x00, 0xC1, &[0xFF]));
        assert_eq!(bright[62], k64_checksum(&bright));
    }

    #[test]
    fn k64_reply_match_accepts_status_05_and_set_replies() {
        // Live reply captured from the wired Kraken V4 for brightness C1 (seq 0x60).
        let mut raw = [0u8; 64];
        raw[0] = 0x02;
        raw[1] = 0x02;
        raw[2] = 0x60;
        raw[6] = 0x05;
        raw[8] = 0x80;
        raw[9] = 0x80;
        raw[10] = 0xC1;
        raw[11] = 0x01;
        raw[12] = 0x01;
        raw[13] = 0xFF;
        raw[62] = 0x59;
        assert!(k64_reply_is_for(&raw, 0, 0x00, 0xC1));
        assert!(k64_parse_set_reply(&raw, 0, 0x00, 0xC1));
        assert!(!k64_reply_is_for(&raw, 1, 0x00, 0xC1));
        // A rejected command (status 0x05) still matches so the caller can name the status.
        raw[1] = 0x05;
        raw[62] ^= 0x02 ^ 0x05;
        assert!(k64_reply_is_for(&raw, 0, 0x00, 0xC1));
        assert!(!k64_parse_set_reply(&raw, 0, 0x00, 0xC1));
    }

    #[test]
    fn k64_speaker_eq_status_is_set_9e_and_get_1e() {
        let off = k64_speaker_eq_status_frame(5, 0x00, false);
        assert_eq!((off[6], off[10], off[11], off[12], off[13]), (0x05, 0x9E, 0x00, 0x01, 0x00));
        assert_eq!(off[62], k64_checksum(&off));
        let on = k64_speaker_eq_status_frame(1, 0x80, true);
        assert_eq!((on[9], on[10], on[11], on[12], on[13]), (0x80, 0x9E, 0x00, 0x01, 0x01));
        assert_eq!(on[62], k64_checksum(&on));
        assert_eq!(K64_CMD_GET_LINK, 0x20);
        assert_eq!(K64_CMD_GET_CHROMA, 0x40);
        assert_eq!(K64_CMD_GET_BRIGHTNESS, 0x41);
        assert_eq!(K64_CMD_GET_SPEAKER_EQ_STATUS, 0x1E);
        assert_eq!(K64_CMD_SET_SPEAKER_EQ_STATUS, 0x9E);
    }

    #[test]
    fn k64_wireless_flags() {
        assert_eq!(k64_wireless_flag(0x056B), 0x00);
        assert_eq!(k64_wireless_flag(0x056C), 0x80);
        assert!(k64_pid_supported(0x056B));
        assert!(k64_pid_supported(0x056C));
        assert!(!k64_pid_supported(0x028D));
    }

    #[test]
    fn k64_reply_parser_accepts_golden_charging_reply() {
        // Charging reply fixture: report id 02, seq 0x61, cmd 0x2A, value 0x01 at arguments[3].
        let mut raw = [0u8; 64];
        raw[0] = 0x02;
        raw[2] = 0x61;
        raw[8] = 0x80;
        raw[9] = 0x80;
        raw[10] = 0x2A;
        raw[11] = 0x01;
        raw[12] = 0x01;
        raw[13] = 0x01;
        // Checksum over the payload after stripping the report id.
        let mut sum = 0u8;
        for b in &raw[1..62] {
            sum ^= *b;
        }
        raw[62] = sum;
        let data = k64_parse_reply(&raw, 1, 0x80, 0x2A).expect("reply parses");
        assert_eq!(data[0], 0x01);
        assert!(k64_parse_reply(&raw, 2, 0x80, 0x2A).is_none());
        assert!(k64_parse_reply(&raw, 1, 0x80, 0x21).is_none());
        raw[62] ^= 0xFF;
        assert!(k64_parse_reply(&raw, 1, 0x80, 0x2A).is_none());
    }
}

/// 5-byte value command for the Kraken V4 accessory protocol:
/// `data_size = 5`, command at `frame[10]`, `frame[11] = 0x00`, selector/token `0x01` at
/// `frame[12]`, value at `frame[13]`.
pub fn k64_accessory_value_frame(seq: u8, flag: u8, command: u8, selector: u8, value: u8) -> [u8; 64] {
    let mut f = k64_base(seq, 0x00, 0x00, 0x05, flag);
    f[10] = command;
    f[11] = 0x00;
    f[12] = selector;
    f[13] = value;
    k64_with_checksum(f)
}

/// 10-band custom audio equalizer command `0x95`: count byte `0x0A`, ten signed dB values
/// clamped to -12..=+12, then three zero bytes. Live-proven: `0x95` edits the ACTIVE preset,
/// so select Custom (SET `0x93` with 0xFF) first; a curve sent while Game is active is ignored.
pub fn k64_eq_frame(seq: u8, flag: u8, bands: &[i8; 10]) -> [u8; 64] {
    // Live-verified layout: data starts at byte 12 (count 0x0A), ten signed dB values at
    // bytes 13..23, three zero bytes at 23..26, data_size 14.
    let mut f = k64_base(seq, 0x00, 0x00, 0x0E, flag);
    f[10] = 0x95;
    f[11] = 0x00;
    f[12] = 0x0A;
    for (i, b) in bands.iter().enumerate() {
        f[13 + i] = b.clamp(&-12, &12).to_le_bytes()[0];
    }
    f[23] = 0;
    f[24] = 0;
    f[25] = 0;
    k64_with_checksum(f)
}

/// Kraken V4 audio equalizer preset values for command `0x93`.
pub const K64_EQ_GAME: u8 = 0x07;
pub const K64_EQ_MUSIC: u8 = 0x08;
pub const K64_EQ_MOVIE: u8 = 0x09;
pub const K64_EQ_CUSTOM: u8 = 0xFF;

/// Kraken V4 microphone equalizer preset values for command `0x96`.
pub const K64_MIC_EQ_BOOST: u8 = 0x01;
pub const K64_MIC_EQ_BROADCAST: u8 = 0x02;
pub const K64_MIC_EQ_CONFERENCE: u8 = 0x03;

/// Kraken V4 audio/monitoring command numbers (64-byte report-0x02 protocol).
/// GET commands answer with the current value; SET commands are confirmed by a GET read-back.
pub const K64_CMD_GET_EQ_PRESET: u8 = 0x13;
pub const K64_CMD_GET_EQ_BANDS: u8 = 0x15;
pub const K64_CMD_GET_MIC_EQ: u8 = 0x16;
pub const K64_CMD_GET_SIDETONE_ENABLE: u8 = 0x18;
pub const K64_CMD_GET_SIDETONE_LEVEL: u8 = 0x19;
pub const K64_CMD_GET_MIC_MUTE: u8 = 0x55;
pub const K64_CMD_SET_MIC_MUTE: u8 = 0xE9;
pub const K64_CMD_GET_SPEAKER_EQ_STATUS: u8 = 0x1E;
pub const K64_CMD_SET_SPEAKER_EQ_STATUS: u8 = 0x9E;
pub const K64_CMD_GET_LINK: u8 = 0x20;
pub const K64_CMD_GET_CHROMA: u8 = 0x40;
pub const K64_CMD_GET_BRIGHTNESS: u8 = 0x41;
pub const K64_CMD_GET_GAME_CHAT: u8 = 0xE5;
pub const K64_CMD_SET_GAME_CHAT: u8 = 0xE4;
pub const K64_CMD_SET_EQ_PRESET: u8 = 0x93;
pub const K64_CMD_EDIT_EQ: u8 = 0x95;
pub const K64_CMD_SET_MIC_EQ: u8 = 0x96;
pub const K64_CMD_SET_SIDETONE_ENABLE: u8 = 0x98;
pub const K64_CMD_SET_SIDETONE_LEVEL: u8 = 0x99;
/// GET 0x2C reads the wireless power saving (auto power off) timeout in minutes.
/// SET 0xAC writes it with frame bytes `00 ac 00 01 TO ...` (`frame[11]=0x00`, `frame[12]=0x01`,
/// `frame[13]=TO`; 0 = off, 15..=60 minutes). Live-verified 2026-12-21 on wired 0x056B: SET 0xAC 30 -> status 0x02 ->
/// GET 0x2C = 0x1E; SET 0xAC 45 -> GET 0x2C = 0x2D; SET 0xAC 0 -> GET 0x2C = 0x00.
/// The set frame matches the OpenRGB Kraken V4 capture (command 0xAC, data 01 TO 00 00 00).
pub const K64_CMD_GET_WIRELESS_TIMEOUT: u8 = 0x2C;
pub const K64_CMD_SET_WIRELESS_TIMEOUT: u8 = 0xAC;

/// Decode the GET 0x2C reply: one byte, minutes. Valid values are 0 (off) or 15..=60.
pub fn k64_decode_timeout_minutes(data: &[u8]) -> Option<u8> {
    let m = *data.first()?;
    if m == 0 || (15..=60).contains(&m) {
        Some(m)
    } else {
        None
    }
}

/// Firmware speaker EQ status frame: SET `0x9E`, selector `0x01`, value `0` off / `1` on.
/// The matching GET `0x1E` returns the current status byte. Synapse calls this
/// "setSpeakerPresetEQStatus" (FW EQ) and disables it while THX Spatial Audio is on.
pub fn k64_speaker_eq_status_frame(seq: u8, flag: u8, enabled: bool) -> [u8; 64] {
    k64_accessory_value_frame(seq, flag, K64_CMD_SET_SPEAKER_EQ_STATUS, 0x01, u8::from(enabled))
}

/// Decode the 10 EQ band bytes from GET 0x15 (signed dB values, -12..=+12).
/// The reply data starts with band 1 (31 Hz). The count byte 0x0A lives in the frame
/// header, not in the data. `k64_parse_reply` returns the rest of the frame, so the
/// buffer includes zero padding after the 10 bands; read only the first 10 bytes.
pub fn k64_decode_eq_bands(data: &[u8]) -> Option<[f32; 10]> {
    if data.len() < 10 {
        return None;
    }
    let bands: &[u8] = &data[..10];
    Some(std::array::from_fn(|i| (bands[i] as i8 as f32).clamp(-12.0, 12.0)))
}

/// Parse a reply to a Kraken V4 set command. Status byte `0x02` means the headset accepted it;
/// status `0x05` means it rejected the command. Live replies use the same checksum rule as queries.
pub fn k64_parse_set_reply(raw: &[u8; 64], seq: u8, flag: u8, command: u8) -> bool {
    // Match the query parser: strip the report ID when byte 0 holds it, then check payload fields.
    let payload: &[u8] = if raw[0] == K64_REPORT_ID { &raw[1..] } else { &raw[..] };
    if payload.len() < 62 {
        return false;
    }
    // payload[0] is the status byte (raw[1]); 0x02 means accepted, 0x05 means rejected.
    if payload[0] != 0x02 {
        return false;
    }
    if (payload[1] & 0x1F) != (seq & 0x1F) {
        return false;
    }
    if payload[7] != 0x80 {
        return false;
    }
    if payload[8] != flag && !(flag == 0 && payload[8] == 0x80) {
        return false;
    }
    if payload[9] != command || payload[10] != 0x01 {
        return false;
    }
    let mut sum = 0u8;
    for b in &payload[..61] {
        sum ^= *b;
    }
    payload[61] == sum || payload[61] == (sum ^ 0x02)
}

#[cfg(test)]
mod k64_audio_tests {
    use super::*;

    #[test]
    fn k64_audio_value_and_eq_frames_use_live_verified_layout() {
        let f = k64_accessory_value_frame(1, 0x80, K64_CMD_SET_EQ_PRESET, 0x01, K64_EQ_MUSIC);
        assert_eq!(f[0], 0x02);
        assert_eq!(f[2], 0x61);
        assert_eq!(f[6], 0x05);
        assert_eq!(f[9], 0x80);
        assert_eq!(f[10], 0x93);
        assert_eq!(f[12], 0x01);
        assert_eq!(f[13], 0x08);
        assert_eq!(f[62], k64_checksum(&f));

        let bands: [i8; 10] = [2, 1, 0, -1, -2, -1, 0, 1, 2, 1];
        let eq = k64_eq_frame(3, 0x00, &bands);
        assert_eq!(eq[6], 0x0E);
        assert_eq!(eq[10], 0x95);
        assert_eq!(eq[11], 0x00);
        assert_eq!(eq[12], 0x0A);
        for (i, b) in bands.iter().enumerate() {
            assert_eq!(eq[13 + i], *b as u8);
        }
        assert_eq!(&eq[23..26], &[0, 0, 0]);
        assert_eq!(eq[62], k64_checksum(&eq));
    }

    #[test]
    fn k64_audio_commands_and_band_decoder_match_confirmed_reads() {
        assert_eq!((K64_CMD_GET_EQ_PRESET, K64_CMD_SET_EQ_PRESET), (0x13, 0x93));
        assert_eq!((K64_CMD_GET_EQ_BANDS, K64_CMD_EDIT_EQ), (0x15, 0x95));
        assert_eq!((K64_CMD_GET_MIC_EQ, K64_CMD_SET_MIC_EQ), (0x16, 0x96));
        assert_eq!((K64_CMD_GET_SIDETONE_ENABLE, K64_CMD_SET_SIDETONE_ENABLE), (0x18, 0x98));
        assert_eq!((K64_CMD_GET_SIDETONE_LEVEL, K64_CMD_SET_SIDETONE_LEVEL), (0x19, 0x99));
        assert_eq!((K64_CMD_GET_MIC_MUTE, K64_CMD_SET_MIC_MUTE), (0x55, 0xE9));
        assert_eq!((K64_CMD_GET_GAME_CHAT, K64_CMD_SET_GAME_CHAT), (0xE5, 0xE4));
        // Wireless power saving timeout: GET 0x2C reads minutes; SET 0xAC writes 01 TO 00 00 00.
        assert_eq!((K64_CMD_GET_WIRELESS_TIMEOUT, K64_CMD_SET_WIRELESS_TIMEOUT), (0x2C, 0xAC));
        assert_eq!(k64_decode_timeout_minutes(&[0x1E]), Some(30));
        assert_eq!(k64_decode_timeout_minutes(&[0x2D]), Some(45));
        assert_eq!(k64_decode_timeout_minutes(&[0x00]), Some(0));
        assert_eq!(k64_decode_timeout_minutes(&[0x0A]), None);
        assert_eq!(k64_decode_timeout_minutes(&[]), None);
        let t = k64_accessory_value_frame(2, 0x00, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, 30);
        assert_eq!((t[6], t[9], t[10], t[11], t[12], t[13]), (0x05, 0x00, 0xAC, 0x00, 0x01, 0x1E));
        assert_eq!(&t[14..17], &[0, 0, 0]);
        assert_eq!(t[62], k64_checksum(&t));
        let tw = k64_accessory_value_frame(3, 0x80, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, 45);
        assert_eq!((tw[9], tw[10], tw[12], tw[13]), (0x80, 0xAC, 0x01, 0x2D));
        assert_eq!(tw[62], k64_checksum(&tw));
        // Live wired reply for GET 0x15: signed band values.
        let read = k64_decode_eq_bands(&[0x01, 0x02, 0x01, 0xFE, 0x00, 0x02, 0x03, 0x01, 0x01, 0xFF]).expect("10-byte bands");
        assert_eq!(read, [1.0, 2.0, 1.0, -2.0, 0.0, 2.0, 3.0, 1.0, 1.0, -1.0]);
        // Live reply parser keeps the zero padding after the 10 bands: band 1 must stay first.
        let mut raw = [0u8; 64];
        raw[0] = 0x02;
        raw[1] = 0x02;
        raw[2] = 0x63;
        raw[6] = 0x0E;
        raw[8] = 0x80;
        raw[9] = 0x80;
        raw[10] = 0x15;
        raw[11] = 0x01;
        raw[12] = 0x0A;
        raw[13..23].copy_from_slice(&[0x01, 0x02, 0x01, 0xFE, 0x00, 0x02, 0x03, 0x01, 0x01, 0xFF]);
        raw[23] = 0x00;
        let mut sum = 0u8;
        for b in &raw[1..62] {
            sum ^= *b;
        }
        raw[62] = sum;
        let data = k64_parse_reply(&raw, 0x63, 0x00, 0x15).expect("0x15 reply parses");
        assert!(data.len() > 10, "reply keeps trailing frame bytes");
        assert_eq!(k64_decode_eq_bands(&data), Some(read), "band 1 must stay first in the padded reply buffer");
        assert!(k64_decode_eq_bands(&[0x01, 0x02]).is_none());
        // Game/chat balance SET frame: class 0xE4, selector 0x01, value in byte 13.
        let f = k64_accessory_value_frame(2, 0x80, K64_CMD_SET_GAME_CHAT, 0x01, 10);
        assert_eq!((f[9], f[10], f[11], f[12], f[13]), (0x80, 0xE4, 0x00, 0x01, 10));
        assert_eq!(f[62], k64_checksum(&f));
        let m = k64_accessory_value_frame(3, 0x00, K64_CMD_SET_MIC_MUTE, 0x01, 1);
        assert_eq!((m[9], m[10], m[11], m[12], m[13]), (0x00, 0xE9, 0x00, 0x01, 1));
    }

    #[test]
    fn k64_set_reply_accepts_only_status_02_with_matching_fields() {
        // Live reply captured from the wired Kraken V4 for command 0x93 (seq 1, status 0x02).
        let mut raw = [0u8; 64];
        raw[0] = 0x02;
        raw[1] = 0x02;
        raw[2] = 0x61;
        raw[6] = 0x05;
        raw[8] = 0x80;
        raw[9] = 0x80;
        raw[10] = 0x93;
        raw[11] = 0x01;
        raw[12] = 0x01;
        raw[62] = 0xF5;
        assert!(k64_parse_set_reply(&raw, 1, 0x00, 0x93));
        assert!(!k64_parse_set_reply(&raw, 2, 0x00, 0x93));
        assert!(!k64_parse_set_reply(&raw, 1, 0x00, 0x95));
        for b in &mut raw[1..62] {
            *b = 0;
        }
        raw[1] = 0x05;
        raw[2] = 0x61;
        raw[8] = 0x80;
        raw[9] = 0x80;
        raw[10] = 0x95;
        raw[11] = 0x01;
        assert!(!k64_parse_set_reply(&raw, 1, 0x00, 0x95));
    }
}
