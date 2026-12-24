//! Non-Windows platform layer. Detection and live transport are unavailable.

pub const LIVE_TRANSPORT_SUPPORTED: bool = false;

/// Non-Windows stub: handle counts are Windows only.
pub fn process_handle_count() -> Option<u32> {
    None
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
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

#[derive(Clone, Copy, Debug, Default)]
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

pub fn detect_razer_apps() -> Vec<RazerAppProcess> {
    Vec::new()
}

pub fn close_razer_apps() -> Result<Vec<String>, String> {
    Err("Closing apps is implemented for Windows only.".into())
}

pub fn detect_chroma_sdk_apps() -> Vec<ChromaSdkApp> {
    Vec::new()
}

pub fn scan_hid_interfaces() -> Result<Vec<HidInterface>, String> {
    Err("HID enumeration and transport are implemented for Windows only.".into())
}

pub fn list_processes() -> Vec<ProcessInfo> {
    Vec::new()
}

pub fn foreground_fullscreen_process(_procs: &[ProcessInfo]) -> Option<String> {
    None
}

pub fn hid_exchange(_device_path: &str, _report: &[u8; 90]) -> Result<[u8; 90], String> {
    Err("Live HID transport is implemented for Windows only.".into())
}

pub fn hid_product_name(_device_path: &str) -> Option<String> {
    None
}

pub fn logitech_hidpp_exchange(_device_path: &str, _request: &[u8; 20]) -> Result<[u8; 20], String> {
    Err("Logitech HID++ is implemented for Windows only.".into())
}

pub fn hid_send_output_report(_device_path: &str, _allowed_vids: &[u16], _data: &[u8]) -> Result<(), String> {
    Err("Standard HID output reports are implemented for Windows only.".into())
}

pub fn reddragon_hid_exchange(_device_path: &str, _request: &[u8; 64]) -> Result<[u8; 64], String> {
    Err("RedDragon EVision reports are implemented for Windows only.".into())
}

pub fn hid_caps(_device_path: &str) -> Option<HidCaps> {
    None
}

/// Stub session for non-Windows builds: no live transport.
pub struct KrakenSession {
    device_path: String,
}

impl KrakenSession {
    pub fn device_path(&self) -> &str {
        &self.device_path
    }

    pub fn send(&self, _frame: &[u8; 64]) -> Result<(), String> {
        Err("Live HID transport is implemented for Windows only.".into())
    }

    /// No live session exists on this platform, so there is never input to drain.
    pub fn drain_input(&self) -> usize {
        0
    }

    pub fn exchange(&self, _frame: &[u8; 64], _seq: u8, _flag: u8, _command: u8) -> Result<[u8; 64], String> {
        Err("Live HID transport is implemented for Windows only.".into())
    }
}

pub fn kraken_v4_session_open(_device_path: &str) -> Result<KrakenSession, String> {
    Err("Live HID transport is implemented for Windows only.".into())
}

pub fn kraken_v4_send(_device_path: &str, _frame: &[u8; 64]) -> Result<(), String> {
    Err("Live HID transport is implemented for Windows only.".into())
}

pub fn kraken_v4_exchange(_device_path: &str, _frame: &[u8; 64], _seq: u8, _flag: u8, _command: u8) -> Result<[u8; 64], String> {
    Err("Live HID transport is implemented for Windows only.".into())
}

pub fn send_key_chord(_chord: &str) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn send_key_state(_name: &str, _up: bool) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn send_text_unicode(_text: &str) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn send_mouse_button(_button: &str, _down: bool) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn send_mouse_move(_dx: i32, _dy: i32) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn send_scroll(_notches: i32) -> Result<(), String> {
    Err("Live macro output is implemented for Windows only.".into())
}

pub fn live_transport_supported() -> bool {
    LIVE_TRANSPORT_SUPPORTED
}

pub fn hid_access_note() -> Option<String> {
    None
}

/// Non-Windows stub: device-change watching is Windows only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceEvent {
    Arrival,
    Removal,
}

pub struct DeviceWatcher;

impl DeviceWatcher {
    pub fn start() -> Self {
        DeviceWatcher
    }
    pub fn start_watching(_ctx: eframe::egui::Context) -> Self {
        DeviceWatcher
    }
    pub fn is_armed(&self) -> bool {
        false
    }
    pub fn error(&self) -> Option<String> {
        Some("device-change watching is implemented for Windows only".into())
    }
    pub fn take_change(&self) -> bool {
        false
    }
    pub fn take_theme_change(&self) -> bool {
        false
    }
}

pub fn inject_device_event(_event: DeviceEvent) -> Result<(), String> {
    Err("Synthetic device events are implemented for Windows only.".into())
}
