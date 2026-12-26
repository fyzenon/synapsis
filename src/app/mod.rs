//! Synapsis desktop UI: application state, shell (top bar, sidebar, status bar),
//! overlays, and page dispatch.

mod bg_scan;
mod brand_pages;
mod chroma_apps;
mod clips;
mod connect;
mod dashboard;
mod device_art;
mod devices;
mod ffmpeg_setup;
mod driver_lab;
mod effects;
mod linked;
mod macros;
mod performance;
mod profiles;
mod sensa;
mod settings;
mod shell;
mod studio;
mod visualizer;
mod theme;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, CornerRadius, FontId, Frame, Id, Layout,
    Margin, Order, RichText, ScrollArea, Sense, Stroke, TopBottomPanel,
};

use crate::core::catalog;
use crate::core::macro_engine::{MacroEvent, MacroEventKind};
use crate::core::model::*;
use crate::core::state::*;
use crate::driver::{
    self, device_facts, effect_bit, is_keyboard_or_mouse, k64_pid_supported, openrazer_facts, DriverEngine,
    HidInterface, LogLevel,
};

use theme::*;
use widgets::*;

// ---------------------------------------------------------------------------
// Navigation and UI-only state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Devices,
    Effects,
    Studio,
    Performance,
    Macros,
    Linked,
    Profiles,
    Connect,
    ChromaApps,
    Visualizer,
    Sensa,
    GamerRoom,
    Modules,
    Shortcuts,
    Clips,
    DriverLab,
    Settings,
}

impl Page {
    /// Left sidebar sections: existing page names, grouped under four headings.
    pub const SIDEBAR_GROUPS: [(&'static str, &'static [(Page, &'static str)]); 4] = [
        (
            "SYNAPSE",
            &[
                (Page::Dashboard, "DASHBOARD"),
                (Page::Devices, "DEVICES"),
                (Page::Modules, "MODULES"),
                (Page::Linked, "LINKED GAMES"),
            ],
        ),
        (
            "CHROMA",
            &[
                (Page::Effects, "CHROMA EFFECTS"),
                (Page::Studio, "CHROMA STUDIO"),
                (Page::Visualizer, "VISUALIZER"),
                (Page::ChromaApps, "CHROMA APPS"),
                (Page::Connect, "CHROMA CONNECT"),
                (Page::Sensa, "SENSA HD"),
                (Page::GamerRoom, "GAMER ROOM"),
            ],
        ),
        (
            "BOOSTER & CLIPS",
            &[(Page::Performance, "PERFORMANCE"), (Page::Clips, "CLIPS")],
        ),
        (
            "AUTOMATION & SYSTEM",
            &[
                (Page::Profiles, "PROFILES"),
                (Page::Shortcuts, "SHORTCUTS"),
                (Page::Macros, "MACROS"),
                (Page::DriverLab, "DRIVER LAB"),
            ],
        ),
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Devices => "devices",
            Self::Effects => "effects",
            Self::Studio => "studio",
            Self::Performance => "performance",
            Self::Macros => "macros",
            Self::Linked => "linked",
            Self::Profiles => "profiles",
            Self::Connect => "connect",
            Self::ChromaApps => "chroma-apps",
            Self::Visualizer => "visualizer",
            Self::Sensa => "sensa",
            Self::GamerRoom => "gamer-room",
            Self::Modules => "modules",
            Self::Shortcuts => "shortcuts",
            Self::Clips => "clips",
            Self::DriverLab => "driver-lab",
            Self::Settings => "settings",
        }
    }

    pub fn from_key(key: &str) -> Option<Page> {
        match key.trim().to_ascii_lowercase().as_str() {
            "dashboard" => Some(Page::Dashboard),
            "devices" => Some(Page::Devices),
            "effects" | "chroma" => Some(Page::Effects),
            "studio" => Some(Page::Studio),
            "performance" | "booster" => Some(Page::Performance),
            "macros" => Some(Page::Macros),
            "linked" => Some(Page::Linked),
            "profiles" => Some(Page::Profiles),
            "connect" => Some(Page::Connect),
            "chroma-apps" | "chromaapps" | "apps" => Some(Page::ChromaApps),
            "visualizer" => Some(Page::Visualizer),
            "sensa" | "haptics" => Some(Page::Sensa),
            "gamer-room" | "gamerroom" | "room" => Some(Page::GamerRoom),
            "modules" | "installer" => Some(Page::Modules),
            "shortcuts" => Some(Page::Shortcuts),
            "clips" | "clip" | "clipper" | "game-clips" => Some(Page::Clips),
            "driver-lab" | "driverlab" | "lab" => Some(Page::DriverLab),
            "settings" => Some(Page::Settings),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Devices => "Devices",
            Self::Effects => "Chroma Effects",
            Self::Studio => "Chroma Studio",
            Self::Performance => "Performance",
            Self::Macros => "Macros",
            Self::Linked => "Linked Games",
            Self::Profiles => "Profiles",
            Self::Connect => "Chroma Connect",
            Self::ChromaApps => "Chroma Apps",
            Self::Visualizer => "Chroma Visualizer",
            Self::Sensa => "Sensa HD",
            Self::GamerRoom => "Gamer Room",
            Self::Modules => "Devices & Modules",
            Self::Shortcuts => "Global Shortcuts",
            Self::Clips => "Clips",
            Self::DriverLab => "Driver Lab",
            Self::Settings => "Settings",
        }
    }

    /// Short tab names for the top-navigation layout (Adrenalin design).
    pub fn tab_label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Devices => "Devices",
            Self::Effects => "Effects",
            Self::Studio => "Studio",
            Self::Visualizer => "Visualizer",
            Self::ChromaApps => "Apps",
            Self::Connect => "Connect",
            Self::Sensa => "Sensa HD",
            Self::GamerRoom => "Gamer Room",
            Self::Modules => "Modules",
            Self::Linked => "Linked Games",
            Self::Performance => "Performance",
            Self::Clips => "Clips",
            Self::Profiles => "Profiles",
            Self::Shortcuts => "Shortcuts",
            Self::Macros => "Macros",
            Self::DriverLab => "Driver Lab",
            Self::Settings => "Settings",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Dashboard => "DA",
            Self::Devices => "DE",
            Self::Effects => "CH",
            Self::Studio => "ST",
            Self::Performance => "PF",
            Self::Macros => "MA",
            Self::Linked => "LG",
            Self::Profiles => "PR",
            Self::Connect => "CN",
            Self::ChromaApps => "CA",
            Self::Visualizer => "VZ",
            Self::Sensa => "SH",
            Self::GamerRoom => "GR",
            Self::Modules => "MO",
            Self::Shortcuts => "GS",
            Self::Clips => "CL",
            Self::DriverLab => "DL",
            Self::Settings => "SE",
        }
    }

    pub fn kicker(self) -> &'static str {
        match self {
            Self::Dashboard => "Overview",
            Self::Devices => "Hardware",
            Self::Effects => "Quick lighting",
            Self::Studio => "Layered lighting",
            Self::Performance => "Game booster",
            Self::Macros => "Automation",
            Self::Linked => "Automation",
            Self::Profiles => "Workspace",
            Self::Connect => "Chroma ecosystem",
            Self::ChromaApps => "Chroma ecosystem",
            Self::Visualizer => "Audio reactive",
            Self::Sensa => "Haptics",
            Self::GamerRoom => "Room lighting",
            Self::Modules => "Modules",
            Self::Shortcuts => "Automation",
            Self::Clips => "Game clipping",
            Self::DriverLab => "Protocol and safety",
            Self::Settings => "Application",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioTool {
    Select,
    Pen,
    Eraser,
    Bucket,
    Line,
    Rect,
}

impl StudioTool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Pen => "Pen",
            Self::Eraser => "Eraser",
            Self::Bucket => "Bucket",
            Self::Line => "Line",
            Self::Rect => "Rect",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Select => "Click an LED to toggle it on the active layer mask.",
            Self::Pen => "Click or drag LEDs to paint the brush colour. Right-click erases.",
            Self::Eraser => "Click or drag LEDs to clear their paint stroke, so the layer stack shows through.",
            Self::Bucket => "Click to fill the whole canvas with the brush colour.",
            Self::Line => "Click a start LED, then click an end LED to paint a straight line of LEDs.",
            Self::Rect => "Click one corner LED, then click the opposite corner to fill a rectangle of LEDs.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevicesTab {
    Mine,
    Catalog,
}

impl DevicesTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mine => "My Devices",
            Self::Catalog => "Device Catalog",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeDevice {
    pub key: String,
    pub spec: DeviceSpec,
    pub origin: DeviceOrigin,
    /// Live HID interface paths from the read-only HID scan.
    pub interfaces: Vec<String>,
    pub selected_interface: usize,
    pub firmware: Option<(u8, u8, u8, u8)>,
    pub serial: Option<String>,
    pub device_mode: Option<u8>,
    pub battery: Option<(u8, bool)>,
    /// Real read-only probe result for this connected device (None when probing was skipped).
    pub probe: Option<driver::DeviceProbe>,
    /// Non-Razer backend state (Logitech HID++ or RedDragon standard HID). None for Razer.
    pub brand_data: Option<driver::brands::BrandData>,
}

impl RuntimeDevice {
    pub fn interface_path(&self) -> Option<&str> {
        self.interfaces.get(self.selected_interface).map(|s| s.as_str())
    }

    /// Real connection state text for the device page and the device list.
    pub fn connection_label(&self) -> String {
        if let Some(data) = &self.brand_data {
            return data.connection.clone();
        }
        match self.spec.pid {
            0x056C => "Connected (wireless dongle)".into(),
            _ if self.spec.category.is_audio() => "Connected (USB cable)".into(),
            _ => "Connected (USB HID)".into(),
        }
    }

    pub fn brand(&self) -> Brand {
        self.spec.brand
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// Link state of the Kraken V4 wireless headset behind the 0x056C dongle, from the read-only
/// dongle link-check probe. Values come from the real dongle only and are never simulated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DongleLinkState {
    /// No detected 0x056C dongle, so there is no wireless link to report.
    NoDongle,
    /// A read-only link probe is running right now.
    Checking,
    /// The dongle returned a reply to the link check, so a linked headset answered.
    Linked,
    /// The dongle link check got no answer, so no headset is linked (or it is powered off).
    NotLinked,
    /// A safety guard or app state blocked the read-only check; the text says why.
    Blocked(String),
    /// The probe could not get a usable answer; the text says why.
    Unknown(String),
}

/// Compact Dashboard status line built from the real detected device list (one PID per detected
/// Settings key for a detected Razer product. The Kraken V4 USB cable (0x056B) and its
/// wireless dongle (0x056C) are one headset, so both links map to the same key and share one
/// set of settings in the active profile. A change made on one link is the same saved setting
/// on the other link. The app pairs the two links by the Kraken V4 product family; the headset
/// has no readable serial number that is shared across both links.
pub fn canonical_device_key(pid: u16) -> String {
    match pid {
        0x056C => "det-056B".to_string(),
        _ => format!("det-{pid:04X}"),
    }
}

/// Razer device family) and the read-only dongle link state. `detected_pids` contains only
/// devices from the live HID scan.
pub fn machine_status_line(detected_pids: &[u16], link: &DongleLinkState) -> String {
    let count = detected_pids.len();
    let count_text = match count {
        0 => "0 devices connected".to_string(),
        1 => "1 device connected".to_string(),
        n => format!("{n} devices connected"),
    };
    let base = detected_pids.contains(&0x056B);
    let dongle = detected_pids.contains(&0x056C);
    let headset = match (base, dongle) {
        (true, true) => "Kraken V4 headset: base 0x056B present, dongle 0x056C present".to_string(),
        (true, false) => "Kraken V4 headset: base 0x056B present, dongle 0x056C not present".to_string(),
        (false, true) => "Kraken V4 headset: base 0x056B not present, dongle 0x056C present".to_string(),
        (false, false) => "no Kraken V4 headset (no base 0x056B, no dongle 0x056C)".to_string(),
    };
    let link_text = if dongle {
        Some(match link {
            DongleLinkState::NoDongle => "wireless headset linked to dongle: not checked yet".to_string(),
            DongleLinkState::Checking => "wireless headset linked to dongle: checking...".to_string(),
            DongleLinkState::Linked => "wireless headset linked to dongle: yes (link check got a reply)".to_string(),
            DongleLinkState::NotLinked => "wireless headset linked to dongle: no (link check got no answer)".to_string(),
            DongleLinkState::Blocked(why) => format!("wireless headset linked to dongle: not checked ({why})"),
            DongleLinkState::Unknown(why) => format!("wireless headset linked to dongle: not checked ({why})"),
        })
    } else {
        None
    };
    match link_text {
        Some(link) => format!("{count_text} · {headset} · {link}"),
        None => format!("{count_text} · {headset}"),
    }
}

/// Short guard text for the compact Dashboard status line (the full sentence stays in toast
/// errors and Driver Lab).
fn short_link_block_reason(reason: &driver::BlockReason) -> String {
    use driver::BlockReason::*;
    match reason {
        SimulationOnly | NotArmed => "live HID is not armed".into(),
        TransportUnavailable => "live HID transport is unavailable".into(),
        SynapseRunning => "Razer Synapse is running".into(),
        GameRunning(_) => "a game is running and Pause writes in games is ON".into(),
        AudioGuard => "Audio Guard is ON".into(),
        MissingInterface => "no live HID interface is selected".into(),
    }
}

/// Short probe error text for the compact status line.
fn short_probe_error(why: &str) -> String {
    if why.contains("Wrong HID collection selected") {
        "wrong HID collection selected".into()
    } else {
        why.to_string()
    }
}

/// Apply a finished dongle probe message to the displayed link state. Returns false and changes
/// nothing when the message belongs to an older generation (stale device list or interface).
fn apply_dongle_probe_result(
    link: &mut DongleLinkState,
    current_gen: u64,
    msg: (u64, driver::WirelessLinkState),
) -> bool {
    let (generation, state) = msg;
    if generation != current_gen {
        return false;
    }
    *link = match state {
        driver::WirelessLinkState::Linked => DongleLinkState::Linked,
        driver::WirelessLinkState::NotLinked => DongleLinkState::NotLinked,
        driver::WirelessLinkState::Unknown(why) => DongleLinkState::Unknown(short_probe_error(&why)),
    };
    true
}

/// Classify an error from a Studio lighting push with the same rule as the rest
/// of the app: a refused frame (keyboards and mice refuse per-key frames), a missing lighting
/// capability or a safety-guard block means SKIPPED with nothing sent; any other error (a
/// transport, timeout or device rejection) is FAILED.
pub fn push_error_status(err: &str) -> ApplyStatus {
    let skipped = err.contains("Per-key custom frames are not sent")
        || err.contains("no Chroma lighting capability")
        || err.contains("Audio Guard is ON")
        || err.contains("Pause writes in games is ON")
        || err.contains("A game process is running")
        || err.contains("Razer Synapse is running")
        || err.contains("Live HID writes are off")
        || err.contains("Live HID transport is available on Windows only")
        || err.contains("No live HID interface is selected");
    if skipped {
        ApplyStatus::Skipped
    } else {
        ApplyStatus::Failed
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub at: Instant,
}

/// Outcome of one device/category step in a profile load or Chroma Sync report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyStatus {
    Sent,
    Skipped,
    Failed,
}

#[derive(Clone, Debug)]
pub struct ApplyLine {
    pub device: String,
    pub category: &'static str,
    pub status: ApplyStatus,
    pub text: String,
}

impl ApplyLine {
    fn new(device: &str, category: &'static str, status: ApplyStatus, text: impl Into<String>) -> Self {
        Self {
            device: device.to_string(),
            category,
            status,
            text: text.into(),
        }
    }
}

/// Per-device result list shown on the Profiles and Chroma Effects pages.
#[derive(Clone, Debug)]
pub struct ApplyReport {
    pub title: String,
    pub lines: Vec<ApplyLine>,
}

impl ApplyReport {
    /// (sent, skipped, failed) line counts.
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut sent = 0usize;
        let mut skipped = 0usize;
        let mut failed = 0usize;
        for line in &self.lines {
            match line.status {
                ApplyStatus::Sent => sent += 1,
                ApplyStatus::Skipped => skipped += 1,
                ApplyStatus::Failed => failed += 1,
            }
        }
        (sent, skipped, failed)
    }
}

/// Runtime state of an automatic per-app profile switch. `previous_profile` is the manual
/// profile to restore when the program exits and the profile's restore option is ON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoSwitchState {
    pub program: String,
    pub label: String,
    pub profile_id: String,
    pub previous_profile: String,
    pub restore_on_exit: bool,
}

/// Result of one automatic-switch evaluation. Pure data so the state machine can be unit
/// tested without an egui context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoSwitchDecision {
    /// New runtime state (None clears it).
    pub state: Option<AutoSwitchState>,
    /// Profile to load; the flag is true when this load restores the previous profile.
    pub load: Option<(String, bool)>,
    /// New Profiles page reason when Some.
    pub reason: Option<String>,
    /// Log text; empty when nothing happened.
    pub note: String,
    /// Toast prefix when a profile is loaded (names the program and the loaded profile).
    pub toast: String,
}

fn auto_stay(state: Option<AutoSwitchState>) -> AutoSwitchDecision {
    AutoSwitchDecision { state, load: None, reason: None, note: String::new(), toast: String::new() }
}

/// Decide what automatic profile switching does on one process scan. Rules: when auto-switch
/// is OFF nothing loads and stale state is cleared (so a later re-enable cannot restore a
/// profile for a program that exited long ago); a running rule program loads its profile once
/// and remembers the profile that was active before; a rule that matches the profile that is
/// already active loads nothing and says so; when the program exits the previous profile
/// loads again if the restore option is ON and it still exists.
pub fn decide_auto_switch(
    enabled: bool,
    state: Option<AutoSwitchState>,
    rule: Option<ProfileRuleMatch>,
    active_profile: &str,
    profile_name: &dyn Fn(&str) -> Option<String>,
) -> AutoSwitchDecision {
    if !enabled {
        return match state {
            Some(prev) if prev.profile_id == active_profile => AutoSwitchDecision {
                state: None,
                load: None,
                reason: Some(format!(
                    "Loaded automatically for {}; auto-switch was turned off before it exited, so this profile stays active.",
                    prev.program
                )),
                note: format!("auto-switch is OFF. Cleared the automatic switch for '{}'.", prev.program),
                toast: String::new(),
            },
            _ => auto_stay(None),
        };
    }
    match rule {
        Some(r) => {
            if state
                .as_ref()
                .map(|a| a.program == r.program && a.profile_id == r.profile_id)
                == Some(true)
            {
                return auto_stay(state);
            }
            // Keep the original manual profile across chained switches. When the tracked
            // switch had no previous profile (its rule matched a profile that was already
            // active), the profile that is active now becomes the previous profile for the
            // new target, so exiting restores it instead of keeping the auto-loaded profile.
            let previous = state
                .as_ref()
                .map(|a| {
                    if a.previous_profile.is_empty() {
                        active_profile.to_string()
                    } else {
                        a.previous_profile.clone()
                    }
                })
                .unwrap_or_else(|| active_profile.to_string());
            let previous_profile = if previous == r.profile_id { String::new() } else { previous };
            let already_active = active_profile == r.profile_id;
            let new_state = AutoSwitchState {
                program: r.program.clone(),
                label: r.label.clone(),
                profile_id: r.profile_id.clone(),
                previous_profile: previous_profile.clone(),
                restore_on_exit: r.restore_on_exit,
            };
            let pname = profile_name(&r.profile_id).unwrap_or_else(|| r.profile_id.clone());
            if already_active {
                let keep_note = if r.restore_on_exit {
                    " The profile stays as it is after it exits (it was already active before the program started)."
                } else {
                    ""
                };
                return AutoSwitchDecision {
                    state: Some(new_state),
                    load: None,
                    reason: Some(format!(
                        "Already active: auto-switch rule for {} matches this profile (nothing was loaded).{keep_note}",
                        r.program
                    )),
                    note: format!(
                        "'{}' ({}) is running; profile '{}' is already active, so nothing was loaded.",
                        r.label, r.program, pname
                    ),
                    toast: String::new(),
                };
            }
            let restore_note = if r.restore_on_exit && !previous_profile.is_empty() {
                " The previous profile returns when it exits."
            } else if !r.restore_on_exit {
                " Restore previous profile on exit is OFF for this profile."
            } else {
                ""
            };
            AutoSwitchDecision {
                state: Some(new_state),
                load: Some((r.profile_id.clone(), false)),
                reason: Some(format!(
                    "Loaded automatically because {} is running (auto-switch rule).{restore_note}",
                    r.program
                )),
                note: format!("'{}' ({}) is running. Loading profile '{}' by itself.", r.label, r.program, pname),
                toast: format!("{} is running: switched to profile '{}'", r.program, pname),
            }
        }
        None => {
            let Some(prev) = state else { return auto_stay(None); };
            if prev.profile_id != active_profile {
                return AutoSwitchDecision {
                    state: None,
                    load: None,
                    reason: Some(format!("{} exited; another profile was selected by hand.", prev.program)),
                    note: format!("{} exited; another profile was selected by hand.", prev.program),
                    toast: String::new(),
                };
            }
            let restore_ok = prev.restore_on_exit
                && !prev.previous_profile.is_empty()
                && profile_name(&prev.previous_profile).is_some();
            if restore_ok {
                let prev_name = profile_name(&prev.previous_profile).unwrap_or_default();
                return AutoSwitchDecision {
                    state: None,
                    load: Some((prev.previous_profile.clone(), true)),
                    reason: Some(format!("Restored after {} exited (restore previous profile is ON).", prev.program)),
                    note: format!("'{}' exited. Restoring the previous profile '{}'.", prev.program, prev_name),
                    toast: format!("{} exited: restored profile '{}'", prev.program, prev_name),
                };
            }
            let kept_reason = if prev.restore_on_exit && prev.previous_profile.is_empty() {
                format!("{} exited; profile kept (it was already active before the program started).", prev.program)
            } else if prev.restore_on_exit {
                format!("{} exited; profile kept because the previous profile is missing.", prev.program)
            } else {
                format!("{} exited; profile kept (restore previous profile is OFF for this profile).", prev.program)
            };
            AutoSwitchDecision {
                state: None,
                load: None,
                reason: Some(kept_reason.clone()),
                note: format!("{} exited. {}", prev.program, kept_reason),
                toast: String::new(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

pub struct SynapsisApp {
    pub data: AppData,
    pub store: Store,
    pub engine: DriverEngine,
    /// RedDragon per-key brush animation and Color On Key Press worker (EVision live colours,
    /// RAM only, 25 fps; sleeps with zero wakeups when no stream is needed).
    pub rd_live: crate::driver::rd_live::Controller,
    /// Synapsis Color On Click worker (Logitech mouse zones, HID++ 0x8070 live RAM).
    pub mouse_click: crate::driver::mouse_click::Controller,
    /// Read-only raw input listener (keyboard + mouse) while a Color On ... switch is on.
    raw_input: Option<crate::driver::raw_input::Listener>,
    raw_input_error: Option<String>,
    /// First-run FFmpeg check modal. When Some the app behind it is blocked.
    ffmpeg_modal: Option<ffmpeg_setup::Modal>,
    /// Path found by the last FFmpeg check (startup, Continue or automatic install). Lets
    /// the features turn on at once when FFmpeg is on the saved user or machine PATH: the
    /// running process PATH does not change until the next start.
    ffmpeg_resolved: Option<PathBuf>,
    pub devices: Vec<RuntimeDevice>,
    pub page: Page,
    /// Round 16 game clipping engine (replay buffer, recording, hotkeys).
    pub clipper: crate::clipper::Clipper,
    pub clips_ui: clips::ClipsUi,

    // Devices
    pub selected_device: Option<String>,
    pub device_detail: bool,
    pub devices_tab: DevicesTab,
    pub catalog_search: String,
    pub catalog_category: Option<DeviceCategory>,
    pub device_tab: DeviceDetailTab,
    /// Last audio action result for a device key: (key, ok, message). Shown in the Audio tab.
    pub audio_status: Option<(String, bool, String)>,
    /// POWER tab state for the device detail that is open: the key synced with GET 0x2C on
    /// this visit, the last confirmed value, a slider drag not yet sent, and the last read error
    /// (None when GET 0x2C succeeded). Cleared when the tab, device or page is left so every
    /// entry to POWER reads the headset again.
    pub power_synced_key: String,
    pub power_confirmed: u8,
    pub power_pending: bool,
    pub power_read_error: Option<String>,

    // Effects
    pub effects_selected: EffectKind,
    pub effects_target: String,
    pub effects_search: String,

    // Studio
    pub studio_tool: StudioTool,
    pub studio_target: String,
    pub studio_selected_layer: Option<String>,
    pub studio_brush: Rgb,
    pub studio_show_mask: bool,
    pub studio_shape_start: Option<usize>,
    pub studio_save_name: String,
    pub studio_frames_pushed: u64,

    // Round 19: Chroma Apps override, Visualizer state, extra global shortcuts.
    pub chroma_override: bool,
    /// Result of the last Chroma Apps scan, shown on the Chroma Apps page.
    pub chroma_scan_note: Option<String>,
    pub viz_on: bool,
    pub viz_loop: Option<crate::loopback::Loopback>,
    pub viz_target: String,
    pub viz_frames: u64,
    pub viz_peak: f32,
    pub viz_bands: [f32; 9],
    pub viz_next: Option<Instant>,
    pub viz_started: Option<Instant>,
    pub viz_error: Option<String>,
    // Round 20: Chroma Connect bridge live state (driver/chroma_bridge.rs holds the SDK callback data).
    pub bridge_registered: bool,
    pub bridge_error: Option<String>,
    pub bridge_events: u64,
    pub bridge_status_events: u64,
    pub bridge_frames: u64,
    pub bridge_live: bool,
    pub bridge_app_specific: bool,
    pub bridge_colors: Option<crate::driver::chroma_bridge::LinkColors>,
    pub bridge_raw: [u32; 5],
    pub bridge_last_seq: u64,
    pub bridge_last_event_at: Option<Instant>,
    pub bridge_last_push: Option<Instant>,
    pub bridge_active: bool,
    pub bridge_armed: bool,
    pub bridge_dirty: bool,
    pub bridge_target: String,
    pub bridge_restore_pending: Option<String>,
    pub bridge_log: Vec<String>,
    shortcut_down: Vec<bool>,
    last_shortcut_poll: Instant,

    // Profiles / macros / linked games
    pub profiles_selected: String,
    /// Why the active profile is active, shown on the Profiles page.
    pub profile_reason: String,
    /// Current automatic per-app profile switch, if one is active.
    pub auto_switch: Option<AutoSwitchState>,
    /// Input for adding a program rule on the selected profile.
    pub profile_new_app: String,
    pub macros_selected: Option<String>,
    pub macro_new_kind: usize,
    pub macro_new_key: String,
    pub macro_new_text: String,
    pub macro_new_delay: u32,
    pub macro_new_x: i32,
    pub macro_new_y: i32,
    pub macro_new_button: usize,
    pub macro_play_started: Option<Instant>,
    pub macro_recording: bool,
    pub macro_record_last: Instant,
    /// Per-macro trigger key/button state for edge detection (50 ms poll).
    pub macro_trigger_down: HashMap<String, bool>,
    /// Macro started by a trigger (Hold, Toggle or fixed trigger) so release/stop can cancel it.
    pub macro_trigger_owner: Option<String>,
    last_macro_trigger_poll: Instant,
    pub linked_name: String,
    pub linked_exe: String,
    pub linked_profile: String,
    /// Round 20: Linked Games search text and the id of the card being dragged.
    pub linked_search: String,
    pub linked_dragging: Option<String>,

    // Driver Lab
    pub lab_target: String,
    pub lab_class: String,
    pub lab_cmd: String,
    pub lab_args: String,
    pub lab_tx: Option<u8>,
    pub lab_show_hex: bool,
    pub lab_result: String,
    pub lab_ble_payload: String,

    // Overlays and clocks
    pub confirm_reset: bool,
    pub toast: Option<Toast>,
    last_frame: Instant,
    pub anim_time: f32,
    /// Startup warm-up: continuous frames for a few seconds let the GPU driver worker settle,
    /// after which on-demand rendering idles at near-zero CPU on this driver.
    warmup_until: Instant,
    last_process_scan: Instant,
    /// Last expensive companion-app scan (Razer apps + Chroma SDK modules).
    last_companion_scan: Instant,
    /// Background process and companion-app scan worker thread.
    bg_scan: bg_scan::BgScan,
    /// Live hotplug: Windows device-interface watch for HID attach/detach events.
    pub watcher: crate::driver::platform::DeviceWatcher,
    last_hid_fallback_scan: Instant,
    /// Result of the last explicit profile load, shown on the Profiles page.
    pub profile_report: Option<ApplyReport>,
    /// Result of the last Chroma Sync action, shown on the Chroma Effects page.
    pub chroma_sync_report: Option<ApplyReport>,
    /// Real-time wireless link state behind the detected 0x056C dongle (Dashboard status line).
    pub dongle_link: DongleLinkState,
    /// Settings shown as waiting for a linked headset when the 0x056C dongle has none.
    pub dongle_pending: Vec<String>,
    dongle_probe_rx: Option<Receiver<(u64, driver::WirelessLinkState)>>,
    dongle_probe_gen: u64,
    last_dongle_check: Instant,
    /// Last known window geometry, saved to window.json between runs.
    window_state: WindowState,
    /// True once a saved or measured window position exists. On a first run (no window.json)
    /// the window keeps the place Windows gave it when it is reopened from the tray.
    window_geometry_known: bool,
    window_dirty: bool,
    window_last_save: Instant,
    /// Tray icon events (Open / Exit) from the hidden tray window thread.
    tray_rx: Option<Receiver<crate::tray::TrayEvent>>,
    /// True only after the tray menu's Exit Synapsis command (or OS shutdown) allows the
    /// window to close for real; a normal close button press hides to the tray instead.
    allow_exit: bool,
    pub start_hidden_startup: bool,
    /// Context used to wake the UI from background events (update result, dongle probe).
    wake_ctx: egui::Context,
    /// Active theme choices and the resolved dark/light palette.
    theme_applied_design: ThemeDesign,
    theme_applied_color: ThemeColor,
    theme_light: bool,
    window_focused: bool,
    /// True while the window is hidden in the tray (periodic scans pause, memory is trimmed).
    hidden_in_tray: bool,
    /// A --startup hidden launch trims the working set again after its warm-up frames end.
    startup_trim_after_warmup: bool,
    /// Razer Synapse, Chroma and Cortex app processes detected by the read-only scan.
    pub razer_apps: Vec<crate::driver::platform::RazerAppProcess>,
    /// Signature of the Razer app list the user dismissed with Continue.
    razer_warning_dismissed_for: Vec<(String, u32)>,
    /// Third-party apps that control lighting through the Razer Chroma SDK now.
    pub chroma_apps: Vec<crate::driver::platform::ChromaSdkApp>,
    /// Last settings that were auto-applied or loaded per device key. A settings change is
    /// found by comparing the active profile with this snapshot.
    pub auto_snapshots: HashMap<String, DeviceSettings>,
    /// When each device's last coalesced auto write was sent.
    pub auto_last_send: HashMap<String, Instant>,
    /// Pending trailing auto write time for each device key (coalescing while dragging).
    auto_due: HashMap<String, Instant>,
    /// Last Logitech onboard memory result: (device key, ok, message).
    pub onboard_status: Option<(String, bool, String)>,
    /// Last Studio data signature that was auto-sent and when it was sent.
    studio_auto_sig: Option<String>,
    studio_auto_last: Option<Instant>,
    /// Built-in updater status shown in Settings > Updates.
    pub update_status: String,
    pub update_busy: bool,
    update_rx: Option<Receiver<crate::updater::UpdateMsg>>,
    startup_update_started: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceDetailTab {
    Lighting,
    Performance,
    Controls,
    Audio,
    Mic,
    Indicators,
    Info,
}

impl DeviceDetailTab {
    pub const ALL: [Self; 7] = [Self::Lighting, Self::Performance, Self::Controls, Self::Audio, Self::Mic, Self::Indicators, Self::Info];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lighting => "Lighting",
            Self::Performance => "Performance",
            Self::Controls => "Controls",
            Self::Audio => "Audio",
            Self::Mic => "Mic",
            Self::Indicators => "Indicators",
            Self::Info => "Info",
        }
    }
}

/// Tabs that have real content for this device. Empty tabs are hidden:
/// - Kraken V4 (0x056B / 0x056C) has no Performance or Controls command, so those tabs are hidden.
///   It gets the separate Mic tab because it has confirmed microphone controls.
/// - Performance shows only when the device has a Performance control: DPI, polling rates,
///   game mode, Hypershift, rapid trigger, analog or calibration. Keyboards, keypads and mice
///   keep it when they list remap or macro capability (so the keyboard/mouse pages that had
///   it before still have it); the Razer Ornata V3 lists none of these, so it is hidden there.
/// - Controls shows only when a keyboard, keypad or mouse has remap or macro capability. The
///   Ornata V3 has neither, so its empty Controls page is hidden.
/// - Audio and Mic show only for the Kraken V4 family, the only models with confirmed audio and
///   microphone commands in this build. Other audio-category models would get an empty Audio page,
///   so that tab is hidden for them.
/// Lighting and Info always show. The first tab (Lighting) is always present, so a hidden
/// selection always has a valid fallback page and never leaves a blank view.
pub fn visible_detail_tabs(spec: &DeviceSpec) -> Vec<DeviceDetailTab> {
    let k64 = k64_pid_supported(spec.pid);
    // Only the Kraken V4 family has confirmed audio controls; other audio models have nothing to show.
    let audio = k64;
    let keyboard_or_mouse = is_keyboard_or_mouse(spec);
    let caps = &spec.capabilities;
    let controls = !k64 && keyboard_or_mouse && (caps.remap || caps.macros);
    let performance = !k64
        && (caps.dpi
            || !caps.polling_rates.is_empty()
            || caps.game_mode
            || caps.hypershift
            || caps.rapid_trigger
            || caps.analog
            || caps.calibration
            || controls);
    let mic = k64;
    DeviceDetailTab::ALL
        .iter()
        .copied()
        .filter(|tab| match tab {
            DeviceDetailTab::Lighting | DeviceDetailTab::Info => true,
            DeviceDetailTab::Performance => performance,
            DeviceDetailTab::Controls => controls,
            DeviceDetailTab::Audio => audio,
            DeviceDetailTab::Mic => mic,
            DeviceDetailTab::Indicators => false,
        })
        .collect()
}

/// Capability-driven tabs for any brand. A tab is listed only when its controls have a real
/// backend for this connected device and at least one supported capability.
pub fn visible_tabs_for_runtime(dev: &RuntimeDevice) -> Vec<DeviceDetailTab> {
    match dev.spec.brand {
        Brand::Razer => visible_detail_tabs_with_probe(&dev.spec, dev.probe.as_ref()),
        Brand::Logitech => {
            let c = &dev.spec.capabilities;
            let mut tabs = Vec::new();
            if c.lighting {
                tabs.push(DeviceDetailTab::Lighting);
            }
            if c.dpi || !c.polling_rates.is_empty() {
                tabs.push(DeviceDetailTab::Performance);
            }
            if c.remap {
                tabs.push(DeviceDetailTab::Controls);
            }
            tabs.push(DeviceDetailTab::Info);
            tabs
        }
        Brand::RedDragon => {
            let c = &dev.spec.capabilities;
            let mut tabs = Vec::new();
            if c.lighting {
                tabs.push(DeviceDetailTab::Lighting);
            }
            if c.remap {
                tabs.push(DeviceDetailTab::Controls);
            }
            if c.standard_leds {
                tabs.push(DeviceDetailTab::Indicators);
            }
            tabs.push(DeviceDetailTab::Info);
            tabs
        }
    }
}

/// Probe-driven tab rule: a tab shows only when the connected device actually answered the
/// probe for that service. The known-model table is only the fallback hint when no probe ran
/// (for example under the snapshot check hook). Info always shows as the fallback page.
pub fn visible_detail_tabs_with_probe(spec: &DeviceSpec, probe: Option<&driver::DeviceProbe>) -> Vec<DeviceDetailTab> {
    let Some(p) = probe else {
        return visible_detail_tabs(spec);
    };
    let hint = visible_detail_tabs(spec);
    let mut tabs = Vec::new();
    if p.lighting_tab() {
        tabs.push(DeviceDetailTab::Lighting);
    }
    if k64_pid_supported(spec.pid) {
        if p.audio_tab() {
            tabs.push(DeviceDetailTab::Audio);
        }
        if p.mic_tab() {
            tabs.push(DeviceDetailTab::Mic);
        }
    } else {
        // Performance and Controls are not part of the safe GET probe; use the catalog hint only
        // when the device answered at least one probe query.
        if hint.contains(&DeviceDetailTab::Performance) {
            tabs.push(DeviceDetailTab::Performance);
        }
        if hint.contains(&DeviceDetailTab::Controls) {
            tabs.push(DeviceDetailTab::Controls);
        }
    }
    tabs.push(DeviceDetailTab::Info);
    tabs
}

impl SynapsisApp {
    /// FFmpeg usable by the clip features right now: the data folder copy, the app folder,
    /// the process PATH, or the path the last check found on the saved user/machine PATH.
    pub fn ffmpeg_path(&self) -> Option<PathBuf> {
        let found = crate::clipper::find_ffmpeg_in(&self.store.dir)
            .or_else(|| self.ffmpeg_resolved.as_ref().filter(|p| p.is_file()).cloned());
        // Share one resolved binary with every clip helper that asks `clipper::find_ffmpeg()`
        // (microphone probe, capture backend probe), so an installed or PATH-added FFmpeg is
        // used at once by the buffer and recordings too.
        crate::clipper::set_resolved_ffmpeg(found.clone());
        found
    }

    pub fn new(cc: &eframe::CreationContext<'_>, data_dir: PathBuf, saved_window: Option<WindowState>) -> Self {
        let mut store = Store::new(data_dir);
        let mut data = store.load();
        let theme_design = data.settings.theme_design;
        let theme_color = data.settings.theme_color;
        let theme_light = theme::resolve_light(theme_color);
        theme::apply(&cc.egui_ctx, theme_design, theme_light);
        // `saved_window` is already clamped to the desktop by main.rs, so the startup log line
        // and the restored window geometry always agree.
        let window_geometry_known = saved_window.is_some();
        let window_state = saved_window.unwrap_or_default();
        let mut engine = DriverEngine::new();
        // Debug log switch: the log file is opened only when it is on. With it off (default)
        // no log file is created or appended by the engine, stdout/stderr, or the panic hook.
        if data.settings.debug_log {
            engine.set_log_file(store.dir.join("synapsis.log"));
        }
        let launch_note = std::env::var("SYNAPSIS_LAUNCH_NOTE").unwrap_or_else(|_| "normal launch (no --startup): window is shown on screen".into());
        if driver::platform::live_transport_supported() {
            engine.log(
                LogLevel::Info,
                format!("Synapsis v{} started. Launch: {launch_note}. Scans are read-only; selected actions send HID reports to detected devices.", APP_VERSION),
            );
        } else {
            engine.log(
                LogLevel::Warn,
                format!("Synapsis v{} started, but live HID transport is not available on this OS. Launch: {launch_note}.", APP_VERSION),
            );
        }
        engine.log(
            LogLevel::Info,
            format!(
                "Theme: {} design, {} color ({} palette).",
                theme_design.label(),
                theme_color.label(),
                if theme_light { "light" } else { "dark" }
            ),
        );
        // Keep the single HKCU Run entry current: it must pass --startup so a normal launch
        // never hides the window. Only the entry that already points at this exe is updated.
        match crate::tray::ensure_startup_flag(data.settings.start_with_windows) {
            Ok(true) => engine.log(LogLevel::Info, "Startup entry: updated the single HKCU Run value to pass --startup."),
            Ok(false) => {}
            Err(err) => engine.log(LogLevel::Warn, format!("Startup entry: could not add --startup to HKCU Run: {err}")),
        }
        if let Some(ws) = saved_window {
            engine.log(
                LogLevel::Info,
                format!("Window: restored saved size {}x{} at ({}, {}).", ws.width as i32, ws.height as i32, ws.x as i32, ws.y as i32),
            );
        } else {
            engine.log(
                LogLevel::Info,
                format!("Window: first run, default size {}x{} (size and position are saved between runs).", DEFAULT_WINDOW_WIDTH as i32, DEFAULT_WINDOW_HEIGHT as i32),
            );
        }
        if let Some(render_state) = &cc.wgpu_render_state {
            let info = render_state.adapter.get_info();
            engine.log(
                LogLevel::Info,
                format!("Renderer: wgpu {:?} on {} ({:?}).", info.backend, info.name, info.device_type),
            );
        } else {
            engine.log(LogLevel::Info, "Renderer: OpenGL (glow).");
        }
        engine.rescan_interfaces();
        engine.describe_interfaces();
        engine.refresh_processes(&data);
        let watcher = driver::platform::DeviceWatcher::start_watching(cc.egui_ctx.clone());
        if watcher.is_armed() {
            engine.log(
                LogLevel::Info,
                "Hotplug watch armed: HID device-interface notifications refresh the device list on Windows device-change events (attach and detach, no restart).",
            );
        } else {
            engine.log(
                LogLevel::Warn,
                format!(
                    "Hotplug watch is not armed ({}). The device list falls back to a periodic HID re-scan every 5 seconds.",
                    watcher.error().unwrap_or_else(|| "watcher thread did not start".into())
                ),
            );
        }
        if let Ok(snapshot) = std::env::var("SYNAPSIS_HID_SNAPSHOT") {
            if !snapshot.trim().is_empty() {
                engine.log(
                    LogLevel::Warn,
                    format!(
                        "HID snapshot check override is active: {}. HID scans read this file instead of SetupAPI (documented check hook, not live hardware).",
                        snapshot.trim()
                    ),
                );
            }
        }

        let first_device = data
            .profiles
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| data.active_profile_id.clone());

        let tray_rx = match crate::tray::spawn_tray(cc.egui_ctx.clone()) {
            Ok(rx) => {
                engine.log(LogLevel::Info, "Tray: single icon added (left click restores, menu: Open Synapsis / Check For Updates / Exit Synapsis).");
                Some(rx)
            }
            Err(err) => {
                engine.log(LogLevel::Warn, format!("Tray: icon could not start: {err}. The in-app menu bar offers Check For Updates and Exit Synapsis instead."));
                None
            }
        };
        let start_hidden_startup = std::env::var("SYNAPSIS_START_HIDDEN").ok().as_deref() == Some("1") && tray_rx.is_some();
        if start_hidden_startup {
            engine.log(LogLevel::Info, "Tray: started hidden in the tray (window not shown; use the tray icon or a second launch to open).");
        }

        // FFmpeg first-run check: when the saved check has not passed and ffmpeg is missing
        // (PATH, app folder, data folder), a blocking modal opens on the first frame. When
        // the check passes here, the passed flag is saved so the modal never asks again.
        let (ffmpeg_modal, ffmpeg_passed_now) = ffmpeg_setup::initial_check(&store.dir, &mut data);
        if ffmpeg_passed_now {
            store.dirty = true;
        }
        let ffmpeg_resolved = if ffmpeg_passed_now || data.settings.ffmpeg_check_passed {
            crate::clipper::find_ffmpeg_fresh(&store.dir)
        } else {
            None
        };

        let mut app = Self {
            data,
            store,
            engine,
            rd_live: crate::driver::rd_live::Controller::new(),
            mouse_click: crate::driver::mouse_click::Controller::new(),
            raw_input: None,
            raw_input_error: None,
            ffmpeg_modal,
            ffmpeg_resolved,
            devices: Vec::new(),
            page: Page::Dashboard,
            clipper: crate::clipper::Clipper::new(),
            clips_ui: clips::ClipsUi::default(),
            selected_device: None,
            device_detail: false,
            devices_tab: DevicesTab::Mine,
            catalog_search: String::new(),
            catalog_category: None,
            device_tab: DeviceDetailTab::Lighting,
            audio_status: None,
            power_synced_key: String::new(),
            power_confirmed: 0,
            power_pending: false,
            power_read_error: None,
            effects_selected: EffectKind::Wave,
            effects_target: String::new(),
            effects_search: String::new(),
            studio_tool: StudioTool::Select,
            studio_target: String::new(),
            studio_selected_layer: None,
            studio_brush: [255, 92, 108],
            studio_show_mask: true,
            studio_shape_start: None,
            studio_save_name: String::new(),
            studio_frames_pushed: 0,
            chroma_override: false,
            chroma_scan_note: None,
            viz_on: false,
            viz_loop: None,
            viz_target: String::new(),
            viz_frames: 0,
            viz_peak: 0.0,
            viz_bands: [0.0; 9],
            viz_next: None,
            viz_started: None,
            viz_error: None,
            bridge_registered: false,
            bridge_error: None,
            bridge_events: 0,
            bridge_status_events: 0,
            bridge_frames: 0,
            bridge_live: false,
            bridge_app_specific: false,
            bridge_colors: None,
            bridge_raw: [0; 5],
            bridge_last_seq: 0,
            bridge_last_event_at: None,
            bridge_last_push: None,
            bridge_active: false,
            bridge_armed: false,
            bridge_dirty: false,
            bridge_target: String::new(),
            bridge_restore_pending: None,
            bridge_log: Vec::new(),
            shortcut_down: Vec::new(),
            last_shortcut_poll: Instant::now() - Duration::from_secs(5),
            profiles_selected: first_device,
            profile_reason: "Active at startup (last saved active profile).".into(),
            auto_switch: None,
            profile_new_app: String::new(),
            macros_selected: None,
            macro_new_kind: 0,
            macro_new_key: "A".into(),
            macro_new_text: String::new(),
            macro_new_delay: 120,
            macro_new_x: 0,
            macro_new_y: 0,
            macro_new_button: 0,
            macro_play_started: None,
            macro_recording: false,
            macro_record_last: Instant::now(),
            macro_trigger_down: HashMap::new(),
            macro_trigger_owner: None,
            last_macro_trigger_poll: Instant::now() - Duration::from_secs(5),
            linked_name: String::new(),
            linked_exe: String::new(),
            linked_profile: String::new(),
            linked_search: String::new(),
            linked_dragging: None,
            lab_target: String::new(),
            lab_class: "00".into(),
            lab_cmd: "81".into(),
            lab_args: "00 00".into(),
            lab_tx: None,
            lab_show_hex: false,
            lab_result: "No command sent yet.".into(),
            lab_ble_payload: "00 81 00 00".into(),
            confirm_reset: false,
            toast: None,
            last_frame: Instant::now(),
            anim_time: 1.5,
            warmup_until: Instant::now() + Duration::from_secs(STARTUP_WARMUP_SECS),
            last_process_scan: Instant::now(),
            last_companion_scan: Instant::now(),
            bg_scan: bg_scan::BgScan::start(cc.egui_ctx.clone()),
            watcher,
            last_hid_fallback_scan: Instant::now(),
            profile_report: None,
            chroma_sync_report: None,
            dongle_link: DongleLinkState::NoDongle,
            dongle_pending: Vec::new(),
            dongle_probe_rx: None,
            dongle_probe_gen: 0,
            last_dongle_check: Instant::now(),
            auto_snapshots: HashMap::new(),
            auto_last_send: HashMap::new(),
            auto_due: HashMap::new(),
            onboard_status: None,
            studio_auto_sig: None,
            studio_auto_last: None,
            update_status: "Not checked yet. Synapsis checks GitHub releases quietly at startup.".into(),
            update_busy: false,
            update_rx: None,
            startup_update_started: false,
            window_state,
            window_geometry_known,
            window_dirty: false,
            window_last_save: Instant::now(),
            tray_rx,
            allow_exit: false,
            start_hidden_startup,
            wake_ctx: cc.egui_ctx.clone(),
            theme_applied_design: theme_design,
            theme_applied_color: theme_color,
            theme_light,
            window_focused: false,
            hidden_in_tray: start_hidden_startup,
            startup_trim_after_warmup: start_hidden_startup,
            razer_apps: Vec::new(),
            razer_warning_dismissed_for: Vec::new(),
            chroma_apps: Vec::new(),
        };
        app.profiles_selected = app.data.active_profile_id.clone();
        app.linked_profile = app.data.active_profile_id.clone();
        app.macros_selected = app.data.macros.first().map(|m| m.id.clone());
        app.rebuild_devices();
        app.studio_selected_layer = app.data.studio.layers.first().map(|l| l.id.clone());
        app.scan_companion_apps(false);
        // Page order on open: explicit --page first, else the last page saved by navigate().
        let requested = std::env::var("SYNAPSIS_START_PAGE")
            .ok()
            .and_then(|p| Page::from_key(&p))
            .or_else(|| Page::from_key(&app.data.settings.last_page));
        if let Some(p) = requested {
            app.navigate(p);
            app.engine.log(LogLevel::Info, format!("UI: opened page '{}'.", p.key()));
        }
        app
    }

    // -----------------------------------------------------------------------
    // Toasts, logging, persistence helpers
    // -----------------------------------------------------------------------

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast { kind, text: text.into(), at: Instant::now() });
    }

    /// Round 16: small "clip saved" notice (toast) plus a log line. The notice
    /// follows the "Show the small clip saved notice" setting; errors always show.
    pub fn notify_clip_saved(&mut self, text: &str) {
        self.engine.log(LogLevel::Info, format!("Clipping: {text}"));
        if self.data.settings.clips.show_notice {
            self.ok(format!("CLIP SAVED · {text}"));
        }
    }

    pub fn ok(&mut self, text: impl Into<String>) {
        // In-app success and debug notices are off by default (Settings > Notifications).
        if !self.data.settings.in_app_notices {
            return;
        }
        self.toast(ToastKind::Success, text);
    }

    pub fn info(&mut self, text: impl Into<String>) {
        if !self.data.settings.in_app_notices {
            return;
        }
        self.toast(ToastKind::Info, text);
    }

    pub fn err(&mut self, text: impl Into<String>) {
        self.toast(ToastKind::Error, text);
    }

    pub fn dirty(&mut self) {
        self.store.dirty = true;
    }

    /// Apply a Theme Design or Theme Color choice at once and save it.
    pub fn set_theme_choice(&mut self, ctx: &egui::Context, design: Option<ThemeDesign>, color: Option<ThemeColor>) {
        let mut new_design = self.data.settings.theme_design;
        let mut new_color = self.data.settings.theme_color;
        if let Some(d) = design {
            new_design = d;
        }
        if let Some(c) = color {
            new_color = c;
        }
        if new_design == self.theme_applied_design && new_color == self.theme_applied_color {
            return;
        }
        self.data.settings.theme_design = new_design;
        self.data.settings.theme_color = new_color;
        self.theme_light = theme::resolve_light(new_color);
        theme::apply(ctx, new_design, self.theme_light);
        self.theme_applied_design = new_design;
        self.theme_applied_color = new_color;
        self.dirty();
        let note = if new_color == ThemeColor::System {
            format!("System follows the Windows app theme (now {})", if self.theme_light { "light" } else { "dark" })
        } else {
            format!("{} palette", if self.theme_light { "light" } else { "dark" })
        };
        self.engine.log(
            LogLevel::Info,
            format!("Theme: {} design, {} color selected ({}).", new_design.label(), new_color.label(), note),
        );
        self.ok(format!("Theme: {} design, {} color.", new_design.label(), new_color.label()));
        ctx.request_repaint();
    }

    /// Pick up theme changes that came from a reset or a backup import.
    fn sync_theme_from_data(&mut self, ctx: &egui::Context) {
        let design = self.data.settings.theme_design;
        let color = self.data.settings.theme_color;
        if design == self.theme_applied_design && color == self.theme_applied_color {
            return;
        }
        self.theme_applied_design = design;
        self.theme_applied_color = color;
        self.theme_light = theme::resolve_light(color);
        theme::apply(ctx, design, self.theme_light);
        self.engine.log(
            LogLevel::Info,
            format!(
                "Theme: restored from saved data: {} design, {} color ({} palette).",
                design.label(),
                color.label(),
                if self.theme_light { "light" } else { "dark" }
            ),
        );
    }

    /// Re-read the Windows app theme when System color is active: on a Windows setting-change
    /// broadcast (even while focused) and when the window regains focus as a fallback.
    fn refresh_system_theme(&mut self, ctx: &egui::Context, focused: bool, system_changed: bool) {
        let gained = focused && !self.window_focused;
        self.window_focused = focused;
        if (gained || system_changed) && self.theme_applied_color == ThemeColor::System {
            let light = theme::system_prefers_light();
            if light != self.theme_light {
                self.theme_light = light;
                theme::apply(ctx, self.theme_applied_design, light);
                self.engine.log(
                    LogLevel::Info,
                    format!("Theme: System color followed the Windows app theme (now {}).", if light { "light" } else { "dark" }),
                );
            }
        }
    }

    /// Release unused working-set pages when the window hides to the tray. The process keeps
    /// running and all state and HID paths stay ready; pages are loaded again on demand.
    fn trim_working_set(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
            let ok = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) != 0 };
            self.engine.log(
                LogLevel::Info,
                format!("Idle: trimmed the working set after hiding to the tray ({}).", if ok { "done" } else { "not available" }),
            );
        }
    }

    /// Short device name for connection notices: "Razer Kraken V4" -> "Kraken V4".
    pub fn short_device_name(name: &str) -> String {
        name.strip_prefix("Razer ").unwrap_or(name).to_string()
    }

    /// Show a short connection notice when the user's notification setting allows this link.
    fn device_connection_notice(&mut self, name: &str, wireless: bool, connected: bool) {
        let notify = self.data.settings.connection_notifications;
        let allowed = if wireless { notify.allows_wireless() } else { notify.allows_wired() };
        if !allowed {
            return;
        }
        let short = Self::short_device_name(name);
        let text = format!("{} {}", short, if connected { "connected" } else { "disconnected" });
        self.engine.log(
            LogLevel::Info,
            format!("Connection notice: {} ({} link, setting {}).", text, if wireless { "wireless" } else { "wired" }, notify.label()),
        );
        if connected {
            self.ok(text);
        } else {
            self.info(text);
        }
    }

    fn is_wireless_key(key: &str) -> bool {
        let pid = key.strip_prefix("det-").and_then(|h| u16::from_str_radix(h, 16).ok());
        pid == Some(0x056C) || pid.map(|p| driver::protocol::k64_wireless_flag(p) == driver::protocol::K64_WIRELESS_FLAG).unwrap_or(false)
    }

    pub fn chroma_takeover(&self) -> Option<&crate::driver::platform::ChromaSdkApp> {
        self.chroma_apps.first()
    }

    pub fn chroma_takeover_reason(&self) -> Option<String> {
        if self.chroma_override {
            return None;
        }
        self.chroma_takeover().map(|app| {
            format!(
                "Lighting is controlled by {} through the Razer Chroma SDK. Synapsis lighting controls are paused while it runs.",
                app.name
            )
        })
    }

    fn razer_warning_signature(&self) -> Vec<(String, u32)> {
        self.razer_apps.iter().map(|a| (a.name.clone(), a.pid)).collect()
    }

    pub fn razer_warning_visible(&self) -> bool {
        !self.razer_apps.is_empty() && self.razer_warning_signature() != self.razer_warning_dismissed_for
    }

    /// Rescan Razer and Chroma SDK apps right now (Chroma Apps page button).
    pub fn scan_companion_apps_pub(&mut self) {
        self.scan_companion_apps(true);
        let chroma_n = self.chroma_apps.len();
        let names: Vec<String> = self.chroma_apps.iter().map(|a| format!("{} (pid {})", a.name, a.pid)).collect();
        let msg = if chroma_n == 0 {
            "Chroma Apps scan complete: no running app controls lighting through the Chroma SDK.".to_string()
        } else {
            format!("Chroma Apps scan complete: {} controlling lighting — {}.", if chroma_n == 1 { "1 app" } else { "apps" }, names.join(", "))
        };
        self.chroma_scan_note = Some(msg.clone());
        self.engine.log(LogLevel::Info, format!("Manual scan: {msg}"));
        self.info(msg);
    }

    /// Read-only scan for Razer apps that may interfere and for Chroma SDK apps that control
    /// lighting now. Nothing is closed and no Razer setting is changed here.
    fn scan_companion_apps(&mut self, log_initial: bool) {
        let razer = crate::driver::platform::detect_razer_apps();
        let chroma = crate::driver::platform::detect_chroma_sdk_apps();
        self.apply_companion_apps(razer, chroma, log_initial);
    }

    /// Apply one companion-app scan result (direct scan at startup, manual scan,
    /// or the background worker's result). Nothing is detected here.
    fn apply_companion_apps(
        &mut self,
        razer: Vec<crate::driver::platform::RazerAppProcess>,
        chroma: Vec<crate::driver::platform::ChromaSdkApp>,
        log_initial: bool,
    ) {
        let old_razer = std::mem::replace(&mut self.razer_apps, razer);
        if self.razer_apps.is_empty() {
            self.razer_warning_dismissed_for.clear();
        } else if self.razer_apps != old_razer {
            let names: Vec<String> = self.razer_apps.iter().map(|a| format!("{} ({})", a.label, a.name)).collect();
            self.engine.log(
                LogLevel::Info,
                format!("Razer apps detected (read-only, nothing closed): {}.", names.join(", ")),
            );
        } else if log_initial && !self.razer_apps.is_empty() {
            let names: Vec<String> = self.razer_apps.iter().map(|a| format!("{} ({})", a.label, a.name)).collect();
            self.engine.log(LogLevel::Info, format!("Razer apps detected (read-only, nothing closed): {}.", names.join(", ")));
        }

        if chroma != self.chroma_apps {
            let had = !self.chroma_apps.is_empty();
            if !chroma.is_empty() {
                let names: Vec<String> = chroma.iter().map(|a| format!("{} (pid {})", a.name, a.pid)).collect();
                self.engine.log(
                    LogLevel::Info,
                    format!("Chroma SDK app controlling lighting: {}. Synapsis lighting controls are paused until it stops.", names.join(", ")),
                );
                if !had && self.engine.kraken_stream_active() {
                    self.engine.stop_kraken_stream("a Chroma SDK app took control of the lighting");
                }
            } else {
                self.engine.log(
                    LogLevel::Info,
                    "Chroma SDK controller stopped; Synapsis lighting controls are enabled again.",
                );
            }
            self.chroma_apps = chroma;
        } else if log_initial && !self.chroma_apps.is_empty() {
            let names: Vec<String> = self.chroma_apps.iter().map(|a| format!("{} (pid {})", a.name, a.pid)).collect();
            self.engine.log(
                LogLevel::Info,
                format!("Chroma SDK app controlling lighting: {}. Synapsis lighting controls are paused until it stops.", names.join(", ")),
            );
        }
        let n = self.chroma_apps.len();
        self.chroma_scan_note = Some(if n == 0 {
            "Last scan: no running app controls lighting through the Chroma SDK.".to_string()
        } else {
            let names: Vec<String> = self.chroma_apps.iter().map(|a| format!("{} (pid {})", a.name, a.pid)).collect();
            format!("Last scan: {} controlling lighting — {}.", if n == 1 { "1 app" } else { "apps" }, names.join(", "))
        });
    }

    /// Apply finished background scans on the UI thread with the same calls the
    /// direct scan used: process/fullscreen detection, companion apps, then the
    /// automatic profile switch. The scan itself never runs here.
    fn poll_bg_scan(&mut self) {
        for event in self.bg_scan.poll() {
            match event {
                bg_scan::ScanEvent::Result(Ok(scan)) => {
                    self.engine.apply_detection(scan.names, scan.fullscreen, &self.data);
                    if scan.companion {
                        self.apply_companion_apps(scan.razer, scan.chroma, false);
                    }
                    self.handle_auto_switch();
                }
                bg_scan::ScanEvent::Result(Err(msg)) => {
                    self.engine.log(LogLevel::Warn, format!("Process scan failed: {msg}"));
                    self.handle_auto_switch();
                }
                bg_scan::ScanEvent::Warning(msg) => {
                    self.engine.log(LogLevel::Warn, format!("Background scan: {msg}"));
                }
            }
        }
    }

    /// Replace all app data (reset or backup import) and reset every runtime-only field that
    /// refers to the old data set, so no stale profile reason, auto-switch rule, input draft
    /// or report survives the replacement. Saves the new data immediately.
    pub fn replace_data(&mut self, mut new_data: AppData, reason: &str) {
        new_data.sanitize();
        self.data = new_data;
        self.store.dirty = true;
        let _ = self.store.save_now(&self.data);
        self.auto_switch = None;
        self.profile_reason = reason.to_string();
        self.profiles_selected = self.data.active_profile_id.clone();
        self.linked_profile = self.data.active_profile_id.clone();
        self.macros_selected = self.data.macros.first().map(|m| m.id.clone());
        self.studio_selected_layer = self.data.studio.layers.first().map(|l| l.id.clone());
        self.macro_play_started = None;
        self.macro_recording = false;
        self.macro_trigger_down.clear();
        self.macro_trigger_owner = None;
        self.profile_new_app.clear();
        self.chroma_scan_note = None;
        self.profile_report = None;
        self.chroma_sync_report = None;
        self.audio_status = None;
        self.engine.stop_kraken_stream("app data was replaced");
        self.confirm_reset = false;
        self.rebuild_devices();
    }

    pub fn navigate(&mut self, page: Page) {
        if page != Page::Macros {
            self.macro_recording = false;
        }
        if page != Page::Devices {
            // Leaving Devices forgets the POWER tab sync so the next visit reads GET 0x2C again.
            self.power_synced_key.clear();
            self.power_pending = false;
            self.power_read_error = None;
        }
        if page != self.page {
            self.page = page;
            if self.data.settings.last_page != page.key() {
                self.data.settings.last_page = page.key().to_string();
                self.dirty();
            }
        }
        // Animated Kraken frames stream only while the lighting pages are open.
        if !matches!(page, Page::Devices | Page::Effects) {
            self.engine.stop_kraken_stream("left the lighting page");
        }
        if page != Page::Visualizer && self.viz_on {
            self.stop_visualizer("left the visualizer page");
        }
    }

    /// Stop the Chroma Visualizer and log how many real frames it pushed.
    pub fn stop_visualizer(&mut self, reason: &str) {
        if !self.viz_on && self.viz_loop.is_none() {
            return;
        }
        self.viz_on = false;
        self.viz_loop = None;
        let frames = self.viz_frames;
        self.engine.log(
            LogLevel::Info,
            format!("Chroma Visualizer stopped ({reason}): {frames} audio-reactive frames pushed to the headset."),
        );
    }

    // -----------------------------------------------------------------------
    // Device registry
    // -----------------------------------------------------------------------

    pub fn device(&self, key: &str) -> Option<&RuntimeDevice> {
        self.devices.iter().find(|d| d.key == key)
    }

    /// Devices for lists and counts: one entry per settings key. The wired Kraken V4 link
    /// (0x056B) comes before its wireless dongle (0x056C), so the wire is the active link while
    /// it is plugged in; when the wire is removed the dongle carries the same key and settings.
    pub fn listed_devices(&self) -> Vec<RuntimeDevice> {
        let mut seen = HashSet::new();
        self.devices.iter().filter(|d| seen.insert(d.key.clone())).cloned().collect()
    }

    /// The Kraken V4 wireless dongle runtime entry (0x056C) when it is detected.
    pub fn kraken_v4_dongle(&self) -> Option<&RuntimeDevice> {
        self.devices.iter().find(|d| d.spec.pid == 0x056C && d.origin == DeviceOrigin::Detected)
    }

    pub fn device_mut(&mut self, key: &str) -> Option<&mut RuntimeDevice> {
        self.devices.iter_mut().find(|d| d.key == key)
    }

    pub fn selected_runtime(&self) -> Option<&RuntimeDevice> {
        self.selected_device.as_deref().and_then(|k| self.device(k))
    }

    pub fn interface_for(&self, key: &str) -> Option<HidInterface> {
        let dev = self.device(key)?;
        let path = dev.interface_path()?;
        self.engine.interfaces.iter().find(|i| i.device_path == path).cloned()
    }

    /// Plain-words reason a write action is unavailable on this OS or blocked by a guard, or
    /// None when live writes are armed and no guard blocks this device right now.
    fn live_write_disable_reason(&self, key: &str, spec: &DeviceSpec) -> Option<String> {
        if self.interface_for(key).is_none() {
            return Some("No live HID interface is selected for this device; nothing can be sent.".into());
        }
        if self.engine.safety.mode() != driver::EngineMode::LiveArmed {
            return Some("Live HID writes are not available on this OS.".into());
        }
        if let Some(reason) = self.engine.block_reason(Some(spec), &self.data) {
            return Some(reason.label());
        }
        None
    }

    /// Reason the lighting Push action is disabled for this device and state, or None when it
    /// sends real reports.
    pub fn lighting_push_disable_reason(&self, key: &str, spec: &DeviceSpec, effect: &EffectSpec, enabled: bool) -> Option<String> {
        if let Some(reason) = self.chroma_takeover_reason() {
            return Some(reason);
        }
        if let Some(reason) = lighting_push_capability_reason(spec, effect, enabled) {
            return Some(reason);
        }
        self.live_write_disable_reason(key, spec)
    }

    /// Reason the Chroma Studio frame push is disabled for this device, or None when it can send.
    pub fn studio_push_disable_reason(&self, key: &str, spec: &DeviceSpec) -> Option<String> {
        if let Some(reason) = self.chroma_takeover_reason() {
            return Some(reason);
        }
        if !spec.capabilities.lighting {
            return Some(format!("{} has no Chroma lighting capability in the catalog.", spec.name));
        }
        if is_keyboard_or_mouse(spec) && !k64_pid_supported(spec.pid) {
            return Some(format!(
                "Per-key custom frames are not sent to {} in this build: the preview grid is not the model's real key map.",
                spec.name
            ));
        }
        self.live_write_disable_reason(key, spec)
    }

    /// Reason the performance Push action is disabled for this device, or None when it sends
    /// at least one DPI, polling or power report.
    pub fn performance_push_disable_reason(&self, key: &str, spec: &DeviceSpec) -> Option<String> {
        if k64_pid_supported(spec.pid) {
            return Some("Kraken V4 has no published DPI, polling or power command in this build.".into());
        }
        if let Some(reason) = performance_capability_reason(spec) {
            return Some(reason);
        }
        self.live_write_disable_reason(key, spec)
    }

    /// Lighting-capable devices, one entry per device key. The wired 0x056B entry and the
    /// 0x056C dongle entry share one key, so the merged headset is listed once.
    pub fn lighting_devices(&self) -> Vec<RuntimeDevice> {
        self.listed_devices()
            .into_iter()
            .filter(|d| d.spec.capabilities.lighting)
            .collect()
    }

    pub fn rebuild_devices(&mut self) {
        let present: Vec<String> = self
            .engine
            .interfaces
            .iter()
            .filter(|i| driver::brands::is_supported_vendor(i.vendor_id))
            .map(|i| i.device_path.clone())
            .collect();
        self.engine.k64_prune_session(&present);
        let mut out: Vec<RuntimeDevice> = Vec::new();
        let mut detected_pids: HashSet<u16> = HashSet::new();

        // Detected Razer HID interfaces (read-only enumeration results).
        let mut pids: Vec<u16> = self
            .engine
            .interfaces
            .iter()
            .filter(|i| i.vendor_id == 0x1532 && i.product_id != 0)
            .map(|i| i.product_id)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        for pid in pids {
            let matching: Vec<HidInterface> = self
                .engine
                .interfaces
                .iter()
                .filter(|i| i.vendor_id == 0x1532 && i.product_id == pid)
                .cloned()
                .collect();
            let paths: Vec<String> = matching.iter().map(|i| i.device_path.clone()).collect();
            let key = canonical_device_key(pid);
            // Keep a manual HID collection choice while that collection is still present (hotplug
            // refreshes rebuild every device). Otherwise pick the best default: Kraken 64-byte
            // vendor collection first, then a collection with 90-byte feature reports, then any
            // feature collection.
            let prior_path = self
                .devices
                .iter()
                .find(|d| d.key == key && d.spec.pid == pid)
                .and_then(|d| d.interface_path())
                .map(|p| p.to_string());
            let prior_index = prior_path.as_ref().and_then(|path| paths.iter().position(|p| p == path));
            let mut selected_interface = prior_index.unwrap_or(0);
            if prior_index.is_none() {
                let mut best_score = 0u8;
                for (idx, iface) in matching.iter().enumerate() {
                    let score = if iface.usage_page == crate::driver::protocol::K64_VENDOR_USAGE_PAGE && iface.usage == crate::driver::protocol::K64_VENDOR_USAGE {
                        3
                    } else if iface.feature_report_len >= 90 {
                        2
                    } else if iface.feature_report_len > 0 {
                        1
                    } else {
                        0
                    };
                    if score > best_score {
                        best_score = score;
                        selected_interface = idx;
                    }
                }
            }
            let first = matching.first();
            let mut spec = match catalog::spec_for_pid(pid) {
                Some(s) => s,
                None => {
                    let mut s = catalog::generic_spec(pid, DeviceCategory::Other);
                    if let Some(iface) = first {
                        let name = iface.product.trim();
                        if name.to_ascii_lowercase().starts_with("razer") {
                            s.name = name.to_string();
                        }
                    }
                    s.catalog_source = "Unknown Razer HID - generic controls".into();
                    s
                }
            };
            if spec.category == DeviceCategory::Other {
                if let Some(iface) = first {
                    let n = iface.product.to_ascii_lowercase();
                    if n.contains("keyboard") {
                        spec.category = DeviceCategory::Keyboard;
                    } else if n.contains("mouse") {
                        spec.category = DeviceCategory::Mouse;
                    } else if n.contains("headset") || n.contains("kraken") || n.contains("blackshark")
                        || n.contains("thresher") || n.contains("barracuda") || n.contains("nari")
                        || n.contains("headphone")
                    {
                        spec.category = DeviceCategory::Headset;
                        spec.capabilities.audio = true;
                    } else if n.contains("seiren") || n.contains("microphone") || n.contains("mic ") {
                        spec.category = DeviceCategory::Microphone;
                        spec.capabilities.audio = true;
                        spec.capabilities.microphone = true;
                    } else if n.contains("nommo") || n.contains("leviathan") || n.contains("speaker") {
                        spec.category = DeviceCategory::Speaker;
                        spec.capabilities.audio = true;
                    }
                }
            }
            let probe = if std::env::var_os("SYNAPSIS_HID_SNAPSHOT").is_none() && driver::platform::live_transport_supported() {
                matching
                    .get(selected_interface)
                    .map(|iface| driver::probe_device_readonly(iface, &spec, ((pid as u8) & 0x0F) << 1))
            } else {
                None
            };
            if let Some(p) = &probe {
                self.engine.log(
                    LogLevel::Info,
                    format!("Device probe: {}", p.summary()),
                );
            }
            detected_pids.insert(pid);
            out.push(RuntimeDevice {
                key,
                spec,
                origin: DeviceOrigin::Detected,
                interfaces: paths,
                selected_interface,
                firmware: None,
                serial: None,
                device_mode: None,
                battery: None,
                probe,
                brand_data: None,
            });
        }

        // Non-Razer brands: Logitech HID++ 2.0 and RedDragon standard USB HID. Real names and
        // capabilities come from the brand backend; unsupported controls are never listed.
        let snapshot = std::env::var_os("SYNAPSIS_HID_SNAPSHOT").is_some();
        let active_probe = !snapshot && driver::platform::live_transport_supported();
        let brand_results = driver::brands::scan_brand_devices(&self.engine.interfaces, active_probe);
        for r in brand_results {
            let brand = r.spec.brand;
            let protocol = r.data.protocol.clone();
            let name = r.spec.name.clone();
            let category = r.spec.category;
            self.engine.log(
                LogLevel::Info,
                format!("Device found: {name} ({} · {protocol} · {category:?}) · key {}.", brand.label(), r.key),
            );
            out.push(RuntimeDevice {
                key: r.key,
                spec: r.spec,
                origin: DeviceOrigin::Detected,
                interfaces: r.interfaces,
                selected_interface: r.selected_interface,
                firmware: None,
                serial: None,
                device_mode: None,
                battery: r.battery,
                probe: None,
                brand_data: Some(r.data),
            });
        }

        // Refresh detection metadata for devices that persist across a rescan.
        for dev in &mut out {
            if let Some(old) = self.devices.iter().find(|d| d.key == dev.key && d.spec.pid == dev.spec.pid) {
                dev.firmware = old.firmware;
                dev.serial = old.serial.clone();
                dev.device_mode = old.device_mode;
                dev.battery = old.battery;
                if dev.probe.is_none() {
                    dev.probe = old.probe.clone();
                }
            }
        }
        self.devices = out;

        // Ensure every device has settings and controls in the active profile.
        let mut updates: Vec<(String, DeviceSpec)> = Vec::new();
        for d in &self.devices {
            updates.push((d.key.clone(), d.spec.clone()));
        }
        for (key, spec) in updates {
            self.data.settings_for_device(&key, &spec);
        }
        // Start Logitech controls at the values the device really reported. These are saved
        // before the auto-apply snapshot exists, so they never cause a write on startup.
        let brand_defaults: Vec<(String, DeviceSpec)> = self
            .devices
            .iter()
            .filter(|d| d.spec.brand == Brand::Logitech || d.spec.brand == Brand::RedDragon)
            .map(|d| (d.key.clone(), d.spec.clone()))
            .collect();
        for (key, spec) in brand_defaults {
            let brand_data = self.device(&key).and_then(|d| d.brand_data.clone());
            if let Some(rd) = brand_data.as_ref().and_then(|b| b.reddragon.clone()) {
                if rd.evision {
                    let slot = self.data.settings_for_device(&key, &spec);
                    if slot.reddragon.keys.is_empty() || slot.reddragon.keys_table.is_empty() || slot.reddragon.base_keys.is_empty() {
                        let base = rd.keys_table.clone();
                        slot.reddragon = RedDragonSettings {
                            mode: rd.mode,
                            brightness: rd.brightness,
                            speed: rd.speed,
                            direction: rd.direction,
                            multicolor: rd.multicolor,
                            color: rd.color,
                            keys: rd.keys.clone(),
                            keys_table: rd.keys_table.clone(),
                            base_keys: base,
                            ..RedDragonSettings::default()
                        };
                    }
                }
            }
            let Some(ld) = brand_data.as_ref().and_then(|b| b.logitech.clone()) else { continue };
            let slot = self.data.settings_for_device(&key, &spec);
            if ld.onboard_usable {
                slot.performance.onboard_profiles = spec.capabilities.onboard_profiles.max(1);
                // Only seed brand controls from the device when this profile has none yet. Saved
                // values stay untouched so profile switches and rescans do not overwrite them.
                let brand_empty = slot.logitech.buttons.is_empty() || slot.logitech.zones.is_empty();
                if brand_empty {
                if ld.onboard_mode == 1 || ld.onboard_mode == 2 {
                    slot.onboard_mode = ld.onboard_mode == 1;
                }
                let prof = ld
                    .onboard_data
                    .iter()
                    .find(|p| p.number == ld.current_profile.max(1) && p.valid_crc)
                    .or_else(|| ld.onboard_data.iter().find(|p| p.valid_crc));
                if let Some(prof) = prof {
                    slot.onboard_profile = prof.number;
                    let stages: Vec<u32> = prof.dpi_slots.iter().copied().filter(|d| *d > 0).collect();
                    if !stages.is_empty() {
                        let before_default = prof.dpi_slots.iter().take(prof.default_dpi_index).filter(|d| **d > 0).count();
                        let before_shift = prof.dpi_slots.iter().take(prof.shift_dpi_index).filter(|d| **d > 0).count();
                        slot.performance.dpi_stages = stages.clone();
                        slot.performance.active_dpi_stage = before_default.min(stages.len() - 1);
                        slot.logitech.dpi_shift_stage = before_shift.min(stages.len() - 1);
                    }
                    if prof.report_rate_hz > 0 && (spec.capabilities.polling_rates.is_empty() || spec.capabilities.polling_rates.contains(&prof.report_rate_hz)) {
                        slot.performance.polling_rate = prof.report_rate_hz;
                    }
                    let n = ld.button_count.max(11).min(11) as usize;
                    if slot.logitech.buttons.is_empty() {
                        slot.logitech.buttons = prof.buttons.iter().take(n).copied().collect();
                    }
                    if slot.logitech.shifted_buttons.is_empty() && ld.has_gshift {
                        slot.logitech.shifted_buttons = prof.shifted_buttons.iter().take(n).copied().collect();
                    }
                    if slot.logitech.zones.is_empty() && !ld.lighting_zones.is_empty() {
                        let mut zones: Vec<MouseZoneLighting> = Vec::new();
                        for (zi, z) in ld.lighting_zones.iter().enumerate() {
                            let fallback_block = if z.location == 2 || zi == 1 { prof.led_blocks.first() } else { prof.led_blocks.get(1) };
                            let fallback = fallback_block.map(|b| crate::driver::brands::parse_led_block(b)).unwrap_or_default();
                            zones.push(z.current.clone().unwrap_or(fallback));
                        }
                        slot.logitech.zones = zones;
                    }
                }
                } else if slot.onboard_profile > slot.performance.onboard_profiles {
                    slot.onboard_profile = 1;
                }
            } else {
                if spec.capabilities.dpi {
                    if let Some(dpi) = ld.dpi {
                        if slot.performance.dpi_stages.is_empty() {
                            slot.performance.dpi_stages.push(dpi);
                            slot.performance.active_dpi_stage = 0;
                        } else {
                            let idx = slot.performance.active_dpi_stage.min(slot.performance.dpi_stages.len() - 1);
                            slot.performance.dpi_stages[idx] = dpi;
                        }
                    }
                }
                if let Some(hz) = ld.polling_hz {
                    if spec.capabilities.polling_rates.contains(&hz) {
                        slot.performance.polling_rate = hz;
                    }
                }
                slot.performance.onboard_profiles = spec.capabilities.onboard_profiles.max(1);
            }
        }

        // Repair selections.
        let keys: Vec<String> = self.devices.iter().map(|d| d.key.clone()).collect();
        if self.selected_device.as_ref().map(|k| !keys.contains(k)).unwrap_or(true) {
            self.selected_device = keys.first().cloned();
            self.device_detail = false;
        }
        let first_light = self
            .devices
            .iter()
            .find(|d| d.spec.capabilities.lighting)
            .map(|d| d.key.clone())
            .or_else(|| keys.first().cloned())
            .unwrap_or_default();
        for slot in [&mut self.effects_target, &mut self.studio_target, &mut self.lab_target] {
            if slot.is_empty() || !keys.contains(slot) {
                *slot = first_light.clone();
            }
        }
        if self.linked_profile.is_empty() || !self.data.profiles.iter().any(|p| p.id == self.linked_profile) {
            self.linked_profile = self.data.active_profile_id.clone();
        }
        if let Some((key, _, _)) = &self.audio_status {
            if !keys.contains(key) {
                self.audio_status = None;
            }
        }
        // Start the auto-apply snapshot from the saved profile. Nothing is sent on startup or
        // hotplug: only a later settings change creates a difference and a write.
        self.auto_snapshots.clear();
        self.auto_due.clear();
        for d in self.listed_devices() {
            let s = self.data.settings_for_device_ref(&d.key, &d.spec);
            self.auto_snapshots.insert(d.key.clone(), s);
        }
        self.start_dongle_link_probe();
    }

    /// Start a GitHub release update check in the background. Quiet startup checks show
    /// errors only in Settings and the log; manual checks also show an error toast.
    pub fn start_update_check(&mut self, manual: bool) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_status = "Checking GitHub releases for fyzenon/synapsis...".into();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.engine.log(LogLevel::Info, "Update check started.");
        let wake = self.wake_ctx.clone();
        std::thread::spawn(move || {
            let result = crate::updater::perform_update();
            let restart = result.as_ref().map(|(_, r)| *r).unwrap_or(false);
            let _ = tx.send(crate::updater::UpdateMsg { manual, result, restart });
            // Wake the UI at once so the result shows without a polling timer.
            wake.request_repaint();
        });
    }

    fn poll_update_check(&mut self, ctx: &egui::Context) {
        let mut done: Vec<crate::updater::UpdateMsg> = Vec::new();
        if let Some(rx) = &self.update_rx {
            while let Ok(msg) = rx.try_recv() {
                done.push(msg);
            }
        }
        for msg in done {
            self.update_busy = false;
            self.update_rx = None;
            match msg.result {
                Ok((text, _restart)) => {
                    self.update_status = text.clone();
                    self.engine.log(LogLevel::Info, format!("Updater: {text}"));
                    if msg.restart {
                        self.engine.log(LogLevel::Info, "Updater: closing Synapsis so the helper can replace the exe and restart it.");
                        self.allow_exit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Err(err) => {
                    self.update_status = format!("Update check failed: {err}");
                    self.engine.log(LogLevel::Warn, format!("Updater: {err}"));
                    if msg.manual {
                        self.err(format!("Update check failed: {err}"));
                    }
                }
            }
        }
    }

    /// Forget the auto-apply differences for one device after a programmatic apply or read, so
    /// no automatic write is sent for values that were just loaded from the profile or device.
    pub fn reset_auto_snapshot(&mut self, key: &str) {
        if let Some(d) = self.listed_devices().into_iter().find(|d| d.key == key) {
            let s = self.data.settings_for_device_ref(key, &d.spec);
            self.auto_snapshots.insert(key.to_string(), s);
            self.auto_due.remove(key);
        }
    }

    /// Keep the cached Logitech / RedDragon device state in step with accepted writes for the
    /// Info, profile and lighting cards. Shared by auto-apply and profile loading.
    fn update_brand_cache_after_apply(&mut self, key: &str, spec: &DeviceSpec, new: &DeviceSettings) {
        let Some(d) = self.device_mut(key) else { return };
        let Some(bd) = d.brand_data.as_mut() else { return };
        match spec.brand {
            Brand::Logitech => {
                if let Some(l) = bd.logitech.as_mut() {
                    l.current_profile = new.onboard_profile.clamp(1, l.onboard_profiles.max(1));
                    l.onboard_mode = if new.onboard_mode { 1 } else { 2 };
                    let mut slots = new.performance.dpi_stages.clone();
                    slots.resize(5, 0);
                    let blocks: Vec<(usize, [u8; 11])> = new
                        .logitech
                        .zones
                        .iter()
                        .enumerate()
                        .map(|(zi, z)| {
                            let loc = l.lighting_zones.iter().find(|lz| lz.index as usize == zi).map(|lz| lz.location).unwrap_or(0);
                            (if loc == 2 || zi == 1 { 0 } else { 1 }, crate::driver::brands::encode_led_block(z))
                        })
                        .collect();
                    for p in l.onboard_data.iter_mut() {
                        if new.onboard_mode && p.number == new.onboard_profile {
                            p.dpi_slots = slots.clone();
                            p.default_dpi_index = new.performance.active_dpi_stage.min(4);
                            p.shift_dpi_index = new.logitech.dpi_shift_stage.min(4);
                            p.report_rate_hz = new.performance.polling_rate;
                            if !new.logitech.buttons.is_empty() {
                                p.buttons = new.logitech.buttons.iter().take(11).copied().collect();
                            }
                            if !new.logitech.shifted_buttons.is_empty() {
                                p.shifted_buttons = new.logitech.shifted_buttons.iter().take(11).copied().collect();
                            }
                            if p.led_blocks.len() < 2 {
                                p.led_blocks.resize(2, [0u8; 11]);
                            }
                            for (bi, block) in &blocks {
                                if let Some(b) = p.led_blocks.get_mut(*bi) {
                                    *b = *block;
                                }
                            }
                        }
                    }
                    for (zi, z) in new.logitech.zones.iter().enumerate() {
                        if let Some(lz) = l.lighting_zones.get_mut(zi) {
                            lz.current = Some(z.clone());
                        }
                    }
                }
            }
            Brand::RedDragon => {
                if let Some(r) = bd.reddragon.as_mut() {
                    r.mode = new.reddragon.mode;
                    r.brightness = new.reddragon.brightness;
                    r.speed = new.reddragon.speed;
                    r.direction = new.reddragon.direction;
                    r.multicolor = new.reddragon.multicolor;
                    r.color = new.reddragon.color;
                    if new.reddragon.keys.len() == crate::driver::brands::EVISION_LED_COUNT {
                        r.keys = new.reddragon.keys.clone();
                    }
                    if new.reddragon.keys_table.len() == crate::driver::brands::EVISION_LED_COUNT {
                        r.keys_table = new.reddragon.keys_table.clone();
                    }
                }
            }
            _ => {}
        }
    }

    /// Coalesced auto-apply. Changed settings are sent at most once per 140 ms per device; the
    /// final value always arrives because a pending trailing write is scheduled at the end of
    /// the interval. Each changed field uses its own single-setting write.
    fn poll_auto_apply(&mut self, now: Instant) {
        const AUTO_INTERVAL_MS: u64 = 140;
        for dev in self.listed_devices() {
            let key = dev.key.clone();
            let spec = dev.spec.clone();
            // Compare against the saved profile settings without cloning them every frame;
            // snapshots and settings are cloned only when a change is actually pending.
            let same = match self.auto_snapshots.get(&key) {
                None => {
                    let s = self.data.active_profile().device_settings.get(&key).cloned().unwrap_or_default();
                    self.auto_snapshots.insert(key.clone(), s);
                    continue;
                }
                Some(old) => match self.data.active_profile().device_settings.get(&key) {
                    Some(new) => old == new,
                    None => false,
                },
            };
            if same {
                self.auto_due.remove(&key);
                continue;
            }
            let old = self.auto_snapshots.get(&key).cloned().unwrap_or_default();
            let new = self.data.settings_for_device_ref(&key, &spec);
            if old == new {
                self.auto_due.remove(&key);
                continue;
            }
            let ready_at = match self.auto_last_send.get(&key) {
                Some(last) if now.duration_since(*last) < Duration::from_millis(AUTO_INTERVAL_MS) => {
                    *last + Duration::from_millis(AUTO_INTERVAL_MS)
                }
                _ => now,
            };
            if now < ready_at {
                self.auto_due.insert(key.clone(), ready_at);
                continue;
            }
            self.auto_due.remove(&key);
            self.auto_last_send.insert(key.clone(), now);
            let results = self.auto_send_diff(&dev, &old, &new);
            // If a brand write is refused by the device (read-back mismatch, missing feature or
            // invalid profile), roll that device's brand settings back to the last accepted values
            // so the UI never shows a value the device rejected. The error is still reported below.
            let any_err = results.iter().any(|r| r.is_err());
            let dpi_failed = spec.brand == Brand::Logitech
                && results.iter().any(|r| match r {
                    Err(e) => e.contains("DPI") || e.contains("setSensorDpi") || e.contains("ADJUSTABLE_DPI"),
                    Ok(_) => false,
                });
            if any_err && matches!(spec.brand, Brand::Logitech | Brand::RedDragon) || dpi_failed {
                let slot = self.data.settings_for_device(&key, &spec);
                match spec.brand {
                    Brand::Logitech => {
                        slot.performance.dpi_stages = old.performance.dpi_stages.clone();
                        slot.performance.active_dpi_stage = old.performance.active_dpi_stage;
                        slot.performance.polling_rate = old.performance.polling_rate;
                        slot.onboard_mode = old.onboard_mode;
                        slot.onboard_profile = old.onboard_profile;
                        slot.logitech = old.logitech.clone();
                    }
                    Brand::RedDragon => {
                        slot.reddragon = old.reddragon.clone();
                        slot.keyboard_leds = old.keyboard_leds;
                    }
                    _ => {
                        slot.performance.dpi_stages = old.performance.dpi_stages.clone();
                        slot.performance.active_dpi_stage = old.performance.active_dpi_stage;
                    }
                }
                let mut snap = old.clone();
                snap.performance.onboard_profiles = new.performance.onboard_profiles;
                self.auto_snapshots.insert(key.clone(), snap);
                self.dirty();
            } else {
                self.update_brand_cache_after_apply(&key, &spec, &new);
                self.auto_snapshots.insert(key.clone(), new);
            }
            for res in results {
                match res {
                    Ok(msg) => {
                        self.engine.log(LogLevel::Info, format!("{}: auto-applied: {msg}", spec.name));
                    }
                    Err(err) => {
                        let text = if err.starts_with(&spec.name) { err } else { format!("{}: {err}", spec.name) };
                        self.engine.log(LogLevel::Warn, format!("Auto-apply failed: {text}"));
                        self.audio_status = Some((key.clone(), false, text.clone()));
                        self.err(text);
                    }
                }
            }
        }
    }

    /// Keep the RedDragon live stream in step with settings: the Synapsis brush animation
    /// (Breathing, Fade, Wave, Spectrum) and/or Color On Key Press. Runs only when the
    /// keyboard is confirmed in Custom per-key mode (20), the device is connected and live
    /// writes are allowed (the same guard that lets painting and header edits write). With
    /// Static and Color On Key Press off, no job is set: the worker sends nothing and sleeps.
    /// With Color On Key Press on and a Static base, the worker sends frames only while a key
    /// is lit or fading. The Chroma SDK app banner is a Razer takeover and does not block
    /// RedDragon EVision writes, so it does not gate this stream either.
    fn sync_rd_live(&mut self) {
        let mut want: Option<crate::driver::rd_live::RdLiveJob> = None;
        for dev in &self.devices {
            if dev.spec.brand != Brand::RedDragon {
                continue;
            }
            let Some(rd) = dev.brand_data.as_ref().and_then(|b| b.reddragon.as_ref()) else { continue };
            if !rd.evision || rd.mode != 20 {
                continue;
            }
            let Some(s) = self.data.active_profile().device_settings.get(&dev.key) else { continue };
            let anim = s.reddragon.brush_anim;
            let press_on = s.reddragon.key_press_on;
            if (!anim.is_synapsis() && !press_on)
                || s.reddragon.mode != 20
                || s.reddragon.keys.len() != crate::driver::brands::EVISION_LED_COUNT
            {
                continue;
            }
            if self.live_write_disable_reason(&dev.key, &dev.spec).is_some() {
                continue;
            }
            let Some(path) = dev.interfaces.get(rd.vendor_interface).cloned() else { continue };
            // Decode live positions from the factory key table, so remapped keys keep their
            // own colours at their own physical place. Entries 126 and 127 (Keypad Enter,
            // Keypad Comma) come from the full table read at scan.
            let entries = crate::driver::brands::EVISION_KEY_TABLE_ENTRIES;
            let leds = crate::driver::brands::EVISION_LED_COUNT;
            let mut table: Vec<[u8; 3]> = if s.reddragon.base_keys.len() == leds {
                let mut t = s.reddragon.base_keys.clone();
                if rd.live_table.len() >= entries {
                    t.extend_from_slice(&rd.live_table[leds..entries]);
                }
                t
            } else {
                rd.live_table.clone()
            };
            if table.len() < entries {
                continue;
            }
            table.truncate(entries);
            let (live_to_led, led_pos) = brand_pages::rd_live_map(&table);
            let scan_map = if press_on { brand_pages::rd_press_scan_map(&table) } else { Vec::new() };
            want = Some(crate::driver::rd_live::RdLiveJob {
                path,
                live_to_led,
                led_pos,
                keys: s.reddragon.keys.clone(),
                anim,
                speed: s.reddragon.anim_speed.clamp(1, 5),
                offset: s.reddragon.anim_offset.min(100),
                press: if press_on {
                    Some(crate::driver::rd_live::RdPressCfg {
                        colour: s.reddragon.key_press_color,
                        fade_ms: s.reddragon.key_press_fade_ms.clamp(100, 5000),
                    })
                } else {
                    None
                },
                scan_map,
            });
            break;
        }
        self.rd_live.set_job(want);
        self.log_rd_live_events();
    }

    /// Write the log lines the RedDragon live worker produced since the last call.
    fn log_rd_live_events(&mut self) {
        for ev in self.rd_live.poll_events() {
            // The worker already wrote the line to the debug log file at emit time; add the
            // visible lines to the window log ring without a second file write.
            match ev {
                crate::driver::rd_live::RdLiveEvent::Info(msg) => self.engine.log_from_worker(LogLevel::Info, msg),
                crate::driver::rd_live::RdLiveEvent::Warn(msg) => self.engine.log_from_worker(LogLevel::Warn, msg),
                crate::driver::rd_live::RdLiveEvent::Debug(_) => {}
            }
        }
    }

    /// Keep the Logitech Color On Click job in step with settings and the probed 0x8070 zones.
    /// No job is set (and the worker thread stops) when the switch is off, no zone lists a
    /// Solid effect, or live writes are blocked.
    fn sync_mouse_click(&mut self) {
        let mut want: Option<crate::driver::mouse_click::ClickJob> = None;
        for dev in &self.devices {
            if dev.spec.brand != Brand::Logitech {
                continue;
            }
            let Some(ld) = dev.brand_data.as_ref().and_then(|b| b.logitech.as_ref()) else { continue };
            let Some(s) = self.data.active_profile().device_settings.get(&dev.key) else { continue };
            if !s.logitech.click_on {
                continue;
            }
            let zones = crate::driver::mouse_click::click_zones(&ld.lighting_zones, &s.logitech.zones);
            if zones.is_empty() {
                continue;
            }
            if self.live_write_disable_reason(&dev.key, &dev.spec).is_some() {
                continue;
            }
            let Some(feature_index) = ld
                .features
                .iter()
                .find(|(f, _)| *f == crate::driver::brands::FEATURE_COLOR_LED_EFFECTS)
                .map(|(_, i)| *i)
            else {
                continue;
            };
            let Some(path) = dev.interface_path().map(|p| p.to_string()) else { continue };
            want = Some(crate::driver::mouse_click::ClickJob {
                path,
                device_index: ld.device_index,
                feature_index,
                zones,
                colour: s.logitech.click_color,
                fade_ms: s.logitech.click_fade_ms.clamp(100, 5000),
            });
            break;
        }
        self.mouse_click.set_job(want);
        self.log_mouse_click_events();
    }

    /// Write the log lines the Color On Click worker produced since the last call.
    fn log_mouse_click_events(&mut self) {
        for ev in self.mouse_click.poll_events() {
            match ev {
                crate::driver::mouse_click::ClickEvent::Info(msg) => self.engine.log_from_worker(LogLevel::Info, msg),
                crate::driver::mouse_click::ClickEvent::Warn(msg) => self.engine.log_from_worker(LogLevel::Warn, msg),
                crate::driver::mouse_click::ClickEvent::Debug(_) => {}
            }
        }
    }

    /// Start the read-only raw input listener when Color On Key Press or Color On Click is
    /// switched on, and stop it (thread closed) when both switches are off.
    fn sync_raw_input(&mut self) {
        let mut want = false;
        for dev in &self.devices {
            let Some(s) = self.data.active_profile().device_settings.get(&dev.key) else { continue };
            match dev.spec.brand {
                Brand::RedDragon => {
                    if s.reddragon.key_press_on {
                        want = true;
                    }
                }
                Brand::Logitech => {
                    if s.logitech.click_on {
                        let zones = dev
                            .brand_data
                            .as_ref()
                            .and_then(|b| b.logitech.as_ref())
                            .map(|ld| crate::driver::mouse_click::click_zones(&ld.lighting_zones, &s.logitech.zones))
                            .unwrap_or_default();
                        if !zones.is_empty() {
                            want = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if want && self.raw_input.is_none() {
            let press = self.rd_live.press_handle();
            let click = self.mouse_click.click_handle();
            let sink: crate::driver::raw_input::Sink = Arc::new(move |ev: crate::driver::raw_input::RawEvent| match ev {
                crate::driver::raw_input::RawEvent::Key { scan, e0, e1, down } => press.note_key((scan, e0, e1), down),
                crate::driver::raw_input::RawEvent::MouseButton { button, down } => click.note_button(button, down),
            });
            match crate::driver::raw_input::Listener::start(sink) {
                Ok(listener) => {
                    self.raw_input = Some(listener);
                    self.raw_input_error = None;
                    self.engine.log(
                        LogLevel::Info,
                        "Raw input: read-only listener started (RIDEV_INPUTSINK, keyboard and mouse; it never blocks, suppresses or injects input).",
                    );
                }
                Err(e) => {
                    if self.raw_input_error.as_deref() != Some(e.as_str()) {
                        self.engine.log(LogLevel::Warn, format!("Raw input listener did not start: {e}"));
                        self.err(format!("Color On inputs: the raw input listener did not start: {e}"));
                    }
                    self.raw_input_error = Some(e);
                }
            }
        } else if !want && self.raw_input.is_some() {
            self.raw_input = None; // Drop posts WM_CLOSE and joins the listener thread.
            self.engine.log(LogLevel::Info, "Raw input: read-only listener stopped (Color On Key Press and Color On Click are both off).");
        }
    }

    /// True while the read-only raw input listener thread is running.
    pub fn raw_input_running(&self) -> bool {
        self.raw_input.as_ref().map(|l| l.is_running()).unwrap_or(false)
    }

    /// Last raw input listener start error, when starting failed.
    pub fn raw_input_error(&self) -> Option<String> {
        self.raw_input_error.clone()
    }

    /// Debug log switch: opens or closes the engine log file and the crash-hook log path at
    /// once (the Color On workers use that path for their log lines too). stdout/stderr keep
    /// the handles chosen at startup, so a relaunch routes them by the saved switch. With the
    /// switch off no file is created or appended.
    pub fn set_debug_log(&mut self, on: bool) {
        if self.data.settings.debug_log == on {
            return;
        }
        self.data.settings.debug_log = on;
        let path = self.store.dir.join("synapsis.log");
        if on {
            self.engine.set_log_file(path.clone());
            crate::crash::set_log_file(Some(path));
            self.engine.log(LogLevel::Info, "Debug log ON: synapsis.log recording started in the data folder.");
            self.ok("Debug log ON: Synapsis writes synapsis.log in the data folder.");
        } else {
            self.engine.log(LogLevel::Info, "Debug log OFF: synapsis.log recording stopped.");
            self.engine.clear_log_file();
            crate::crash::set_log_file(None);
            self.ok("Debug log OFF: Synapsis writes no log file.");
        }
        self.dirty();
    }

    /// Write the saved RedDragon lighting header to a keyboard that reports a different mode
    /// than the saved settings (for example the keyboard still shows an old firmware effect
    /// while the saved look is Custom per-key with a Synapsis animation). The driver reads the
    /// header back, the cached device state takes the saved mode, and the live animation can
    /// start. One click on "Send mode 20 to the keyboard" calls this.
    pub fn resend_reddragon_header(&mut self, key: &str) {
        let Some(dev) = self.device(key) else { return };
        let spec = dev.spec.clone();
        if spec.brand != Brand::RedDragon {
            return;
        }
        let Some(rd) = dev.brand_data.as_ref().and_then(|b| b.reddragon.clone()) else { return };
        if !rd.evision {
            return;
        }
        let path = dev.interfaces.get(rd.vendor_interface).cloned();
        if let Some(reason) = self.live_write_disable_reason(key, &spec) {
            self.err(format!("{}: {reason}", spec.name));
            return;
        }
        let Some(path) = path else {
            self.err(format!("{}: The EVision vendor interface path is not available.", spec.name));
            return;
        };
        let s = self.data.settings_for_device_ref(key, &spec);
        match crate::driver::brands::reddragon_write_header(&path, &s.reddragon) {
            Ok(msg) => {
                self.update_brand_cache_after_apply(key, &spec, &s);
                self.auto_snapshots.insert(key.to_string(), s);
                self.engine.log(LogLevel::Info, format!("{}: {msg}", spec.name));
                self.ok(format!("{}: {msg}", spec.name));
                self.dirty();
            }
            Err(err) => {
                let text = format!("{}: {err}", spec.name);
                self.engine.log(LogLevel::Warn, format!("RedDragon header resend failed: {text}"));
                self.err(text);
            }
        }
    }

    /// Send only the fields that differ between two settings snapshots. Returns one result per
    /// field group written; each call inside uses a single-setting engine write with read-back.
    fn auto_send_diff(&mut self, dev: &RuntimeDevice, old: &DeviceSettings, new: &DeviceSettings) -> Vec<Result<String, String>> {
        let key = dev.key.clone();
        let spec = dev.spec.clone();
        let iface = self.interface_for(&key);
        let mut out: Vec<Result<String, String>> = Vec::new();
        let payload = self.data.clone();

        // RedDragon: standard HID keyboard LEDs plus EVision lighting, per-key colours and key table.
        if spec.brand == Brand::RedDragon {
            if old.keyboard_leds != new.keyboard_leds && spec.capabilities.standard_leds {
                let Some(path) = dev.interface_path().map(|s| s.to_string()) else {
                    out.push(Err("No HID interface path for the LED report.".into()));
                    return out;
                };
                if let Some(reason) = self.live_write_disable_reason(&key, &spec) {
                    out.push(Err(reason));
                } else {
                    out.push(crate::driver::brands::write_standard_leds(&path, spec.vendor_id, new.keyboard_leds));
                }
            }
            if old.reddragon != new.reddragon {
                let rd = dev.brand_data.as_ref().and_then(|b| b.reddragon.clone());
                let Some(rd) = rd else {
                    out.push(Err("This RedDragon keyboard did not answer the EVision vendor protocol.".into()));
                    return out;
                };
                let Some(path) = dev.interfaces.get(rd.vendor_interface).cloned() else {
                    out.push(Err("The EVision vendor interface path is not available.".into()));
                    return out;
                };
                if let Some(reason) = self.live_write_disable_reason(&key, &spec) {
                    out.push(Err(reason));
                    return out;
                }
                let o = &old.reddragon;
                let n = &new.reddragon;
                if o.keys_table != n.keys_table && n.keys_table.len() == crate::driver::brands::EVISION_LED_COUNT {
                    let changed: Vec<(usize, [u8; 3])> = n
                        .keys_table
                        .iter()
                        .enumerate()
                        .filter(|(i, e)| o.keys_table.get(*i) != Some(*e))
                        .map(|(i, e)| (i, *e))
                        .collect();
                    out.push(crate::driver::brands::reddragon_write_key_entries(&path, &changed));
                }
                let header_changed = o.mode != n.mode
                    || o.brightness != n.brightness
                    || o.speed != n.speed
                    || o.direction != n.direction
                    || o.multicolor != n.multicolor
                    || o.color != n.color;
                let mut header_done = false;
                if o.keys != n.keys && n.keys.len() == crate::driver::brands::EVISION_LED_COUNT {
                    let changed = if o.keys.len() == crate::driver::brands::EVISION_LED_COUNT {
                        Some(crate::driver::brands::evision_changed_packets(&o.keys, &n.keys))
                    } else {
                        None
                    };
                    // Switching to Custom per-key mode (20) goes in the same begin/end bracket as
                    // the colour packets so the keyboard shows the new colours immediately.
                    let bracket_header = if header_changed && n.mode == 20 { Some(n) } else { None };
                    out.push(crate::driver::brands::reddragon_write_colors_bracket(&path, &n.keys, changed.as_ref(), bracket_header));
                    header_done = bracket_header.is_some();
                }
                if header_changed && !header_done {
                    out.push(crate::driver::brands::reddragon_write_header(&path, n));
                }
            }
            return out;
        }

        // Logitech HID++: DPI, report rate, onboard profiles, buttons and lighting zones.
        if spec.brand == Brand::Logitech {
            let ld = dev.brand_data.as_ref().and_then(|b| b.logitech.clone());
            let Some(ld) = ld else {
                return out;
            };
            let Some(path) = dev.interface_path().map(|s| s.to_string()) else {
                return out;
            };
            let old_dpi = old.performance.current_dpi();
            let new_dpi = new.performance.current_dpi();
            let stages_changed = old.performance.dpi_stages != new.performance.dpi_stages;
            let active_changed = old_dpi != new_dpi;
            let dpi_changed = stages_changed || active_changed;
            let rate_changed = old.performance.polling_rate != new.performance.polling_rate;
            let buttons_changed = old.logitech.buttons != new.logitech.buttons || old.logitech.shifted_buttons != new.logitech.shifted_buttons;
            let shift_changed = old.logitech.dpi_shift_stage != new.logitech.dpi_shift_stage;
            let zones_changed = old.logitech.zones != new.logitech.zones;
            let mode_changed = old.onboard_mode != new.onboard_mode;
            let prof_changed = old.onboard_profile != new.onboard_profile;
            if !(dpi_changed || rate_changed || buttons_changed || shift_changed || zones_changed || mode_changed || prof_changed) {
                return out;
            }
            if let Some(reason) = self.live_write_disable_reason(&key, &spec) {
                out.push(Err(reason));
                return out;
            }
            let apply_zones = |out: &mut Vec<Result<String, String>>, only_changed: bool, force_all: bool| {
                if !spec.capabilities.lighting {
                    return;
                }
                for (zi, zone) in new.logitech.zones.iter().enumerate() {
                    let changed = old.logitech.zones.get(zi) != Some(zone);
                    if force_all || (only_changed && changed) {
                        out.push(crate::driver::brands::logitech_apply_zone(&path, &ld, zi as u8, zone));
                    }
                }
            };
            if ld.onboard_profiles > 0 && ld.onboard_usable {
                if new.onboard_mode {
                    let write_profile = mode_changed || prof_changed || stages_changed || active_changed || rate_changed || shift_changed || buttons_changed || zones_changed;
                    if write_profile {
                        let res = crate::driver::brands::logitech_apply_onboard(&path, &ld, new, true);
                        let ok = res.as_ref().is_ok();
                        let text = match &res {
                            Ok(m) => m.clone(),
                            Err(e) => format!("Onboard mode failed: {e}"),
                        };
                        self.onboard_status = Some((key.clone(), ok, text));
                        out.push(res);
                        if ok && spec.capabilities.lighting {
                            apply_zones(&mut out, true, prof_changed || mode_changed || stages_changed || active_changed || rate_changed || shift_changed || buttons_changed);
                        }
                    }
                } else {
                    if mode_changed {
                        let res = crate::driver::brands::logitech_set_onboard_mode(&path, &ld, false);
                        let ok = res.as_ref().is_ok();
                        let text = match &res {
                            Ok(m) => m.clone(),
                            Err(e) => format!("Software mode failed: {e}"),
                        };
                        self.onboard_status = Some((key.clone(), ok, text));
                        out.push(res);
                    }
                    if (stages_changed || active_changed) && spec.capabilities.dpi {
                        out.push(crate::driver::brands::logitech_set_dpi(&path, &ld, new_dpi));
                    }
                    if rate_changed && !spec.capabilities.polling_rates.is_empty() {
                        out.push(crate::driver::brands::logitech_set_polling(&path, &ld, new.performance.polling_rate));
                    }
                    if buttons_changed {
                        out.push(Err("Button remaps are saved in the onboard profile. Turn Onboard mode ON to write them.".into()));
                    }
                    if zones_changed {
                        apply_zones(&mut out, true, false);
                    }
                }
            } else {
                if dpi_changed && spec.capabilities.dpi {
                    out.push(crate::driver::brands::logitech_set_dpi(&path, &ld, new_dpi));
                }
                if rate_changed && !spec.capabilities.polling_rates.is_empty() {
                    out.push(crate::driver::brands::logitech_set_polling(&path, &ld, new.performance.polling_rate));
                }
                if zones_changed && spec.capabilities.lighting {
                    apply_zones(&mut out, true, false);
                }
                if buttons_changed || shift_changed || mode_changed || prof_changed {
                    out.push(Err("Onboard profile memory is not usable on this device, so button, DPI-shift and profile changes were not written.".into()));
                }
            }
            return out;
        }

        // ---- Razer ----------------------------------------------------------
        let lighting_changed = old.lighting.enabled != new.lighting.enabled || old.lighting.effect != new.lighting.effect;
        let brightness_changed = old.lighting.brightness != new.lighting.brightness;
        if spec.capabilities.lighting && (lighting_changed || brightness_changed) {
            if let Some(reason) = self.chroma_takeover_reason() {
                out.push(Err(reason));
            } else {
                if lighting_changed {
                    out.push(self.engine.apply_lighting_effect(&spec, new, iface.as_ref(), &payload));
                }
                if brightness_changed {
                    out.push(self.engine.apply_brightness(&spec, new, iface.as_ref(), &payload));
                }
            }
        }

        let a_old = &old.audio;
        let a_new = &new.audio;
        let k64 = driver::k64_pid_supported(spec.pid);
        let audio_changed = a_old.eq_preset != a_new.eq_preset
            || a_old.eq_bands != a_new.eq_bands
            || a_old.game_chat_hw != a_new.game_chat_hw
            || a_old.mic_eq_mode != a_new.mic_eq_mode
            || a_old.mic_muted_hw != a_new.mic_muted_hw
            || a_old.mic_sidetone != a_new.mic_sidetone
            || a_old.mic_sidetone_level != a_new.mic_sidetone_level;
        if k64 && audio_changed {
            if payload.settings.audio_guard {
                out.push(Err("Audio Guard is ON. Turn it off in Settings to change headset audio.".into()));
            } else {
                if a_old.eq_preset != a_new.eq_preset {
                    let code = match a_new.eq_preset { EqPreset::Game => driver::K64_EQ_GAME, EqPreset::Music => driver::K64_EQ_MUSIC, EqPreset::Movie => driver::K64_EQ_MOVIE, EqPreset::Custom => driver::K64_EQ_CUSTOM };
                    out.push(self.engine.set_kraken64_eq_preset(&spec, code, iface.as_ref(), &payload));
                }
                if a_old.eq_bands != a_new.eq_bands && a_new.eq_preset == EqPreset::Custom {
                    let bands: [i8; 10] = std::array::from_fn(|i| a_new.eq_bands.get(i).copied().unwrap_or(0.0).round().clamp(-12.0, 12.0) as i8);
                    out.push(self.engine.set_kraken64_eq_bands(&spec, bands, iface.as_ref(), &payload));
                }
                if a_old.game_chat_hw != a_new.game_chat_hw {
                    out.push(self.engine.set_kraken64_game_chat(&spec, a_new.game_chat_hw, iface.as_ref(), &payload));
                }
                if a_old.mic_eq_mode != a_new.mic_eq_mode {
                    let code = match a_new.mic_eq_mode { MicEqMode::MicBoost => driver::K64_MIC_EQ_BOOST, MicEqMode::Broadcast => driver::K64_MIC_EQ_BROADCAST, MicEqMode::Conference => driver::K64_MIC_EQ_CONFERENCE };
                    out.push(self.engine.set_kraken64_mic_eq(&spec, code, iface.as_ref(), &payload));
                }
                if a_old.mic_muted_hw != a_new.mic_muted_hw {
                    out.push(self.engine.set_kraken64_mic_mute(&spec, a_new.mic_muted_hw, iface.as_ref(), &payload));
                }
                if a_old.mic_sidetone != a_new.mic_sidetone {
                    out.push(self.engine.set_kraken64_sidetone_enable(&spec, a_new.mic_sidetone, iface.as_ref(), &payload));
                }
                if a_old.mic_sidetone_level != a_new.mic_sidetone_level {
                    out.push(self.engine.set_kraken64_sidetone_level(&spec, a_new.mic_sidetone_level, iface.as_ref(), &payload));
                }
            }
        }

        // THX V3 single-setting writes: each control has its own setter and read-back, and the
        // THX device is initialized once per process (no reinitialization, no chime).
        if driver::thx::thx_available() && driver::thx::thx_supported_pid(spec.pid) {
            use driver::thx::ThxSetting;
            let mut thx = |changed: bool, setting: ThxSetting, out: &mut Vec<Result<String, String>>| {
                if changed {
                    out.push(driver::thx::apply_kraken_thx_setting(spec.pid, a_new, setting));
                }
            };
            if a_old.spatial_audio != a_new.spatial_audio {
                if a_new.spatial_audio {
                    // THX Spatial Audio needs the firmware speaker EQ status off first (HID 0x9E).
                    out.push(self.engine.set_kraken64_speaker_eq_status(&spec, false, iface.as_ref(), &payload));
                }
                out.push(driver::thx::apply_kraken_thx_setting(spec.pid, a_new, ThxSetting::Spatial));
            }
            thx(a_old.bass_boost != a_new.bass_boost, ThxSetting::BassBoost, &mut out);
            thx(a_old.bass_boost_level != a_new.bass_boost_level, ThxSetting::BassBoostLevel, &mut out);
            thx(a_old.sound_normalization != a_new.sound_normalization, ThxSetting::RenderNormalization, &mut out);
            thx(a_old.sound_normalization_level != a_new.sound_normalization_level, ThxSetting::RenderNormalizationLevel, &mut out);
            thx(a_old.voice_clarity != a_new.voice_clarity, ThxSetting::VoiceClarity, &mut out);
            thx(a_old.voice_clarity_level != a_new.voice_clarity_level, ThxSetting::VoiceClarityLevel, &mut out);
            thx(a_old.mic_voice_clarity != a_new.mic_voice_clarity, ThxSetting::MicClarity, &mut out);
            thx(a_old.mic_voice_clarity_level != a_new.mic_voice_clarity_level, ThxSetting::MicClarityLevel, &mut out);
            thx(a_old.mic_highpass_filter != a_new.mic_highpass_filter, ThxSetting::Highpass, &mut out);
            thx(a_old.mic_highpass_hz != a_new.mic_highpass_hz, ThxSetting::HighpassHz, &mut out);
            thx(a_old.mic_preview != a_new.mic_preview, ThxSetting::Preview, &mut out);
            thx(a_old.mic_ambient_noise_reduction != a_new.mic_ambient_noise_reduction, ThxSetting::NoiseReduction, &mut out);
            thx(a_old.mic_anr_level != a_new.mic_anr_level, ThxSetting::NoiseReductionLevel, &mut out);
            thx(a_old.mic_volume_normalization != a_new.mic_volume_normalization, ThxSetting::MicNormalization, &mut out);
            thx(a_old.mic_volume_normalization_level != a_new.mic_volume_normalization_level, ThxSetting::MicNormalizationLevel, &mut out);
            thx(a_old.mic_sensitivity_enabled != a_new.mic_sensitivity_enabled, ThxSetting::VoiceGate, &mut out);
            thx(a_old.mic_sensitivity != a_new.mic_sensitivity, ThxSetting::VoiceGateLevel, &mut out);
        }

        // Windows endpoints: one setting per write, read back only that value. The guard is
        // checked before any endpoint is opened.
        if k64 {
            let block = self.engine.audio_endpoint_block(&self.data);
            let mut one_ep = |capture: bool, what: &str, write: &dyn Fn() -> Result<String, String>, out: &mut Vec<Result<String, String>>| {
                if let Some(reason) = &block {
                    out.push(Err(format!("Windows {} level was not written: {reason}", if capture { "microphone" } else { "playback" })));
                } else {
                    out.push(write().map_err(|e| format!("{what}: {e}")));
                }
            };
            if a_old.master_volume != a_new.master_volume {
                one_ep(false, "Playback volume", &|| crate::driver::audio_endpoints::apply_kraken_volume_only(spec.pid, false, a_new.master_volume), &mut out);
            }
            if a_old.master_muted != a_new.master_muted {
                one_ep(false, "Playback mute", &|| crate::driver::audio_endpoints::apply_kraken_mute_only(spec.pid, false, a_new.master_muted), &mut out);
            }
            if a_old.mic_volume != a_new.mic_volume {
                one_ep(true, "Microphone volume", &|| crate::driver::audio_endpoints::apply_kraken_volume_only(spec.pid, true, a_new.mic_volume), &mut out);
            }
            if a_old.mic_muted != a_new.mic_muted {
                one_ep(true, "Microphone mute", &|| crate::driver::audio_endpoints::apply_kraken_mute_only(spec.pid, true, a_new.mic_muted), &mut out);
            }
            if a_old.wireless_timeout_min != a_new.wireless_timeout_min {
                let minutes = a_new.wireless_timeout_min;
                let res = if payload.settings.audio_guard {
                    Err("Audio Guard is ON. The wireless power saving timeout was not sent.".to_string())
                } else {
                    self.engine.set_kraken64_wireless_timeout(&spec, minutes, iface.as_ref(), &payload).map(|m| format!("{m} (timeout {})", if minutes == 0 { "off".into() } else { format!("{minutes} min") }))
                };
                if res.is_err() {
                    let reset = if payload.settings.audio_guard { old.audio.wireless_timeout_min } else {
                        self.engine.read_kraken64_wireless_timeout(&spec, iface.as_ref(), &payload).unwrap_or(old.audio.wireless_timeout_min)
                    };
                    let slot = self.data.settings_for_device(&key, &spec);
                    slot.audio.wireless_timeout_min = reset;
                    self.auto_snapshots.entry(key.clone()).and_modify(|s| s.audio.wireless_timeout_min = reset);
                    self.dirty();
                }
                out.push(res);
            }
        }

        // Performance fields: each field group sends only its own report.
        let p_old = &old.performance;
        let p_new = &new.performance;
        let dpi_changed = p_old.dpi_stages != p_new.dpi_stages || p_old.active_dpi_stage != p_new.active_dpi_stage;
        let poll_changed = p_old.polling_rate != p_new.polling_rate;
        let idle_changed = p_old.sleep_minutes != p_new.sleep_minutes;
        let low_changed = p_old.low_battery_threshold != p_new.low_battery_threshold;
        if dpi_changed || poll_changed || idle_changed || low_changed {
            out.push(self.engine.apply_performance_part(&spec, new, iface.as_ref(), &payload, dpi_changed, poll_changed, idle_changed, low_changed));
        }

        // Controls: send only the binding that changed.
        for (i, new_b) in new.controls.iter().enumerate() {
            let Some(old_b) = old.controls.get(i) else { continue };
            if old_b.id != new_b.id || (old_b.action == new_b.action && old_b.hypershift == new_b.hypershift) {
                continue;
            }
            if new_b.hardware_code == 0 || new_b.action == MappingAction::Default || new_b.locked {
                continue;
            }
            out.push(self.engine.apply_mapping(&spec, new_b, 1, false, new, None, iface.as_ref(), &payload));
        }
        out
    }



    /// Start a read-only dongle link probe for the detected 0x056C dongle when none is in flight.
    /// Guard checks run on the UI thread; the HID exchange runs on a worker thread so a missing
    /// reply (about one second) never freezes the window. Nothing is simulated: a probe starts
    /// only in live mode and only for a detected device with a selected live interface.
    fn start_dongle_link_probe(&mut self) {
        let dongle = self
            .devices
            .iter()
            .find(|d| d.origin == DeviceOrigin::Detected && d.spec.pid == 0x056C && !d.interfaces.is_empty())
            .cloned();
        let Some(dev) = dongle else {
            self.dongle_probe_gen = self.dongle_probe_gen.wrapping_add(1);
            self.dongle_probe_rx = None;
            self.dongle_link = DongleLinkState::NoDongle;
            return;
        };
        self.last_dongle_check = Instant::now();
        // Invalidate any probe still running for an older device list or interface selection.
        self.dongle_probe_gen = self.dongle_probe_gen.wrapping_add(1);
        self.dongle_probe_rx = None;
        let generation = self.dongle_probe_gen;
        if self.engine.safety.mode() != driver::EngineMode::LiveArmed {
            self.dongle_link = DongleLinkState::Blocked("live HID is not armed".into());
            return;
        }
        if let Some(reason) = self.engine.block_reason(Some(&dev.spec), &self.data) {
            self.dongle_link = DongleLinkState::Blocked(short_link_block_reason(&reason));
            return;
        }
        let Some(iface) = dev
            .interface_path()
            .and_then(|path| self.engine.interfaces.iter().find(|i| i.device_path == path).cloned())
        else {
            self.dongle_link = DongleLinkState::Blocked(short_link_block_reason(&driver::BlockReason::MissingInterface));
            return;
        };
        if self.dongle_link == DongleLinkState::NoDongle {
            self.dongle_link = DongleLinkState::Checking;
        }
        let seq = (generation & 0x1F) as u8;
        let spec = dev.spec.clone();
        let (tx, rx) = mpsc::channel();
        // Check hook (not a feature): a file in the data folder overrides the 0x20 link result so
        // the queue can be proven without a second headset. Leave the file absent in normal use.
        let hook = std::fs::read_to_string(self.store.dir.join("dongle-link-hook.txt"))
            .ok()
            .map(|s| s.trim().to_ascii_lowercase());
        let forced = match hook.as_deref() {
            Some("linked") | Some("1") => Some(driver::WirelessLinkState::Linked),
            Some("unlinked") | Some("notlinked") | Some("0") => Some(driver::WirelessLinkState::NotLinked),
            _ => None,
        };
        if let Some(state) = forced {
            let byte = if state == driver::WirelessLinkState::Linked { 1 } else { 0 };
            self.engine.log(
                LogLevel::Info,
                format!("Dongle link state read from GET 0x20 on 0x056C: data[0]=0x{byte:02X} (check hook file, not hardware)."),
            );
            let _ = tx.send((generation, state));
            self.dongle_probe_rx = Some(rx);
            return;
        }
        let wake = self.wake_ctx.clone();
        std::thread::Builder::new()
            .name("synapsis-hid-probe".into())
            .spawn(move || {
                // Round 21: the HID link probe runs on its own thread; a panic is caught, queued
                // as a recovery notice and reported as an unknown link state so the UI continues.
                let state = match crate::crash::guard("HID probe thread", || {
                    crate::crash::maybe_panic("hid-thread");
                    driver::k64_probe_wireless_link(&iface, &spec, seq)
                }) {
                    Ok(state) => state,
                    Err(msg) => {
                        crate::crash::push_recovery("HID probe thread", &msg);
                        driver::WirelessLinkState::Unknown("the link probe thread recovered from an internal error".into())
                    }
                };
                let _ = tx.send((generation, state));
                wake.request_repaint();
            })
            .ok();
        self.dongle_probe_rx = Some(rx);
    }

    /// Apply a finished dongle link probe when its generation is still current.
    fn poll_dongle_link_probe(&mut self) {
        let mut done = false;
        let prev = self.dongle_link.clone();
        let mut new_state: Option<driver::WirelessLinkState> = None;
        if let Some(rx) = &self.dongle_probe_rx {
            match rx.try_recv() {
                Ok(msg) => {
                    let (generation, state) = msg;
                    let state_for_log = state.clone();
                    if apply_dongle_probe_result(&mut self.dongle_link, self.dongle_probe_gen, (generation, state)) {
                        new_state = Some(state_for_log);
                    }
                    done = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => done = true,
            }
        }
        if done {
            self.dongle_probe_rx = None;
        }
        if let Some(state) = new_state {
            let word = match state {
                driver::WirelessLinkState::Linked => "linked (GET 0x20 data[0]=0x01)".to_string(),
                driver::WirelessLinkState::NotLinked => "no linked headset (GET 0x20 data[0]=0x00 or no reply)".to_string(),
                driver::WirelessLinkState::Unknown(why) => format!("unknown ({why})"),
            };
            self.engine.log(LogLevel::Info, format!("Dongle link state read from GET 0x20 on 0x056C: {word}."));
            let name = self
                .devices
                .iter()
                .find(|d| d.spec.pid == 0x056C)
                .map(|d| d.spec.name.clone())
                .unwrap_or_else(|| "Razer Kraken V4".into());
            if self.dongle_link == DongleLinkState::Linked && prev != DongleLinkState::Linked {
                self.device_connection_notice(&name, true, true);
                self.apply_dongle_when_linked();
            } else if prev == DongleLinkState::Linked && self.dongle_link == DongleLinkState::NotLinked {
                self.device_connection_notice(&name, true, false);
            }
        }
    }

    /// True when an error from a 0x056C push means no headset is linked to the dongle.
    fn is_dongle_no_link_error(spec: &DeviceSpec, err: &str) -> bool {
        spec.pid == 0x056C
            && (err.contains("no linked headset") || err.contains("did not answer through the wireless dongle"))
    }

    /// Plain list of the active profile's 0x056C settings that wait for a linked headset.
    fn dongle_waiting_settings(&mut self, key: &str, spec: &DeviceSpec) -> String {
        let s = self.data.settings_for_device(key, spec);
        let l = &s.lighting;
        let a = &s.audio;
        let eq = match a.eq_preset {
            EqPreset::Game => "Game", EqPreset::Music => "Music", EqPreset::Movie => "Movie", EqPreset::Custom => "Custom",
        };
        let mic_eq = match a.mic_eq_mode {
            MicEqMode::MicBoost => "Mic boost", MicEqMode::Broadcast => "Broadcast", MicEqMode::Conference => "Conference",
        };
        format!(
            "Lighting {} at {}%; Audio EQ {} (bands [{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0}] dB), game/chat {}/20, mic EQ {}, headset mic mute {}, sidetone {} at {}/15, THX spatial {}, bass {} {}, normalization {} {}, voice clarity {} {}, mic voice clarity {} {}, high-pass {} {} Hz, mic preview {}, noise cancellation {} THX {}, mic normalization {} {}, mic sensitivity {}/5 {}; Windows volume {}%/{}% mute {}/{} (the queue sends lighting and playback Audio/THX only; microphone settings and the wireless power saving timeout are not in this queue)",
            l.effect.kind.label(), l.brightness,
            eq, a.eq_bands[0], a.eq_bands[1], a.eq_bands[2], a.eq_bands[3], a.eq_bands[4], a.eq_bands[5], a.eq_bands[6], a.eq_bands[7], a.eq_bands[8], a.eq_bands[9],
            a.game_chat_hw, mic_eq, if a.mic_muted_hw { "on" } else { "off" }, if a.mic_sidetone { "on" } else { "off" }, a.mic_sidetone_level,
            if a.spatial_audio { "on" } else { "off" }, if a.bass_boost { "on" } else { "off" }, a.bass_boost_level,
            if a.sound_normalization { "on" } else { "off" }, a.sound_normalization_level,
            if a.voice_clarity { "on" } else { "off" }, a.voice_clarity_level,
            if a.mic_voice_clarity { "on" } else { "off" }, a.mic_voice_clarity_level,
            if a.mic_highpass_filter { "on" } else { "off" }, a.mic_highpass_hz, if a.mic_preview { "on" } else { "off" },
            if a.mic_ambient_noise_reduction { "on" } else { "off" }, crate::driver::thx::noise_reduction_ui_to_thx(a.mic_anr_level),
            if a.mic_volume_normalization { "on" } else { "off" }, a.mic_volume_normalization_level,
            a.mic_sensitivity, if a.mic_sensitivity_enabled { "on" } else { "off" },
            a.master_volume, a.mic_volume, if a.master_muted { "on" } else { "off" }, if a.mic_muted { "on" } else { "off" }
        )
    }

    /// Record and announce which 0x056C settings wait for a linked headset. They stay in the
    /// active profile; the queue sends lighting and playback Audio/THX when GET 0x20 changes
    /// to linked (microphone settings and the timeout are not queued).
    fn note_dongle_pending(&mut self, key: &str, spec: &DeviceSpec, category: &str) {
        let cat = category.to_string();
        if !self.dongle_pending.iter().any(|c| c == &cat) {
            self.dongle_pending.push(cat.clone());
        }
        let profile_name = self.data.profiles.iter().find(|p| p.id == self.data.active_profile_id).map(|p| p.name.clone()).unwrap_or_else(|| "active profile".into());
        let waiting = self.dongle_waiting_settings(key, spec);
        self.engine.log(
            LogLevel::Warn,
            format!("Dongle queue (0x056C): {cat} settings are waiting for a linked headset. Kept in profile '{profile_name}' and {waiting}."),
        );
    }

    /// Called when GET 0x20 changes to linked. Fires the queued lighting and playback Audio/THX
    /// writes for 0x056C from the active profile; keeps the queue if a write fails. Microphone
    /// settings and the wireless power saving timeout are never written by this queue.
    fn apply_dongle_when_linked(&mut self) {
        let Some(dev) = self.devices.iter().find(|d| d.origin == DeviceOrigin::Detected && d.spec.pid == 0x056C && !d.interfaces.is_empty()).cloned() else { return };
        let key = dev.key.clone();
        let spec = dev.spec.clone();
        let profile_has = self.data.profiles.iter().find(|p| p.id == self.data.active_profile_id).map(|p| p.device_settings.contains_key(&key)).unwrap_or(false);
        if self.dongle_pending.is_empty() && !profile_has {
            return;
        }
        let cat_text = if self.dongle_pending.is_empty() { "active profile settings".to_string() } else { self.dongle_pending.join(", ") };
        let waiting = self.dongle_waiting_settings(&key, &spec);
        self.engine.log(
            LogLevel::Info,
            format!("Dongle queue: link state changed to linked (GET 0x20); firing queued writes for 0x056C ({cat_text}): {waiting}."),
        );
        let mut parts: Vec<String> = Vec::new();
        let mut all_ok = true;
        if let Some(reason) = self.chroma_takeover_reason() {
            self.engine.log(LogLevel::Info, format!("Dongle queue [Lighting] skipped: {reason}"));
            parts.push(format!("Lighting skipped: {reason}"));
        } else {
            match self.push_lighting_key_result(&key) {
                Ok(msg) => {
                    self.engine.log(LogLevel::Info, format!("Dongle queue [Lighting] fired: {msg}"));
                    parts.push(format!("Lighting sent: {msg}"));
                }
                Err(err) => {
                    all_ok = false;
                    self.engine.log(LogLevel::Warn, format!("Dongle queue [Lighting] fired but failed: {err}"));
                    parts.push(format!("Lighting failed: {err}"));
                }
            }
        }
        let audio_cats: Vec<String> = self.dongle_pending.iter().filter(|c| *c != "Lighting").cloned().collect();
        let _ = audio_cats;
        match self.push_audio_auto_result(&key) {
            Ok(msg) => {
                self.engine.log(LogLevel::Info, format!("Dongle queue [Audio, THX] fired: {msg}"));
                parts.push(format!("Audio/THX sent: {msg}"));
            }
            Err(err) => {
                all_ok = false;
                self.engine.log(LogLevel::Warn, format!("Dongle queue [Audio, THX] fired but failed: {err}"));
                parts.push(format!("Audio/THX failed: {err}"));
            }
        }
        if all_ok {
            self.dongle_pending.clear();
            self.engine.log(LogLevel::Info, "Dongle queue: all queued playback, lighting and THX writes were sent to the linked headset; microphone settings were not changed.");
            // The short connection notice ("Kraken V4 connected") is shown by the link-state change.
            let _ = parts;
        } else {
            self.engine.log(LogLevel::Warn, format!("Dongle queue: queued writes fired but did not complete; queue kept for the next link change ({}).", parts.join(" ")));
            self.err(format!("Wireless link reported, but queued 0x056C writes did not complete. Queue kept. {}", parts.join(" ")));
        }
    }

    pub fn rescan(&mut self) {
        self.engine.rescan_interfaces();
        self.engine.describe_interfaces();
        self.engine.refresh_processes(&self.data);
        self.rebuild_devices();
        let found = self.listed_devices().iter().filter(|d| d.origin == DeviceOrigin::Detected).count();
        self.engine.log(LogLevel::Info, format!("Scan finished: {found} device(s) detected across Razer, Logitech and RedDragon (read-only)."));
    }

    /// Live hotplug handler. Called when the Windows device watch reports a device-interface
    /// change (or from the fallback poll when the watch is not armed). Re-enumerates HID
    /// interfaces read-only, rebuilds the device list without a restart, repairs selections,
    /// and reports which Razer device families arrived or left.
    pub fn hotplug_refresh(&mut self, trigger: &str) {
        let brand_ifaces = |ifaces: &[HidInterface]| -> Vec<(u16, u16, String)> {
            ifaces
                .iter()
                .filter(|i| driver::brands::is_supported_vendor(i.vendor_id))
                .map(|i| (i.vendor_id, i.product_id, i.device_path.clone()))
                .collect()
        };
        let old_ifaces = brand_ifaces(&self.engine.interfaces);
        // SetupAPI returns no report-collection caps. Keep the caps already read for interfaces
        // that stay present, so a device-change event that changes nothing does not wipe them.
        let prior_ifaces = self.engine.interfaces.clone();
        let had_held_session = self.engine.k64_session_active();
        let before: Vec<(String, String)> = self
            .devices
            .iter()
            .filter(|d| d.origin == DeviceOrigin::Detected)
            .map(|d| (d.key.clone(), d.spec.name.clone()))
            .collect();
        if trigger == "periodic re-scan" {
            self.engine.scan_interfaces_silent();
        } else {
            self.engine.rescan_interfaces();
        }
        self.engine.preserve_interface_caps(&prior_ifaces);
        let new_ifaces = brand_ifaces(&self.engine.interfaces);
        if old_ifaces == new_ifaces {
            if trigger == "USB device event" {
                self.engine.log(
                    LogLevel::Info,
                    "Hotplug (USB device event): device-change event handled; no supported HID interface change.",
                );
            }
            return;
        }
        self.engine.describe_interfaces();
        self.rebuild_devices();
        let after: Vec<(String, String)> = self
            .devices
            .iter()
            .filter(|d| d.origin == DeviceOrigin::Detected)
            .map(|d| (d.key.clone(), d.spec.name.clone()))
            .collect();
        let added: Vec<&(String, String)> = after.iter().filter(|(k, _)| !before.iter().any(|(bk, _)| bk == k)).collect();
        let removed: Vec<&(String, String)> = before.iter().filter(|(k, _)| !after.iter().any(|(ak, _)| ak == k)).collect();
        let pid_of = |key: &str| key.strip_prefix("det-").unwrap_or(key).to_string();
        let held_closed = had_held_session && !self.engine.k64_session_active();
        for (key, name) in &removed {
            self.engine.log(
                LogLevel::Warn,
                format!(
                    "Hotplug ({trigger}): {name} (0x{}) detached. {}Device list refreshed without restart.",
                    pid_of(key),
                    if held_closed { "Held HID session closed and stream stopped safely. " } else { "" }
                ),
            );
        }
        for (key, name) in &added {
            self.engine.log(
                LogLevel::Info,
                format!(
                    "Hotplug ({trigger}): {name} (0x{}) attached. Device list refreshed without restart; re-reading device and restoring the active profile state.",
                    pid_of(key)
                ),
            );
        }
        // Physical replug: no user action. Re-read wired Kraken devices that arrived and restore
        // the app's own playback/THX state (never Windows volume/mute or microphone state).
        for (key, _) in &added {
            self.restore_wired_device_after_arrival(key, trigger);
        }
        if added.is_empty() && removed.is_empty() {
            self.engine.log(
                LogLevel::Info,
                format!("Hotplug ({trigger}): HID interface paths changed; device list refreshed."),
            );
            return;
        }
        let mut parts: Vec<String> = Vec::new();
        if !added.is_empty() {
            parts.push(format!(
                "attached: {}",
                added.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        if !removed.is_empty() {
            parts.push(format!(
                "detached: {}",
                removed.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        self.engine.log(LogLevel::Info, format!("Device change ({trigger}): {}.", parts.join("; ")));
        for (key, name) in &removed {
            self.device_connection_notice(name, Self::is_wireless_key(key), false);
        }
        for (key, name) in &added {
            self.device_connection_notice(name, Self::is_wireless_key(key), true);
        }
    }

    /// Re-read a wired Kraken device that just arrived on a real hotplug event and restore the
    /// active profile's own settings to it with no user action.
    fn restore_wired_device_after_arrival(&mut self, key: &str, trigger: &str) {
        let Some(dev) = self.device(key).cloned() else { return };
        if dev.spec.pid == 0x056C || driver::protocol::k64_wireless_flag(dev.spec.pid) == driver::protocol::K64_WIRELESS_FLAG {
            return;
        }
        if !k64_pid_supported(dev.spec.pid) {
            return;
        }
        self.engine.log(
            LogLevel::Info,
            format!("Hotplug restore ({trigger}) for {} (0x{:04X}): reading device info and applying the active profile state.", dev.spec.name, dev.spec.pid),
        );
        match self.query_info_key(key) {
            Ok(info) => {
                if let Some(d) = self.device_mut(key) {
                    d.firmware = Some(info.firmware);
                    d.serial = Some(info.serial.clone());
                    d.device_mode = Some(info.device_mode);
                }
                self.engine.log(LogLevel::Info, format!("Hotplug restore ({trigger}) {}: device re-read: firmware {}.{}.{}.{}, serial {}.", dev.spec.name, info.firmware.0, info.firmware.1, info.firmware.2, info.firmware.3, info.serial));
            }
            Err(err) => self.engine.log(LogLevel::Warn, format!("Hotplug restore ({trigger}) {}: device info read failed: {err}", dev.spec.name)),
        }
        let mut ok = true;
        if let Some(reason) = self.chroma_takeover_reason() {
            self.engine.log(LogLevel::Info, format!("Hotplug restore ({trigger}) {} [Lighting] skipped: {reason}", dev.spec.name));
        } else {
            match self.push_lighting_key_result(key) {
                Ok(msg) => self.engine.log(LogLevel::Info, format!("Hotplug restore ({trigger}) {} [Lighting] sent: {msg}", dev.spec.name)),
                Err(err) => {
                    ok = false;
                    self.engine.log(LogLevel::Warn, format!("Hotplug restore ({trigger}) {} [Lighting] failed: {err}", dev.spec.name));
                }
            }
        }
        match self.push_audio_auto_result(key) {
            Ok(msg) => self.engine.log(LogLevel::Info, format!("Hotplug restore ({trigger}) {} [Audio/THX] sent: {msg}", dev.spec.name)),
            Err(err) => {
                ok = false;
                self.engine.log(LogLevel::Warn, format!("Hotplug restore ({trigger}) {} [Audio/THX] failed: {err}", dev.spec.name));
            }
        }
        if ok {
            self.engine.log(LogLevel::Info, format!("{} reconnected: device re-read and playback/THX state restored automatically; Windows volume and microphone state were not changed.", dev.spec.name));
        } else {
            self.err(format!("{} reconnected: device re-read; profile restore reported one or more failures (see log).", dev.spec.name));
        }
    }

    pub fn open_device(&mut self, key: &str) {
        self.selected_device = Some(key.to_string());
        self.device_detail = true;
        self.device_tab = DeviceDetailTab::Lighting;
        self.power_synced_key.clear();
        self.power_pending = false;
        self.power_read_error = None;
        self.navigate(Page::Devices);
    }

    // -----------------------------------------------------------------------
    // Guarded push helpers
    // -----------------------------------------------------------------------

    pub fn push_lighting_key_result(&mut self, key: &str) -> Result<String, String> {
        if let Some(reason) = self.chroma_takeover_reason() {
            return Err(reason);
        }
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        let settings = self.data.settings_for_device(key, &dev.spec).clone();
        if matches!(dev.spec.brand, Brand::Logitech | Brand::RedDragon) {
            return self.push_brand_effect_result(key, &dev, &settings);
        }
        let iface = self.interface_for(key);
        self.engine
            .apply_lighting(&dev.spec, &settings, iface.as_ref(), &self.data)
            .map(|msg| format!("{}: {msg}", dev.spec.name))
    }

    /// Push the Chroma Effects target to a Logitech mouse or RedDragon keyboard through its
    /// verified brand lighting command. The device firmware has only a subset of the effect
    /// modes; the returned text names the real firmware mode sent and says plainly when an
    /// effect was sent as a base colour because the device has no mode for it.
    fn push_brand_effect_result(&mut self, key: &str, dev: &RuntimeDevice, settings: &DeviceSettings) -> Result<String, String> {
        if let Some(reason) = self.chroma_takeover_reason() {
            return Err(reason);
        }
        let spec = dev.spec.clone();
        if !spec.capabilities.lighting {
            return Err(format!("{} has no verified lighting control in this build.", spec.name));
        }
        if let Some(reason) = self.live_write_disable_reason(key, &spec) {
            return Err(reason);
        }
        let light = &settings.lighting;
        let fx = &light.effect;
        let off = !light.enabled || fx.kind == EffectKind::Off;
        let mut new_settings = settings.clone();
        match spec.brand {
            Brand::Logitech => {
                let Some(ld) = dev.brand_data.as_ref().and_then(|b| b.logitech.clone()) else {
                    return Err(format!("{} did not answer the Logitech HID++ protocol.", spec.name));
                };
                let Some(path) = dev.interface_path().map(|s| s.to_string()) else {
                    return Err("No live HID interface is selected for this device; nothing can be sent.".into());
                };
                if ld.lighting_zones.is_empty() {
                    return Err(format!("{} reported no 0x8070 lighting zones.", spec.name));
                }
                let (mapped, why) = if off {
                    (MouseZoneEffect::Off, "lights off".to_string())
                } else {
                    match fx.kind {
                        EffectKind::Static => (MouseZoneEffect::Static, "Solid".to_string()),
                        EffectKind::Breathing => (MouseZoneEffect::Breathing, "Breathing".to_string()),
                        EffectKind::Spectrum | EffectKind::Wheel => (MouseZoneEffect::Cycle, format!("{} sent as Cycle", fx.kind.label())),
                        other => (MouseZoneEffect::Static, format!("{} sent as a Solid base colour (this mouse has no {} firmware mode)", other.label(), other.label())),
                    }
                };
                if new_settings.logitech.zones.len() < ld.lighting_zones.len() {
                    new_settings.logitech.zones = ld.lighting_zones.iter().map(|z| z.current.clone().unwrap_or_default()).collect();
                }
                let mut msgs: Vec<String> = Vec::new();
                for (zi, z) in ld.lighting_zones.iter().enumerate() {
                    if zi >= new_settings.logitech.zones.len() {
                        continue;
                    }
                    let slot = &mut new_settings.logitech.zones[zi];
                    slot.effect = mapped;
                    slot.color = fx.params.color1;
                    slot.intensity = light.brightness.clamp(1, 100) as u8;
                    if slot.period_ms == 0 {
                        slot.period_ms = 8000;
                    }
                    msgs.push(crate::driver::brands::logitech_apply_zone(&path, &ld, z.index, slot)?);
                }
                if msgs.is_empty() {
                    return Err(format!("{} has no editable 0x8070 lighting zone.", spec.name));
                }
                let slot = self.data.settings_for_device(key, &spec);
                *slot = new_settings.clone();
                self.update_brand_cache_after_apply(key, &spec, &new_settings);
                self.auto_snapshots.insert(key.to_string(), new_settings);
                self.dirty();
                Ok(format!("{}: {}. {}", spec.name, why, msgs.join(" ")))
            }
            Brand::RedDragon => {
                let Some(rd) = dev.brand_data.as_ref().and_then(|b| b.reddragon.clone()) else {
                    return Err(format!("{} did not answer the RedDragon EVision protocol.", spec.name));
                };
                if !rd.evision {
                    return Err(format!("{} has no EVision lighting interface.", spec.name));
                }
                let Some(path) = dev.interfaces.get(rd.vendor_interface).cloned() else {
                    return Err("The EVision vendor interface path is not available.".into());
                };
                let (mode, why) = if off {
                    (6u8, "lights off (Normally on, brightness 0)".to_string())
                } else {
                    match fx.kind {
                        EffectKind::Static => (6u8, "Static sent as Normally on".to_string()),
                        EffectKind::Breathing => (5u8, "Breathing".to_string()),
                        EffectKind::Spectrum => (1u8, "Spectrum Cycling sent as Go with the stream".to_string()),
                        other => (6u8, format!("{} sent as a Normally on solid base colour (RedDragon EVision has no mode named {} here)", other.label(), other.label())),
                    }
                };
                new_settings.reddragon.mode = mode;
                new_settings.reddragon.color = fx.params.color1;
                new_settings.reddragon.brightness = if off {
                    0
                } else {
                    ((light.brightness as u32 * 4 + 99) / 100).clamp(1, 4) as u8
                };
                new_settings.reddragon.speed = (((2.0 - fx.params.speed) / 1.5) * 5.0).round().clamp(0.0, 5.0) as u8;
                new_settings.reddragon.direction = 0;
                new_settings.reddragon.multicolor = 0;
                let readback = crate::driver::brands::reddragon_write_header(&path, &new_settings.reddragon)?;
                let slot = self.data.settings_for_device(key, &spec);
                *slot = new_settings.clone();
                self.update_brand_cache_after_apply(key, &spec, &new_settings);
                self.auto_snapshots.insert(key.to_string(), new_settings);
                self.dirty();
                Ok(format!("{}: {}. {}", spec.name, why, readback))
            }
            _ => unreachable!("brand push is only used for Logitech and RedDragon"),
        }
    }

    pub fn push_lighting_key(&mut self, key: &str) {
        let dongle_spec = self.device(key).map(|d| d.spec.clone());
        match self.push_lighting_key_result(key) {
            Ok(msg) => self.ok(msg),
            Err(err) => {
                if let Some(spec) = dongle_spec.as_ref() {
                    if Self::is_dongle_no_link_error(spec, &err) {
                        self.note_dongle_pending(key, spec, "Lighting");
                        let waiting = self.dongle_waiting_settings(key, spec);
                        self.err(format!("0x056C has no linked headset. Waiting for a headset in the active profile: {waiting}. The queue sends them when the headset links."));
                        return;
                    }
                }
                self.err(err);
            }
        }
    }

    /// Playback-only apply used by the Sound and Enhancement pages: playback HID commands and
    /// THX V3 render controls only. Microphone HID commands, THX capture controls, the wireless
    /// power saving timeout and both Windows endpoints are never touched, so a playback change
    /// cannot unmute the mic or trigger the headset/Windows "mic on" chime.
    pub fn push_audio_key_render_result(&mut self, key: &str) -> Result<String, String> {
        self.push_audio_key_result_scoped(key, false)
    }

    fn push_audio_key_result_scoped(&mut self, key: &str, include_mic: bool) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        if !crate::driver::k64_pid_supported(dev.spec.pid) {
            return Err("This model has no audio control protocol in this build.".into());
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let iface = self.interface_for(key);
        if self.data.settings.audio_guard {
            return Err(format!(
                "{}: Audio Guard is ON. Apply stopped: no HID audio commands were sent, THX V3 controls were not changed, and Windows volume/mute were not changed. Turn Audio Guard off in Settings to apply.",
                dev.spec.name
            ));
        }
        let hid_msg = if include_mic {
            self.engine.apply_kraken64_audio(&dev.spec, &audio, iface.as_ref(), &self.data)?
        } else {
            self.engine.apply_kraken64_audio_no_mic(&dev.spec, &audio, iface.as_ref(), &self.data)?
        };
        let mut parts = vec![hid_msg];
        if let Err(err) = self.apply_kraken_thx_and_speaker_eq(&dev.spec, &audio, iface.as_ref(), true, include_mic, &mut parts) {
            return Err(format!("{}: {} {err}", dev.spec.name, parts.join(" ")));
        }
        // Windows playback and microphone volume/mute are never written here: Apply writes only
        // the HID/THX setting it is for. Only the volume slider and mute controls write Windows
        // endpoints (apply_windows_playback_levels / apply_windows_capture_levels).
        parts.push(if cfg!(windows) { "Windows playback and microphone volume/mute were not changed (only the volume and mute controls write Windows endpoints)." } else { "Playback and microphone volume/mute were not changed (only the volume and mute controls write the PulseAudio/PipeWire endpoints)." }.into());
        Ok(format!("{}: {}", dev.spec.name, parts.join(" ")))
    }

    /// THX V3 render and/or capture controls plus HID 0x9E/0x1E firmware speaker EQ status sync
    /// for Kraken V4 base models. Used by playback Apply, microphone-only Apply, the Demo THX
    /// switch, automatic restore, profile load and Driver Lab audio apply. With
    /// `include_render = false` no render setter runs and the HID speaker EQ status is not sent;
    /// with `include_mic = false` no capture setter runs.
    fn apply_kraken_thx_and_speaker_eq(
        &mut self,
        spec: &crate::core::DeviceSpec,
        audio: &crate::core::model::AudioSettings,
        iface: Option<&crate::driver::HidInterface>,
        include_render: bool,
        include_mic: bool,
        parts: &mut Vec<String>,
    ) -> Result<(), String> {
        if !crate::driver::thx::thx_supported_pid(spec.pid) {
            return Ok(());
        }
        if !crate::driver::thx::thx_available() {
            parts.push("THX V3 audio processing needs the Windows THX library and is not available on Linux; the headset HID settings were applied without THX.".into());
            return Ok(());
        }
        let simulated = self.engine.safety.mode() == driver::EngineMode::Simulated;
        if simulated {
            parts.push(match (include_render, include_mic) {
                (true, true) => "THX V3 native API controls simulated without hardware access.".into(),
                (true, false) => "THX V3 playback controls simulated without hardware access; microphone controls were not changed.".into(),
                _ => "THX V3 microphone controls simulated without hardware access; playback controls were not changed.".into(),
            });
            if !include_render {
                parts.push("Firmware speaker EQ status (HID 0x9E/0x1E) was not changed.".into());
            }
            return Ok(());
        }
        if include_render {
            // The THX DLL rejects SetRenderSpatialProcessing(true) while the headset firmware
            // speaker EQ status (HID 0x1E) is on. Clear and verify it first, as Razer Synapse does.
            if audio.spatial_audio {
                if let Err(err) = self.engine.set_kraken64_speaker_eq_status(spec, false, iface, &self.data) {
                    return Err(format!("Firmware speaker EQ status pre-clear (HID 0x9E/0x1E) failed: {err}"));
                }
            }
        }
        let applied = match (include_render, include_mic) {
            (true, true) => crate::driver::thx::apply_kraken_thx(spec.pid, audio),
            (true, false) => crate::driver::thx::apply_kraken_thx_render_only(spec.pid, audio),
            (false, true) => crate::driver::thx::apply_kraken_thx_capture_only(spec.pid, audio),
            (false, false) => return Ok(()),
        };
        match applied {
            Ok(msg) => {
                self.engine.log(LogLevel::Info, format!("{}: {msg}", spec.name));
                parts.push(msg);
            }
            Err(err) => {
                self.engine.log(LogLevel::Warn, format!("{}: THX V3 native API write failed: {err}", spec.name));
                return Err(format!("THX V3 native API failed: {err}"));
            }
        }
        if !include_render {
            parts.push("Firmware speaker EQ status (HID 0x9E/0x1E) was not changed.".into());
            return Ok(());
        }
        match self.engine.set_kraken64_speaker_eq_status(spec, !audio.spatial_audio, iface, &self.data) {
            Ok(msg) => {
                self.engine.log(LogLevel::Info, format!("{}: {msg}", spec.name));
                parts.push(msg);
                Ok(())
            }
            Err(err) => Err(format!("Firmware speaker EQ status (HID 0x9E/0x1E) failed: {err}")),
        }
    }

    /// Automatic audio restore for dongle link and hotplug: playback HID commands, THX render
    /// controls and HID 0x9E/0x1E sync only. Microphone HID settings, THX capture controls and
    /// both Windows audio endpoints (including capture mute/volume) are never touched.
    pub fn push_audio_auto_result(&mut self, key: &str) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        if !k64_pid_supported(dev.spec.pid) {
            return Err("This model has no audio control protocol in this build.".into());
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let iface = self.interface_for(key);
        if self.data.settings.audio_guard {
            return Err(format!(
                "{}: Audio Guard is ON. Automatic audio restore stopped: no HID audio commands were sent, THX V3 controls were not changed, and Windows volume/mute were not changed.",
                dev.spec.name
            ));
        }
        let hid_msg = self
            .engine
            .apply_kraken64_audio_no_mic(&dev.spec, &audio, iface.as_ref(), &self.data)?;
        let mut parts = vec![hid_msg];
        if let Err(err) = self.apply_kraken_thx_and_speaker_eq(&dev.spec, &audio, iface.as_ref(), true, false, &mut parts) {
            return Err(format!("{}: {} {err}", dev.spec.name, parts.join(" ")));
        }
        Ok(format!("{}: {} Microphone settings and Windows endpoints were not changed.", dev.spec.name, parts.join(" ")))
    }

    /// Apply Kraken V4 audio to the headset only: HID audio commands, THX V3 render/capture
    /// controls and HID 0x9E/0x1E firmware speaker EQ sync. Windows volume and mute endpoints
    /// are never written here: loading a profile must not change Windows audio levels outside
    /// the Audio tab's Apply to headset / Read Windows levels buttons.
    pub fn push_audio_hid_only_result(&mut self, key: &str) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        if !k64_pid_supported(dev.spec.pid) {
            return Err("This model has no audio control protocol in this build.".into());
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let iface = self.interface_for(key);
        if self.data.settings.audio_guard {
            return Err(format!(
                "{}: Audio Guard is ON. Apply stopped: no HID audio commands were sent and THX V3 controls were not changed.",
                dev.spec.name
            ));
        }
        let hid_msg = self
            .engine
            .apply_kraken64_audio(&dev.spec, &audio, iface.as_ref(), &self.data)?;
        let mut parts = vec![hid_msg];
        if let Err(err) = self.apply_kraken_thx_and_speaker_eq(&dev.spec, &audio, iface.as_ref(), true, true, &mut parts) {
            return Err(format!("{}: {} {err}", dev.spec.name, parts.join(" ")));
        }
        Ok(format!(
            "{}: {} Windows volume and mute were not changed: profile load and Driver Lab send the headset HID audio commands and THX V3 controls only (use the volume slider on the Devices Sound tab, or the microphone slider and mute on the Devices Mic tab, to change Windows levels).",
            dev.spec.name, parts.join(" ")
        ))
    }

    /// Apply a profile's Kraken V4 audio settings to the headset (HID + THX V3), then also
    /// restore the profile's Windows playback/microphone volume and mute with endpoint
    /// read-back. The endpoint write is skipped with the guard reason when Audio Guard is ON or
    /// a game/fullscreen process pauses endpoint writes; HID and THX controls still apply.
    pub fn push_audio_profile_result(&mut self, key: &str) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        if !k64_pid_supported(dev.spec.pid) {
            return Err("This model has no audio control protocol in this build.".into());
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let iface = self.interface_for(key);
        if self.data.settings.audio_guard {
            return Err(format!(
                "{}: Audio Guard is ON. Profile audio apply stopped: no HID audio commands were sent, THX V3 controls were not changed, and Windows volume/mute were not changed. Turn Audio Guard off in Settings to apply.",
                dev.spec.name
            ));
        }
        let hid_msg = self
            .engine
            .apply_kraken64_audio(&dev.spec, &audio, iface.as_ref(), &self.data)?;
        let mut parts = vec![hid_msg];
        if let Err(err) = self.apply_kraken_thx_and_speaker_eq(&dev.spec, &audio, iface.as_ref(), true, true, &mut parts) {
            return Err(format!("{}: {} {err}", dev.spec.name, parts.join(" ")));
        }
        parts.push("Windows playback volume, mute and microphone level were not changed: only the volume sliders and mute controls on the Sound and Mic tabs write Windows levels.".into());
        Ok(format!("{}: {}", dev.spec.name, parts.join(" ")))
    }

    /// Write only the Windows playback endpoint (volume and mute) from the saved profile value.
    /// Called only when the user changes the playback volume slider or Mute playback toggle.
    pub fn apply_windows_playback_levels(&mut self, key: &str) {
        self.apply_windows_levels(key, false);
    }

    /// Write only the Windows capture endpoint (microphone volume and mute) from the saved
    /// profile value. Called only when the user changes the microphone volume or mute control.
    pub fn apply_windows_capture_levels(&mut self, key: &str) {
        self.apply_windows_levels(key, true);
    }

    fn apply_windows_levels(&mut self, key: &str, capture: bool) {
        let Some(dev) = self.device(key).cloned() else { return };
        if !crate::driver::audio_endpoints::endpoint_pid_supported(dev.spec.pid) {
            return;
        }
        if let Some(reason) = self.engine.audio_endpoint_block(&self.data) {
            let msg = format!(
                "{}: Windows {} level was not written: {reason}",
                dev.spec.name,
                if capture { "microphone" } else { "playback" }
            );
            self.engine.log(LogLevel::Warn, msg.clone());
            self.audio_status = Some((key.to_string(), false, msg.clone()));
            self.info(msg);
            return;
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let result = if capture {
            crate::driver::audio_endpoints::apply_kraken_capture(dev.spec.pid, audio.mic_volume, audio.mic_muted)
        } else {
            crate::driver::audio_endpoints::apply_kraken_render(dev.spec.pid, audio.master_volume, audio.master_muted)
        };
        match result {
            Ok(msg) => {
                self.engine.log(LogLevel::Info, format!("{}: {msg}", dev.spec.name));
                self.audio_status = Some((key.to_string(), true, msg.clone()));
                self.ok(format!("{}: {msg}", dev.spec.name));
            }
            Err(err) => {
                self.engine.log(LogLevel::Warn, format!("{}: Windows audio endpoint write failed: {err}", dev.spec.name));
                self.audio_status = Some((key.to_string(), false, err.clone()));
                self.err(err);
            }
        }
    }

    /// Playback-only apply, used by the Sound and Enhancement pages. Never touches microphone
    /// HID commands, THX capture controls, the wireless power saving timeout or the Windows
    /// capture endpoint.
    pub fn push_audio_key_render(&mut self, key: &str) {
        self.push_audio_key_scoped(key, false);
    }

    fn push_audio_key_scoped(&mut self, key: &str, include_mic: bool) {
        let result = self.push_audio_key_result_scoped(key, include_mic);
        self.finish_audio_apply(key, result, include_mic);
    }

    /// Shared status/toast/dongle-pending handling for the playback Apply and microphone-only
    /// Apply buttons. On an unlinked 0x056C dongle the message says exactly what the queue
    /// sends: lighting and playback Audio/THX, never microphone settings or the timeout.
    fn finish_audio_apply(&mut self, key: &str, result: Result<String, String>, mic_only: bool) {
        let endpoint_paused = self
            .device(key)
            .map(|d| crate::driver::audio_endpoints::endpoint_pid_supported(d.spec.pid))
            .unwrap_or(false)
            && self.engine.audio_endpoint_block(&self.data).is_some();
        match result {
            Ok(msg) => {
                self.audio_status = Some((key.to_string(), true, msg.clone()));
                if endpoint_paused {
                    self.toast(ToastKind::Info, msg);
                } else {
                    self.toast(ToastKind::Success, msg);
                }
            }
            Err(err) => {
                let dongle_spec = self.device(key).map(|d| d.spec.clone());
                if let Some(spec) = dongle_spec.as_ref() {
                    if Self::is_dongle_no_link_error(spec, &err) {
                        self.note_dongle_pending(key, spec, "Audio/THX");
                        let waiting = self.dongle_waiting_settings(key, spec);
                        let msg = if mic_only {
                            format!("0x056C has no linked headset. Microphone settings stayed saved in the active profile; they are not queued. When the headset links, the queue sends playback Audio/THX ({waiting}); then use the MIC tab controls to send the microphone settings.")
                        } else {
                            format!("0x056C has no linked headset. Playback Audio/THX settings are saved in the active profile and waiting for a headset: {waiting}. The queue sends lighting and playback Audio/THX when the headset links; microphone settings and the wireless timeout are not queued.")
                        };
                        self.audio_status = Some((key.to_string(), false, msg.clone()));
                        self.err(msg);
                        return;
                    }
                }
                self.audio_status = Some((key.to_string(), false, err.clone()));
                self.err(err);
            }
        }
    }

    /// Microphone-only apply used by the Mic tab Apply button: HID mic EQ, sidetone and headset
    /// mic mute plus THX V3 capture controls only. Playback EQ, game/chat balance, THX render
    /// controls, HID 0x9E speaker EQ status, the wireless power saving timeout and both Windows
    /// endpoints are never touched.
    pub fn push_audio_key_mic_result(&mut self, key: &str) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        if !crate::driver::k64_pid_supported(dev.spec.pid) {
            return Err("This model has no audio control protocol in this build.".into());
        }
        let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
        let iface = self.interface_for(key);
        if self.data.settings.audio_guard {
            return Err(format!(
                "{}: Audio Guard is ON. Apply stopped: no HID audio commands were sent, THX V3 controls were not changed, and Windows volume/mute were not changed. Turn Audio Guard off in Settings to apply.",
                dev.spec.name
            ));
        }
        let hid_msg = self.engine.apply_kraken64_audio_mic_only(&dev.spec, &audio, iface.as_ref(), &self.data)?;
        let mut parts = vec![hid_msg];
        if let Err(err) = self.apply_kraken_thx_and_speaker_eq(&dev.spec, &audio, iface.as_ref(), false, true, &mut parts) {
            return Err(format!("{}: {} {err}", dev.spec.name, parts.join(" ")));
        }
        parts.push("Playback EQ, game/chat balance, THX render controls, HID 0x9E speaker EQ status, the wireless power saving timeout and Windows playback audio were not changed.".into());
        parts.push("Windows microphone volume/mute were not changed (only the microphone volume and mute controls write the capture endpoint).".into());
        Ok(format!("{}: {}", dev.spec.name, parts.join(" ")))
    }

    /// Microphone-only apply with the same status and toast handling as the other Apply buttons.
    pub fn push_audio_key_mic(&mut self, key: &str) {
        let result = self.push_audio_key_mic_result(key);
        self.finish_audio_apply(key, result, true);
    }

    /// Write only THX Spatial Audio (SetRenderSpatialProcessing) plus the linked HID 0x9E/0x1E
    /// firmware speaker EQ status pre-clear and sync, then read it back. Bass boost, sound
    /// normalization, voice clarity, EQ, game/chat balance, microphone settings, the wireless
    /// power saving timeout and Windows volume/mute are not touched. Used by the Demo STEREO /
    /// THX SPATIAL AUDIO switch.
    pub fn push_thx_render_key(&mut self, key: &str) {
        let result = (|| -> Result<String, String> {
            let Some(dev) = self.device(key).cloned() else {
                return Err("Device no longer exists.".into());
            };
            if !crate::driver::k64_pid_supported(dev.spec.pid) {
                return Err("This model has no Kraken audio control protocol in this build.".into());
            }
            if !crate::driver::thx::thx_supported_pid(dev.spec.pid) {
                return Err(format!("{}: THX Spatial Audio is not available on this model.", dev.spec.name));
            }
            if self.data.settings.audio_guard {
                return Err(format!(
                    "{}: Audio Guard is ON. The THX Spatial Audio switch was not applied. Turn Audio Guard off in Settings.",
                    dev.spec.name
                ));
            }
            let audio = self.data.settings_for_device(key, &dev.spec).clone().audio;
            let iface = self.interface_for(key);
            let mut parts: Vec<String> = Vec::new();
            if self.engine.safety.mode() == driver::EngineMode::Simulated {
                parts.push("THX Spatial Audio control simulated without hardware access; other THX render controls, microphone settings, EQ, game/chat balance, HID 0x9E/0x1E and Windows volume/mute were not changed.".into());
                return Ok(format!("{}: {}", dev.spec.name, parts.join(" ")));
            }
            // Clear the firmware speaker EQ status before turning THX Spatial Audio on, then
            // set it inverse to THX, as Razer Synapse does. Only Save + GET 0x1E are used here.
            if audio.spatial_audio {
                if let Err(err) = self.engine.set_kraken64_speaker_eq_status(&dev.spec, false, iface.as_ref(), &self.data) {
                    return Err(format!("Firmware speaker EQ status pre-clear (HID 0x9E/0x1E) failed: {err}"));
                }
            }
            match crate::driver::thx::apply_kraken_thx_spatial_only(dev.spec.pid, &audio) {
                Ok(msg) => {
                    self.engine.log(LogLevel::Info, format!("{}: {msg}", dev.spec.name));
                    parts.push(msg);
                }
                Err(err) => {
                    self.engine.log(LogLevel::Warn, format!("{}: THX V3 spatial write failed: {err}", dev.spec.name));
                    return Err(format!("THX V3 native API failed: {err}"));
                }
            }
            match self.engine.set_kraken64_speaker_eq_status(&dev.spec, !audio.spatial_audio, iface.as_ref(), &self.data) {
                Ok(msg) => {
                    self.engine.log(LogLevel::Info, format!("{}: {msg}", dev.spec.name));
                    parts.push(msg);
                }
                Err(err) => return Err(format!("Firmware speaker EQ status (HID 0x9E/0x1E) failed: {err}")),
            }
            parts.push("EQ, game/chat balance, bass boost, sound normalization, voice clarity, microphone settings, the wireless power saving timeout and Windows volume/mute were not changed.".into());
            Ok(format!("{}: {}", dev.spec.name, parts.join(" ")))
        })();
        match result {
            Ok(msg) => {
                self.engine.log(LogLevel::Info, msg.clone());
                self.audio_status = Some((key.to_string(), true, msg.clone()));
                self.ok(msg);
            }
            Err(err) => {
                self.audio_status = Some((key.to_string(), false, err.clone()));
                self.err(err);
            }
        }
    }

    /// Read the wireless power saving timeout with GET 0x2C (read-only) and copy the value the
    /// headset reports into this device's saved settings. Called when the Power tab opens or is
    /// opened again. No SET command and no other value is touched. If the read fails (Audio
    /// Guard on, game pause, no linked headset) the saved value stays shown and the reason is
    /// logged; no error toast is raised just for opening the tab.
    pub fn sync_wireless_timeout_key(&mut self, key: &str) -> Result<(), String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        if !k64_pid_supported(dev.spec.pid) {
            return Err("This model has no wireless power saving timeout command.".into());
        }
        if self.data.settings.audio_guard {
            self.engine.log(LogLevel::Info, format!("{}: wireless power saving timeout read skipped: Audio Guard is ON.", dev.spec.name));
            return Err("Audio Guard is ON; the timeout was not read from the headset.".into());
        }
        let iface = self.interface_for(key);
        match self.engine.read_kraken64_wireless_timeout(&dev.spec, iface.as_ref(), &self.data) {
            Ok(m) => {
                let slot = self.data.settings_for_device(key, &dev.spec);
                if slot.audio.wireless_timeout_min != m {
                    slot.audio.wireless_timeout_min = m;
                    self.dirty();
                }
                let text = if m == 0 { "off".to_string() } else { format!("{m} min") };
                self.engine.log(LogLevel::Info, format!("{}: Power tab shows the headset value: wireless power saving timeout {text} (GET 0x2C).", dev.spec.name));
                Ok(())
            }
            Err(err) => {
                self.engine.log(
                    LogLevel::Info,
                    format!("{}: wireless power saving timeout was not read ({err}); the saved value stays shown.", dev.spec.name),
                );
                Err(err)
            }
        }
    }

    /// Send the wireless power saving timeout with SET 0xAC (status 0x02 accepted) and verify it
    /// with a GET 0x2C read-back on the wired 0x056B link and through the 0x056C dongle. On
    /// success the saved value is the verified value. On failure the saved value is reset to
    /// the value read from the headset with GET 0x2C, or to `previous` if that read also fails,
    /// so the slider never keeps a value the device did not take. Returns the value now saved.
    pub fn push_wireless_timeout_key(&mut self, key: &str, previous: u8) -> u8 {
        let Some(dev) = self.device(key).cloned() else { return previous };
        if !k64_pid_supported(dev.spec.pid) {
            self.err("This model has no Kraken 64-byte audio protocol.");
            return previous;
        }
        let minutes = self.data.settings_for_device(key, &dev.spec).audio.wireless_timeout_min;
        let result = (|| -> Result<(String, u8), String> {
            if self.data.settings.audio_guard {
                return Err(format!(
                    "{}: Audio Guard is ON. The wireless power saving timeout was not sent. Turn Audio Guard off in Settings to change it.",
                    dev.spec.name
                ));
            }
            let iface = self.interface_for(key);
            let msg = self
                .engine
                .set_kraken64_wireless_timeout(&dev.spec, minutes, iface.as_ref(), &self.data)?;
            let verified = if minutes == 0 { 0 } else { minutes.clamp(15, 60) };
            Ok((msg, verified))
        })();
        match result {
            Ok((msg, verified)) => {
                let slot = self.data.settings_for_device(key, &dev.spec);
                slot.audio.wireless_timeout_min = verified;
                self.dirty();
                let full = format!("{}: {msg}", dev.spec.name);
                self.engine.log(LogLevel::Info, full.clone());
                self.audio_status = Some((key.to_string(), true, full.clone()));
                self.ok(full);
                verified
            }
            Err(err) => {
                let mut msg = err;
                // Read back the real value so the control shows what the headset has. If the
                // read is also blocked or fails, fall back to the last confirmed value.
                let reset = if self.data.settings.audio_guard {
                    previous
                } else {
                    let iface = self.interface_for(key);
                    match self.engine.read_kraken64_wireless_timeout(&dev.spec, iface.as_ref(), &self.data) {
                        Ok(real) => real,
                        Err(_) => previous,
                    }
                };
                let slot = self.data.settings_for_device(key, &dev.spec);
                slot.audio.wireless_timeout_min = reset;
                self.dirty();
                let label = if reset == 0 { "off".to_string() } else { format!("{reset} min") };
                msg.push_str(&format!(" The control was reset to {label}."));
                let full = format!("{}: {msg}", dev.spec.name);
                self.engine.log(LogLevel::Warn, full.clone());
                self.audio_status = Some((key.to_string(), false, full.clone()));
                self.err(full);
                reset
            }
        }
    }

    /// Read headset audio and microphone values with GET queries only and copy the answered
    /// values into this device's settings. No SET command and no Windows endpoint is touched.
    /// The wireless power saving timeout is refreshed from GET 0x2C with the other values.
    pub fn read_audio_hid_key(&mut self, key: &str) {
        let result = (|| -> Result<String, String> {
            let Some(dev) = self.device(key).cloned() else {
                return Err("Device no longer exists.".into());
            };
            if !k64_pid_supported(dev.spec.pid) {
                return Err("This model has no Kraken 64-byte audio protocol.".into());
            }
            if self.data.settings.audio_guard {
                return Err("Audio Guard is ON. Read stopped: no HID audio query was sent. Turn Audio Guard off in Settings to read headset values.".into());
            }
            let iface = self.interface_for(key);
            let rb = self.engine.read_kraken64_audio(&dev.spec, iface.as_ref(), &self.data)?;
            let simulated = self.engine.safety.mode() == driver::EngineMode::Simulated;
            let thx_read = if crate::driver::thx::thx_supported_pid(dev.spec.pid) && !simulated {
                Some(crate::driver::thx::read_kraken_thx(dev.spec.pid))
            } else {
                None
            };
            let slot = self.data.settings_for_device(key, &dev.spec);
            let a = &mut slot.audio;
            if let Some(raw) = rb.eq_preset {
                a.eq_preset = match raw {
                    0x07 => EqPreset::Game,
                    0x08 => EqPreset::Music,
                    0x09 => EqPreset::Movie,
                    0xFF => EqPreset::Custom,
                    _ => a.eq_preset,
                };
            }
            if let Some(bands) = rb.eq_bands {
                a.eq_bands = bands;
            }
            if let Some(raw) = rb.mic_eq_preset {
                a.mic_eq_mode = match raw {
                    0x01 => MicEqMode::MicBoost,
                    0x02 => MicEqMode::Broadcast,
                    0x03 => MicEqMode::Conference,
                    _ => a.mic_eq_mode,
                };
            }
            if let Some(muted) = rb.mic_mute {
                a.mic_muted_hw = muted;
            }
            if let Some(on) = rb.sidetone_enabled {
                a.mic_sidetone = on;
            }
            if let Some(level) = rb.sidetone_level {
                a.mic_sidetone_level = ((level as u16 * 100 + 7) / 15).min(100) as u8;
            }
            if let Some(balance) = rb.game_chat {
                a.game_chat_hw = balance;
            }
            if let Some(timeout) = rb.wireless_timeout {
                a.wireless_timeout_min = timeout;
            }
            let mut thx_note = String::new();
            let mut thx_error: Option<String> = None;
            match thx_read {
                Some(Ok(state)) => {
                    a.spatial_audio = state.spatial_enabled;
                    a.bass_boost = state.render_bass_boost_enabled;
                    a.bass_boost_level = state.render_bass_boost_level.clamp(0, 100) as u8;
                    a.sound_normalization = state.render_normalization_enabled;
                    a.sound_normalization_level = state.render_normalization_level.clamp(0, 100) as u8;
                    a.voice_clarity = state.render_voice_clarity_enabled;
                    a.voice_clarity_level = state.render_voice_clarity_level.clamp(0, 100) as u8;
                    a.mic_voice_clarity = state.mic_voice_clarity_enabled;
                    a.mic_voice_clarity_level = state.mic_voice_clarity_level.clamp(0, 100) as u8;
                    a.mic_highpass_filter = state.mic_highpass_enabled;
                    a.mic_highpass_hz = state.mic_highpass_hz.round().clamp(20.0, 400.0) as u16;
                    a.mic_preview = state.mic_preview_enabled;
                    a.mic_ambient_noise_reduction = state.noise_reduction_enabled;
                    a.mic_anr_level = state.noise_reduction_ui();
                    a.mic_volume_normalization = state.normalization_enabled;
                    a.mic_volume_normalization_level = state.normalization_ui();
                    a.mic_sensitivity_enabled = state.voice_gate_enabled;
                    a.mic_sensitivity = state.sensitivity();
                    thx_note = format!(" {}", state.summary());
                }
                Some(Err(err)) => {
                    thx_note = format!(" THX V3 native API read failed: {err}");
                    thx_error = Some(err);
                }
                None => {
                    if crate::driver::thx::thx_supported_pid(dev.spec.pid) {
                        thx_note = " THX V3 native API read simulated without hardware access.".into();
                    }
                }
            }
            a.clamp();
            self.dirty();
            let msg = format!("{}: Headset read (GET only, no value written): {}.{}", dev.spec.name, rb.summary(), thx_note);
            if let Some(err) = thx_error {
                self.engine.log(LogLevel::Warn, format!("{}: THX V3 native API read failed: {err}", dev.spec.name));
                return Err(format!(
                    "{}: HID audio values were read and saved, but the THX V3 native API read failed: {err}. THX controls were not updated; nothing was written to the headset.",
                    dev.spec.name
                ));
            }
            self.engine.log(LogLevel::Info, msg.clone());
            Ok(msg)
        })();
        match result {
            Ok(msg) => {
                self.audio_status = Some((key.to_string(), true, msg.clone()));
                self.ok(msg);
            }
            Err(err) => {
                self.audio_status = Some((key.to_string(), false, err.clone()));
                self.err(err);
            }
        }
    }

    /// Read Windows playback/microphone volume and mute for the connected Kraken V4 endpoint.
    pub fn read_audio_endpoints_key(&mut self, key: &str) {
        let result = (|| -> Result<String, String> {
            let Some(dev) = self.device(key).cloned() else {
                return Err("Device no longer exists.".into());
            };
            if !crate::driver::audio_endpoints::endpoint_pid_supported(dev.spec.pid) {
                return Err("This model has no Windows endpoint mapping in this build.".into());
            }
            if let Some(reason) = self.engine.audio_endpoint_block(&self.data) {
                if self.data.settings.audio_guard {
                    return Err("Audio Guard is ON. Read stopped: Windows audio endpoints were not opened or read. Turn Audio Guard off in Settings to read Windows levels.".into());
                }
                return Err(format!("Read stopped: Windows audio endpoints were not opened or read. {reason}"));
            }
            let info = crate::driver::audio_endpoints::read_kraken(dev.spec.pid)?;
            let slot = self.data.settings_for_device(key, &dev.spec);
            if info.render_found {
                slot.audio.master_volume = info.render_volume;
                slot.audio.master_muted = info.render_muted;
            }
            if info.capture_found {
                slot.audio.mic_volume = info.capture_volume;
                slot.audio.mic_muted = info.capture_muted;
            }
            self.dirty();
            let msg = format!(
                "Windows audio read: playback {}%{} ({}{}), microphone {}%{} ({}{}).",
                info.render_volume,
                if info.render_muted { ", muted" } else { "" },
                info.render_name,
                if info.render_found { "" } else { "not found" },
                info.capture_volume,
                if info.capture_muted { ", muted" } else { "" },
                info.capture_name,
                if info.capture_found { "" } else { "not found" },
            );
            self.engine.log(LogLevel::Info, msg.clone());
            Ok(msg)
        })();
        match result {
            Ok(msg) => {
                self.audio_status = Some((key.to_string(), true, msg.clone()));
                self.ok(msg);
            }
            Err(err) => {
                self.audio_status = Some((key.to_string(), false, err.clone()));
                self.err(err);
            }
        }
    }

    pub fn push_performance_key_result(&mut self, key: &str) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        let settings = self.data.settings_for_device(key, &dev.spec).clone();
        let iface = self.interface_for(key);
        self.engine
            .apply_performance(&dev.spec, &settings, iface.as_ref(), &self.data)
            .map(|msg| format!("{}: {msg}", dev.spec.name))
    }

    pub fn push_performance_key(&mut self, key: &str) {
        match self.push_performance_key_result(key) {
            Ok(msg) => self.ok(msg),
            Err(err) => self.err(err),
        }
    }

    /// Read-only DPI query.
    pub fn read_dpi_key(&mut self, key: &str) -> Result<(u16, u16), String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        let iface = self.interface_for(key);
        self.engine.read_dpi(&dev.spec, iface.as_ref(), &self.data)
    }

    /// Read-only DPI stage query.
    pub fn read_dpi_stages_key(&mut self, key: &str) -> Result<(Vec<u32>, usize), String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        let iface = self.interface_for(key);
        self.engine.read_dpi_stages(&dev.spec, iface.as_ref(), &self.data)
    }

    /// Read-only polling-rate query.
    pub fn read_polling_rate_key(&mut self, key: &str) -> Result<u16, String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        let iface = self.interface_for(key);
        self.engine.read_polling_rate(&dev.spec, iface.as_ref(), &self.data)
    }

    /// Read-only firmware/serial/mode query.
    pub fn query_info_key(&mut self, key: &str) -> Result<crate::driver::DeviceInfo, String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        let iface = self.interface_for(key);
        self.engine.query_info(&dev.spec, iface.as_ref(), &self.data)
    }

    /// Read-only battery query.
    pub fn query_battery_key(&mut self, key: &str) -> Result<(u8, bool), String> {
        let Some(dev) = self.device(key).cloned() else { return Err("Device no longer exists.".into()) };
        let iface = self.interface_for(key);
        self.engine.query_battery(&dev.spec, iface.as_ref(), &self.data)
    }

    pub fn push_studio_key(&mut self, key: &str) {
        self.push_studio_key_at(key, 0.0);
    }

    /// Push the composite Studio frame rendered at `time` (the loop time) to a device.
    pub fn push_studio_key_at(&mut self, key: &str, time: f32) {
        let Some(dev) = self.device(key).cloned() else { return };
        let studio = self.data.studio.clone();
        let iface = self.interface_for(key);
        let result = self
            .engine
            .apply_studio_at(&dev.spec, &studio, time, iface.as_ref(), &self.data)
            .map(|msg| format!("{}: {msg}", dev.spec.name));
        match result {
            Ok(msg) => {
                self.studio_frames_pushed += 1;
                self.engine.log(
                    LogLevel::Info,
                    format!("Studio frame pushed ({} total, loop time {:.2} s): {msg}", self.studio_frames_pushed, time),
                );
                self.ok(msg);
            }
            Err(err) => self.err(err),
        }
    }

    /// Round 20: push one saved Studio effect to a device (Devices > Lighting tab, saved effects
    /// list). Uses the saved layers and the saved paint strokes at playback time 0.
    pub fn push_saved_scene_key(&mut self, key: &str, scene: &SavedScene) {
        let Some(dev) = self.device(key).cloned() else { return };
        if let Some(reason) = self.studio_push_disable_reason(key, &dev.spec) {
            self.err(format!("Saved Studio effect not sent: {reason}"));
            return;
        }
        let zones = dev.spec.mesh_zones().clamp(1, 15);
        let mut studio = crate::core::model::Studio {
            layers: Vec::new(),
            paint: Vec::new(),
            playback_start: scene.playback_start,
            playback_end: scene.playback_end,
            saved: Vec::new(),
        };
        scene.apply_to(&mut studio, zones);
        let iface = self.interface_for(key);
        match self.engine.apply_studio_at(&dev.spec, &studio, 0.0, iface.as_ref(), &self.data) {
            Ok(msg) => {
                let line = format!(
                    "Saved Studio effect '{}' pushed to {} ({} layers, {} painted LEDs): {msg}",
                    scene.name, dev.spec.name, scene.layers.len(), scene.painted_count()
                );
                self.engine.log(LogLevel::Info, line.clone());
                self.ok(line);
            }
            Err(err) => {
                self.engine.log(LogLevel::Warn, format!("Saved Studio effect '{}' not sent: {err}", scene.name));
                self.err(format!("Saved Studio effect '{}' not sent: {err}", scene.name));
            }
        }
    }

    pub fn push_colors_key_result(&mut self, key: &str, colors: &[Rgb]) -> Result<String, String> {
        let Some(dev) = self.device(key).cloned() else {
            return Err("Device no longer exists.".into());
        };
        let iface = self.interface_for(key);
        self.engine
            .apply_custom_colors(&dev.spec, colors, iface.as_ref(), &self.data)
            .map(|msg| format!("{}: {msg}", dev.spec.name))
    }

    pub fn push_colors_key(&mut self, key: &str, colors: &[Rgb]) {
        match self.push_colors_key_result(key, colors) {
            Ok(msg) => self.ok(msg),
            Err(err) => self.err(err),
        }
    }

    pub fn apply_effect_to_key(&mut self, key: &str, effect: EffectSpec) {
        let Some(dev) = self.device(key).cloned() else { return };
        {
            let settings = self.data.settings_for_device(key, &dev.spec);
            settings.lighting.enabled = true;
            settings.lighting.effect = effect;
        }
        self.dirty();
        self.push_lighting_key(key);
    }

    // -----------------------------------------------------------------------
    // Profile / process helpers
    // -----------------------------------------------------------------------

    /// Make a profile active and push its lighting. Returns (devices pushed, devices tried).
    pub fn activate_profile(&mut self, id: &str) -> (usize, usize) {
        if self.data.profile_index(id).is_none() {
            return (0, 0);
        }
        self.data.active_profile_id = id.to_string();
        self.profiles_selected = id.to_string();
        self.profile_new_app.clear();
        self.profile_reason = "Selected by hand from the top bar.".into();
        self.dirty();
        self.engine.log(LogLevel::Info, format!("Active profile switched to '{}'.", self.data.active_profile().name));
        self.rebuild_devices();
        self.push_active_profile_lighting()
    }

    /// Push the active profile's lighting to every detected lighting-capable Razer device.
    fn push_active_profile_lighting(&mut self) -> (usize, usize) {
        let keys: Vec<String> = self
            .devices
            .iter()
            .filter(|d| d.origin == DeviceOrigin::Detected && d.spec.capabilities.lighting && !d.interfaces.is_empty())
            .map(|d| d.key.clone())
            .collect();
        let mut pushed = 0usize;
        let total = keys.len();
        for key in keys {
            match self.push_lighting_key_result(&key) {
                Ok(msg) => {
                    pushed += 1;
                    self.engine.log(LogLevel::Info, format!("Profile lighting applied: {msg}"));
                }
                Err(err) => self.engine.log(LogLevel::Warn, format!("Profile lighting not applied: {err}")),
            }
        }
        (pushed, total)
    }

    /// Make a profile active and apply its saved per-device settings: lighting effect and
    /// brightness, DPI stages and polling rate, and audio settings. Only commands confirmed
    /// by the OpenRazer facts table (or the confirmed Kraken V4 64-byte protocol for
    /// 0x056B/0x056C) are sent. Every device and category gets a result line; skipped items
    /// state the reason, and a failure on one device does not stop the others.
    pub fn load_profile(&mut self, id: &str) -> Option<ApplyReport> {
        let idx = self.data.profile_index(id)?;
        let profile = self.data.profiles[idx].clone();
        self.data.active_profile_id = id.to_string();
        self.profiles_selected = id.to_string();
        self.profile_new_app.clear();
        self.dirty();
        self.engine.log(
            LogLevel::Info,
            format!(
                "Profile '{}' load started: confirmed commands only; skipped items are reported with their reason.",
                profile.name
            ),
        );
        self.rebuild_devices();

        let mut lines: Vec<ApplyLine> = Vec::new();
        // One entry per device key: the wired 0x056B and dongle 0x056C entries share a key,
        // so a profile load pushes and reports the merged headset once, not twice.
        let present: Vec<(String, DeviceSpec)> = self
            .listed_devices()
            .iter()
            .map(|d| (d.key.clone(), d.spec.clone()))
            .collect();

        for (key, spec) in &present {
            let Some(saved) = profile.device_settings.get(key) else {
                lines.push(ApplyLine::new(
                    &spec.name,
                    "Profile",
                    ApplyStatus::Skipped,
                    "no saved settings for this device in this profile; nothing was sent.",
                ));
                continue;
            };

            // --- Brand devices: apply the saved Logitech / RedDragon settings to real hardware ---
            if spec.brand == Brand::Logitech {
                let rt = self.listed_devices().into_iter().find(|d| d.key == *key);
                let ld = rt.as_ref().and_then(|d| d.brand_data.as_ref()).and_then(|b| b.logitech.clone());
                let path = rt.as_ref().and_then(|d| d.interface_path().map(|s| s.to_string()));
                let disabled = self.live_write_disable_reason(key, spec);
                let res: Result<(String, Vec<String>), String> = (|| {
                    if let Some(reason) = disabled {
                        return Err(reason);
                    }
                    let ld = ld.ok_or_else(|| "the mouse did not answer HID++ 2.0 feature discovery".to_string())?;
                    let path = path.ok_or_else(|| "no HID interface path for the mouse".to_string())?;
                    if saved.onboard_mode {
                        if !ld.onboard_usable {
                            return Err("onboard memory did not pass the read-only CRC check".into());
                        }
                        let msg = crate::driver::brands::logitech_apply_onboard(&path, &ld, saved, true)?;
                        let mut extra = Vec::new();
                        for (zi, z) in saved.logitech.zones.iter().enumerate() {
                            extra.push(crate::driver::brands::logitech_apply_zone(&path, &ld, zi as u8, z)?);
                        }
                        Ok((msg, extra))
                    } else {
                        let mut msgs = Vec::new();
                        msgs.push(crate::driver::brands::logitech_set_onboard_mode(&path, &ld, false)?);
                        if spec.capabilities.dpi {
                            msgs.push(crate::driver::brands::logitech_set_dpi(&path, &ld, saved.performance.current_dpi())?);
                        }
                        if !spec.capabilities.polling_rates.is_empty() {
                            msgs.push(crate::driver::brands::logitech_set_polling(&path, &ld, saved.performance.polling_rate)?);
                        }
                        for (zi, z) in saved.logitech.zones.iter().enumerate() {
                            msgs.push(crate::driver::brands::logitech_apply_zone(&path, &ld, zi as u8, z)?);
                        }
                        msgs.push("Software mode: button remaps stay in onboard profiles and were not written.".into());
                        Ok((msgs.join(" "), Vec::new()))
                    }
                })();
                match res {
                    Ok((msg, extra)) => {
                        self.update_brand_cache_after_apply(key, spec, saved);
                        lines.push(ApplyLine::new(&spec.name, "Logitech profile", ApplyStatus::Sent, msg));
                        for e in extra {
                            lines.push(ApplyLine::new(&spec.name, "Lighting zone", ApplyStatus::Sent, e));
                        }
                    }
                    Err(e) => lines.push(ApplyLine::new(&spec.name, "Logitech profile", ApplyStatus::Failed, e)),
                }
                continue;
            }
            if spec.brand == Brand::RedDragon {
                let rt = self.listed_devices().into_iter().find(|d| d.key == *key);
                let rd = rt.as_ref().and_then(|d| d.brand_data.as_ref()).and_then(|b| b.reddragon.clone());
                let vpath = rd.as_ref().and_then(|r| rt.as_ref().and_then(|d| d.interfaces.get(r.vendor_interface).cloned()));
                let led_path = rt.as_ref().and_then(|d| d.interface_path().map(|s| s.to_string()));
                let disabled = self.live_write_disable_reason(key, spec);
                let res: Result<String, String> = (|| {
                    if let Some(reason) = disabled {
                        return Err(reason);
                    }
                    let rd = rd.ok_or_else(|| "the keyboard did not answer the EVision vendor protocol".to_string())?;
                    let vpath = vpath.ok_or_else(|| "the EVision vendor interface path is not available".to_string())?;
                    let mut msgs = Vec::new();
                    let mut hs = saved.reddragon.clone();
                    if hs.keys.len() != crate::driver::brands::EVISION_LED_COUNT {
                        hs.keys = rd.keys.clone();
                    }
                    if hs.keys_table.len() != crate::driver::brands::EVISION_LED_COUNT {
                        hs.keys_table = rd.keys_table.clone();
                    }
                    if hs.base_keys.len() != crate::driver::brands::EVISION_LED_COUNT {
                        hs.base_keys = rd.keys_table.clone();
                    }
                    let curhdr = crate::driver::brands::reddragon_read_header(&vpath)?;
                    let want = [hs.mode, hs.brightness.min(5), hs.speed.min(5), hs.direction, hs.multicolor, hs.color[0], hs.color[1], hs.color[2]];
                    let header_changed = curhdr.len() < 8 || curhdr[..8] != want;
                    let mut header_done = false;
                    let keys = hs.keys.clone();
                    if keys.len() == crate::driver::brands::EVISION_LED_COUNT {
                        let cur = crate::driver::brands::reddragon_read_colors(&vpath)?;
                        if cur != keys {
                            let ch = crate::driver::brands::evision_changed_packets(&cur, &keys);
                            let bracket_header = if header_changed && hs.mode == 20 { Some(&hs) } else { None };
                            msgs.push(crate::driver::brands::reddragon_write_colors_bracket(&vpath, &keys, Some(&ch), bracket_header)?);
                            header_done = bracket_header.is_some();
                        }
                    }
                    let mut table = saved.reddragon.keys_table.clone();
                    if table.len() != crate::driver::brands::EVISION_LED_COUNT {
                        table = rd.keys_table.clone();
                    }
                    if table.len() == crate::driver::brands::EVISION_LED_COUNT {
                        let cur = crate::driver::brands::reddragon_read_key_table(&vpath)?;
                        let changed: Vec<(usize, [u8; 3])> = table
                            .iter()
                            .enumerate()
                            .filter(|(i, e)| cur.get(*i) != Some(*e))
                            .map(|(i, e)| (i, *e))
                            .collect();
                        if !changed.is_empty() {
                            msgs.push(crate::driver::brands::reddragon_write_key_entries(&vpath, &changed)?);
                        }
                    }
                    if header_changed && !header_done {
                        msgs.push(crate::driver::brands::reddragon_write_header(&vpath, &hs)?);
                    }
                    if spec.capabilities.standard_leds && saved.keyboard_leds != 0 {
                        if let Some(lp) = &led_path {
                            msgs.push(crate::driver::brands::write_standard_leds(lp, spec.vendor_id, saved.keyboard_leds)?);
                        }
                    }
                    Ok(if msgs.is_empty() {
                        format!("{} already matches the saved profile settings.", spec.name)
                    } else {
                        msgs.join(" ")
                    })
                })();
                match res {
                    Ok(msg) => {
                        self.update_brand_cache_after_apply(key, spec, saved);
                        lines.push(ApplyLine::new(&spec.name, "RedDragon profile", ApplyStatus::Sent, msg));
                    }
                    Err(e) => lines.push(ApplyLine::new(&spec.name, "RedDragon profile", ApplyStatus::Failed, e)),
                }
                continue;
            }

            // --- Lighting: effect and brightness ---
            let light = &saved.lighting;
            match lighting_facts_skip_reason(spec, &light.effect, light.enabled) {
                None => match self.push_lighting_key_result(key) {
                    Ok(msg) => {
                        lines.push(ApplyLine::new(&spec.name, "Lighting", ApplyStatus::Sent, msg));
                    }
                    Err(err) => {
                        if Self::is_dongle_no_link_error(spec, &err) {
                            self.note_dongle_pending(key, spec, "Lighting");
                            let waiting = self.dongle_waiting_settings(key, spec);
                            lines.push(ApplyLine::new(
                                &spec.name,
                                "Lighting",
                                ApplyStatus::Skipped,
                                format!("waiting for a linked headset; kept in the profile and queued: {waiting} ({err})"),
                            ));
                        } else {
                            lines.push(ApplyLine::new(&spec.name, "Lighting", ApplyStatus::Failed, err));
                        }
                    }
                },
                Some(reason) => {
                    let text = format!(
                        "'{}' at {}% not sent: {}",
                        light.effect.kind.label(),
                        light.brightness,
                        reason
                    );
                    lines.push(ApplyLine::new(&spec.name, "Lighting", ApplyStatus::Skipped, text));
                }
            }

            // --- Performance: DPI stages and polling rate ---
            let perf = &saved.performance;
            if k64_pid_supported(spec.pid) {
                lines.push(ApplyLine::new(
                    &spec.name,
                    "Performance",
                    ApplyStatus::Skipped,
                    "Kraken V4 has no confirmed DPI or polling-rate command; DPI stages and polling rate stay in the profile.",
                ));
            } else if is_keyboard_or_mouse(spec) {
                match device_facts(spec) {
                    None => lines.push(ApplyLine::new(
                        &spec.name,
                        "Performance",
                        ApplyStatus::Skipped,
                        "OpenRazer facts list no performance command for this model; DPI stages and polling rate stay in the profile.",
                    )),
                    Some(f) if !f.dpi && f.poll.is_none() => lines.push(ApplyLine::new(
                        &spec.name,
                        "Performance",
                        ApplyStatus::Skipped,
                        "OpenRazer lists no DPI or polling-rate command for this model; DPI stages and polling rate stay in the profile.",
                    )),
                    Some(f) => {
                        let bad_poll = if f.poll.is_some() && !f.poll_rates.contains(&perf.polling_rate) {
                            Some(f.poll_rates.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", "))
                        } else {
                            None
                        };
                        if let Some(rates) = bad_poll {
                            let text = format!(
                                "{} Hz is not a polling rate OpenRazer lists for this model (listed: {} Hz); DPI stages and polling rate were not sent.",
                                perf.polling_rate, rates
                            );
                            lines.push(ApplyLine::new(&spec.name, "Performance", ApplyStatus::Skipped, text));
                        } else {
                            match self.push_performance_key_result(key) {
                                Ok(mut msg) => {
                                    if f.dpi && !f.dpi_stages {
                                        msg.push_str(" DPI stages not sent: OpenRazer lists no DPI-stage command for this model; active DPI only.");
                                    }
                                    if f.poll.is_none() {
                                        msg.push_str(" Polling rate not sent: OpenRazer lists no polling-rate command for this model.");
                                    }
                                    if !f.dpi {
                                        msg.push_str(" DPI not sent: OpenRazer lists no DPI command for this model.");
                                    }
                                    lines.push(ApplyLine::new(&spec.name, "Performance", ApplyStatus::Sent, msg));
                                }
                                Err(err) => {
                                    lines.push(ApplyLine::new(&spec.name, "Performance", ApplyStatus::Failed, err));
                                }
                            }
                        }
                    }
                }
            } else {
                lines.push(ApplyLine::new(
                    &spec.name,
                    "Performance",
                    ApplyStatus::Skipped,
                    "no confirmed DPI or polling-rate command in OpenRazer facts for this model; performance settings stay in the profile.",
                ));
            }

            // --- Audio: HID + THX V3 + Windows endpoint volume/mute with read-back ---
            if k64_pid_supported(spec.pid) {
                match self.push_audio_profile_result(key) {
                    Ok(msg) => {
                        lines.push(ApplyLine::new(&spec.name, "Audio", ApplyStatus::Sent, msg));
                    }
                    Err(err) => {
                        if Self::is_dongle_no_link_error(spec, &err) {
                            self.note_dongle_pending(key, spec, "Audio/Mic/THX");
                            let waiting = self.dongle_waiting_settings(key, spec);
                            lines.push(ApplyLine::new(
                                &spec.name,
                                "Audio",
                                ApplyStatus::Skipped,
                                format!("waiting for a linked headset; kept in the profile and queued: {waiting} ({err})"),
                            ));
                        } else {
                            let status = if err.contains("Audio Guard is ON") || err.contains("no linked headset") {
                                ApplyStatus::Skipped
                            } else {
                                ApplyStatus::Failed
                            };
                            lines.push(ApplyLine::new(&spec.name, "Audio", status, err));
                        }
                    }
                }
            } else {
                lines.push(ApplyLine::new(
                    &spec.name,
                    "Audio",
                    ApplyStatus::Skipped,
                    "no confirmed audio control protocol in OpenRazer facts for this model; audio settings stay in the profile.",
                ));
            }
        }

        // Saved settings for devices that are not connected are listed as skipped.
        for key in profile.device_settings.keys() {
            if present.iter().any(|(k, _)| k == key) {
                continue;
            }
            lines.push(ApplyLine::new(
                &profile_device_name(key),
                "Profile",
                ApplyStatus::Skipped,
                format!("device is not connected; saved settings for '{key}' were not sent."),
            ));
        }

        for line in &lines {
            let (level, tag) = match line.status {
                ApplyStatus::Sent => (LogLevel::Info, "sent"),
                ApplyStatus::Skipped => (LogLevel::Info, "skipped"),
                ApplyStatus::Failed => (LogLevel::Warn, "failed"),
            };
            self.engine.log(
                level,
                format!(
                    "Profile '{}' load - {} [{}] {}: {}",
                    profile.name, line.device, line.category, tag, line.text
                ),
            );
        }
        let report = ApplyReport {
            title: format!("Profile '{}' loaded", profile.name),
            lines,
        };
        self.profile_report = Some(report.clone());
        Some(report)
    }

    /// Copy the active profile's current per-device settings for connected devices into
    /// another profile (for a newly created profile that should start from the current setup).
    pub fn copy_active_settings_into(&mut self, target_profile_id: &str) -> Result<usize, String> {
        if self.data.active_profile_id == target_profile_id {
            return Err("This profile is already active; device edits are saved into it directly.".into());
        }
        if self.data.profile_index(target_profile_id).is_none() {
            return Err("Profile not found.".into());
        }
        let keys: Vec<(String, DeviceSpec)> = self.devices.iter().map(|d| (d.key.clone(), d.spec.clone())).collect();
        if keys.is_empty() {
            return Err("No devices are present to copy settings from.".into());
        }
        let entries: Vec<(String, DeviceSettings)> = keys
            .iter()
            .map(|(key, spec)| (key.clone(), self.data.settings_for_device(key, spec).clone()))
            .collect();
        let count = entries.len();
        let target = self
            .data
            .profiles
            .iter_mut()
            .find(|p| p.id == target_profile_id)
            .ok_or_else(|| "Profile not found.".to_string())?;
        for (key, settings) in entries {
            target.device_settings.insert(key, settings);
        }
        self.dirty();
        Ok(count)
    }

    /// Chroma Sync: apply one effect (with on/off state and brightness) to every device that
    /// has a confirmed lighting command. Each device is pushed separately, and the result is
    /// recorded per device; a failure on one device does not stop the others.
    pub fn chroma_sync_apply(&mut self, effect: &EffectSpec, enabled: bool, brightness: u8) -> ApplyReport {
        // One entry per device key so a merged wired+dongle headset is pushed once.
        let devices: Vec<RuntimeDevice> = self.listed_devices();
        let mut lines: Vec<ApplyLine> = Vec::new();
        for dev in &devices {
            let confirmed = k64_pid_supported(dev.spec.pid)
                || (matches!(dev.spec.brand, Brand::Logitech | Brand::RedDragon) && dev.spec.capabilities.lighting)
                || (is_keyboard_or_mouse(&dev.spec)
                    && device_facts(&dev.spec).map(|f| f.lighting.is_some()).unwrap_or(false));
            if !confirmed {
                let text = "no confirmed lighting command in OpenRazer facts for this model; skipped.";
                self.engine.log(LogLevel::Info, format!("Chroma Sync skipped {}: {text}", dev.spec.name));
                lines.push(ApplyLine::new(&dev.spec.name, "Lighting", ApplyStatus::Skipped, text));
                continue;
            }
            // A confirmed lighting command exists, but the selected effect or the off state
            // may not be listed for this PID: report that as skipped (nothing is sent) with
            // the same wording as a profile load.
            if let Some(reason) = lighting_facts_skip_reason(&dev.spec, effect, enabled) {
                let text = format!("'{}' not sent: {}", effect.kind.label(), reason);
                self.engine.log(LogLevel::Info, format!("Chroma Sync skipped {}: {text}", dev.spec.name));
                lines.push(ApplyLine::new(&dev.spec.name, "Lighting", ApplyStatus::Skipped, text));
                continue;
            }
            {
                let settings = self.data.settings_for_device(&dev.key, &dev.spec);
                settings.lighting.enabled = enabled;
                settings.lighting.effect = effect.clone();
                settings.lighting.brightness = brightness;
            }
            self.dirty();
            match self.push_lighting_key_result(&dev.key) {
                Ok(msg) => {
                    self.engine.log(LogLevel::Info, format!("Chroma Sync sent: {msg}"));
                    lines.push(ApplyLine::new(&dev.spec.name, "Lighting", ApplyStatus::Sent, msg));
                }
                Err(err) => {
                    self.engine.log(LogLevel::Warn, format!("Chroma Sync failed for {}: {err}", dev.spec.name));
                    lines.push(ApplyLine::new(&dev.spec.name, "Lighting", ApplyStatus::Failed, err));
                }
            }
        }
        let report = ApplyReport {
            title: format!("Chroma Sync: {} at {}%", effect.kind.label(), brightness),
            lines,
        };
        self.chroma_sync_report = Some(report.clone());
        report
    }

    /// Automatic per-app profile switching. Uses the same read-only process snapshot as the
    /// fullscreen/game detection. When a program listed on a profile (or an enabled linked
    /// game) starts, the matching profile loads by itself through `load_profile`, so only
    /// facts-confirmed commands are sent and the per-device report is the same. When the
    /// program exits, the profile that was active before the switch is loaded again if the
    /// profile's restore option is ON. All decisions come from the pure `decide_auto_switch`.
    fn handle_auto_switch(&mut self) {
        let running = self.engine.processes.clone();
        let rule = resolve_profile_rule(&self.data.linked_games, &self.data.profiles, &running);
        let active = self.data.active_profile_id.clone();
        let decision = {
            let profiles = &self.data.profiles;
            decide_auto_switch(
                self.data.settings.auto_switch_games,
                self.auto_switch.take(),
                rule,
                &active,
                &|id| profiles.iter().find(|p| p.id == id).map(|p| p.name.clone()),
            )
        };
        self.auto_switch = decision.state;
        if let Some(reason) = decision.reason {
            self.profile_reason = reason;
        }
        if !decision.note.is_empty() {
            self.engine.log(LogLevel::Info, format!("Auto-switch: {}", decision.note));
        }
        if let Some((profile_id, restore)) = decision.load {
            if let Some(report) = self.load_profile(&profile_id) {
                let (sent, skipped, failed) = report.counts();
                let tail = if restore { " Report on Profiles." } else { "" };
                self.toast(
                    ToastKind::Info,
                    format!("{} ({sent} sent, {skipped} skipped, {failed} failed).{tail}", decision.toast),
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Keyboard shortcuts and in-window macro capture
    // -----------------------------------------------------------------------

    fn handle_input(&mut self, ctx: &egui::Context) {
        if self.page == Page::Studio && !ctx.wants_keyboard_input() {
            let (s, p, b) = ctx.input(|i| {
                (
                    i.modifiers.ctrl && i.key_pressed(egui::Key::S),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::P),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::B),
                )
            });
            if s {
                self.studio_tool = StudioTool::Select;
            }
            if p {
                self.studio_tool = StudioTool::Pen;
            }
            if b {
                self.studio_tool = StudioTool::Bucket;
            }
        }

        if !self.macro_recording {
            return;
        }
        if self.page != Page::Macros {
            self.macro_recording = false;
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        let mut captured: Vec<String> = Vec::new();
        for ev in events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                let mut parts: Vec<&str> = Vec::new();
                if modifiers.ctrl {
                    parts.push("Ctrl");
                }
                if modifiers.alt {
                    parts.push("Alt");
                }
                if modifiers.shift {
                    parts.push("Shift");
                }
                if modifiers.mac_cmd || modifiers.command {
                    parts.push("Win");
                }
                // egui reports punctuation keys by name (OpenBracket, Colon, ...). Map them to
                // the character that platform::send_key_chord can inject, instead of saving a
                // name that live playback cannot send.
                let mapped = match key.name() {
                    "OpenBracket" | "OpenCurlyBracket" => "[",
                    "CloseBracket" | "CloseCurlyBracket" => "]",
                    "Backslash" | "Pipe" => "\\",
                    "Slash" | "Questionmark" => "/",
                    "Colon" | "Semicolon" => ";",
                    "Plus" | "Equals" => "=",
                    "Minus" => "-",
                    "Comma" => ",",
                    "Period" => ".",
                    "Quote" => "'",
                    "Backtick" | "Backquote" => "`",
                    "Exclamationmark" => "1",
                    other => other,
                };
                parts.push(mapped);
                captured.push(parts.join("+"));
            }
        }
        if captured.is_empty() {
            return;
        }
        let Some(sel) = self.macros_selected.clone() else { return };
        let now = Instant::now();
        let delay = (now.duration_since(self.macro_record_last).as_millis() as u32).clamp(25, 3000);
        self.macro_record_last = now;
        if let Some(m) = self.data.macros.iter_mut().find(|m| m.id == sel) {
            for chord in captured {
                m.events.push(MacroEvent::new(delay, MacroEventKind::KeyTap(chord)));
            }
        }
        self.dirty();
    }

    // -----------------------------------------------------------------------
    // Shell: top bar, sidebar, status bar
    // -----------------------------------------------------------------------

    /// Show, restore and focus the main window from the UI thread. Used by the tray Open
    /// action, the global shortcut and a second launch. Every command goes through the window
    /// library on the UI thread: un-minimize if the user minimized the window, show it if it
    /// is hidden in the tray, put it at its saved place, restore maximized, and focus it.
    pub(super) fn open_main_window(&mut self, ctx: &egui::Context) {
        self.hidden_in_tray = false;
        crate::tray::set_main_window_cloaked(false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        if self.window_geometry_known {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(self.window_state.x, self.window_state.y)));
        }
        if self.window_state.maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn capture_window_geometry(&mut self, ctx: &egui::Context) {
        // While hidden in the tray (cloaked at startup or minimised) the window is not in its
        // normal visible state, so its geometry and maximised flag must not overwrite the saved ones.
        if self.hidden_in_tray {
            return;
        }
        let (outer, inner, maximized, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized, v.minimized)
        });
        // While minimized there is no usable window or maximised flag (a maximized window
        // reports minimized and no maximized state), so nothing is saved in that state: the
        // saved size, place and maximised flag stay as they were before the minimize.
        if minimized == Some(true) {
            return;
        }
        // Remember maximised state separately; it is restored on reopen.
        let is_max = maximized == Some(true);
        if self.window_state.maximized != is_max {
            self.window_state.maximized = is_max;
            self.window_dirty = true;
        }
        // Ignore maximized geometry so the restored size stays the normal window.
        if maximized == Some(true) {
            return;
        }
        let (Some(outer), Some(inner)) = (outer, inner) else { return };
        if inner.width() < 200.0 || inner.height() < 200.0 {
            return;
        }
        let next = WindowState { x: outer.min.x, y: outer.min.y, width: inner.width(), height: inner.height(), maximized: self.window_state.maximized };
        let changed = (next.x - self.window_state.x).abs() > 0.5
            || (next.y - self.window_state.y).abs() > 0.5
            || (next.width - self.window_state.width).abs() > 0.5
            || (next.height - self.window_state.height).abs() > 0.5;
        if changed {
            self.window_state = next;
            self.window_geometry_known = true;
            self.window_dirty = true;
        }
    }

    /// Draws the window frame for the active design: where the navigation sits (top tabs, left
    /// sidebar or left rail), the title bars, the status bar and the page content.
    fn render_chrome(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        if self.tray_rx.is_none() {
            // Tray fallback: a menu bar with the same actions when no StatusNotifier host
            // accepted the tray icon.
            let mut check = false;
            let mut exit = false;
            egui::TopBottomPanel::top("linux_menu_fallback").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Synapsis").strong().color(ink()));
                    ui.add_space(12.0);
                    if ui.button("Check For Updates").clicked() {
                        check = true;
                    }
                    if ui.button("Exit Synapsis").clicked() {
                        exit = true;
                    }
                });
            });
            if check {
                self.engine.log(LogLevel::Info, "Menu bar: Check For Updates selected.");
                self.start_update_check(true);
            }
            if exit {
                self.engine.log(LogLevel::Info, "Menu bar: Exit Synapsis selected; closing window and exiting the process.");
                self.clipper.stop_all();
                self.allow_exit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        match chrome() {
            Chrome::Synapse => {
                self.render_toolbar(ctx);
                self.render_sidebar(ctx);
                self.render_statusbar(ctx);
                self.render_content(ctx);
            }
            Chrome::SidebarHero => {
                self.render_sidebar(ctx);
                self.render_content(ctx);
            }
            Chrome::TopNav => {
                self.adrenalin_top(ctx);
                self.render_content(ctx);
            }
            Chrome::Rail => {
                self.render_sidebar(ctx);
                self.render_nvidia_title_strip(ctx);
                self.render_content(ctx);
            }
            Chrome::BlockMenu => {
                self.render_reddragon_titlebar(ctx);
                self.render_sidebar(ctx);
                self.render_statusbar(ctx);
                self.render_content(ctx);
            }
        }
    }

    /// Page heading for the designs that do not use the Razer title bar: the page name, or the
    /// open device name on the Devices page.
    fn plain_heading(&self) -> String {
        if self.page == Page::Devices {
            if let Some(d) = self.selected_runtime().filter(|_| self.device_detail) {
                return self.data.device_display_name(&d.key, &d.spec);
            }
        }
        self.page.label().to_string()
    }

    /// LIVE badge and game status (right-to-left layouts: badge at the far right).
    fn live_status(&self, ui: &mut egui::Ui) {
        let live = driver::platform::live_transport_supported();
        badge(ui, if live { "LIVE" } else { "OFFLINE" }, if live { accent() } else { text_dim() });
        status_dot(
            ui,
            self.engine.game_running().is_none(),
            match self.engine.game_running() {
                Some(g) => g,
                None => "No game",
            },
        );
    }

    fn chrome_icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> bool {
        ui.add(
            Button::new(RichText::new(glyph).size(15.0).color(icon_color()))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(button_radius()))
                .min_size(egui::vec2(28.0, 28.0)),
        )
        .on_hover_text(tip)
        .clicked()
    }

    /// AMD Adrenalin layout: a brand bar and one full-width horizontal tab row across the top.
    /// No sidebar; pages use the full window width.
    fn adrenalin_top(&mut self, ctx: &egui::Context) {
        let mut go: Option<Page> = None;
        TopBottomPanel::top("adr_brand")
            .exact_height(52.0)
            .frame(Frame::new().fill(topbar()).inner_margin(Margin::symmetric(20, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    draw_mark(ui, 26.0);
                    ui.add_space(4.0);
                    ui.label(RichText::new("SYNAPSIS").size(19.0).strong().color(ink()));
                    ui.add_space(4.0);
                    ui.label(RichText::new("SOFTWARE").size(11.5).strong().color(accent()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.live_status(ui);
                        if Self::chrome_icon_button(ui, "⚙", "Settings") {
                            go = Some(Page::Settings);
                        }
                    });
                });
            });
        TopBottomPanel::top("adr_tabs")
            .exact_height(44.0)
            .frame(Frame::new().fill(header()).inner_margin(Margin::symmetric(14, 0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);
                // Compact tab padding keeps all 18 tabs visible on one row at 1360 px; a narrow
                // window scrolls the row sideways.
                ui.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
                egui::ScrollArea::horizontal()
                    .id_salt("adr_tabs_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            for group in Page::SIDEBAR_GROUPS {
                                for (page, _) in group.1 {
                                    let selected = self.page == *page;
                                    let fg = if selected { tab_selected_text() } else { tab_text() };
                                    let resp = ui.add(
                                        Button::new(RichText::new(page.tab_label()).size(13.0).strong().color(fg))
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(0))
                                            .min_size(egui::vec2(0.0, 40.0)),
                                    );
                                    if selected {
                                        let r = resp.rect;
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_max(egui::pos2(r.left() + 4.0, r.bottom() - tab_underline().max(3.0)), egui::pos2(r.right() - 4.0, r.bottom())),
                                            0.0,
                                            accent(),
                                        );
                                    }
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !selected {
                                        go = Some(*page);
                                    }
                                }
                            }
                        });
                    });
            });
        if let Some(p) = go {
            self.navigate(p);
        }
    }

    /// Logitech G HUB layout: the page title comes from the page body at the top of the content
    /// area, with the status and settings controls in a small row above it on the right.
    /// Returns (refresh, settings).
    fn ghub_hero_header(&self, ui: &mut egui::Ui) -> (bool, bool) {
        let mut refresh = false;
        let mut gear = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.live_status(ui);
                if Self::chrome_icon_button(ui, "⚙", "Settings") {
                    gear = true;
                }
                if Self::chrome_icon_button(ui, "⟳", "Refresh device scan") {
                    refresh = true;
                }
            });
        });
        ui.add_space(4.0);
        (refresh, gear)
    }

    /// AMD Adrenalin layout: a breadcrumb line and a refresh control above the page body.
    fn adrenalin_page_header(&self, ui: &mut egui::Ui) -> (bool, bool) {
        let mut refresh = false;
        let mut gear = false;
        let crumb = format!("HOME   >   {}", self.plain_heading().to_ascii_uppercase());
        ui.horizontal(|ui| {
            ui.label(RichText::new(crumb.as_str()).size(11.5).strong().color(muted_fg()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Self::chrome_icon_button(ui, "⚙", "Settings") {
                    gear = true;
                }
                let r = ui.add(
                    Button::new(RichText::new("⟳  Refresh").size(12.5).strong().color(tab_text()))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(button_radius())),
                );
                if r.on_hover_text("Refresh device scan").clicked() {
                    refresh = true;
                }
            });
        });
        ui.add_space(6.0);
        (refresh, gear)
    }

    /// RedDragon layout: a short red rule above the page body (the page title sits in the title
    /// bar at the top of the window and in the page body itself).
    fn reddragon_page_heading(&self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(46.0, 3.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, accent());
        ui.add_space(10.0);
    }

    /// NVIDIA App layout: the left rail holds the navigation; a compact title strip sits above
    /// the content with the page name on the left and the status controls on the right.
    fn render_nvidia_title_strip(&mut self, ctx: &egui::Context) {
        let mut refresh = false;
        let mut gear = false;
        let crumb = format!("SYNAPSIS   /   {}", self.plain_heading().to_ascii_uppercase());
        TopBottomPanel::top("nv_title")
            .exact_height(46.0)
            .frame(Frame::new().fill(header()).inner_margin(Margin::symmetric(18, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(crumb.as_str()).size(11.5).strong().color(muted_fg()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.live_status(ui);
                        if Self::chrome_icon_button(ui, "⚙", "Settings") {
                            gear = true;
                        }
                        if Self::chrome_icon_button(ui, "⟳", "Refresh device scan") {
                            refresh = true;
                        }
                    });
                });
            });
        if refresh {
            self.rescan();
            self.engine.log(LogLevel::Info, "Header: refresh requested (read-only device rescan).");
        }
        if gear {
            self.navigate(Page::Settings);
        }
    }

    /// RedDragon layout: a title bar across the top, the block menu on the left, the status bar
    /// below the content.
    fn render_reddragon_titlebar(&mut self, ctx: &egui::Context) {
        let title = self.plain_heading().to_ascii_uppercase();
        TopBottomPanel::top("rd_title")
            .exact_height(40.0)
            .frame(Frame::new().fill(topbar()).inner_margin(Margin::symmetric(14, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    draw_mark(ui, 22.0);
                    ui.label(RichText::new("SYNAPSIS").size(15.0).strong().color(ink()));
                    ui.label(RichText::new("|").size(13.0).color(border()));
                    ui.label(RichText::new(title.as_str()).size(12.5).strong().color(tab_text()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.live_status(ui);
                    });
                });
            });
    }

    fn render_toolbar(&mut self, ctx: &egui::Context) {
        let mut go: Option<Page> = None;
        let mut open_device: Option<String> = None;
        let mut refresh = false;
        // Razer app bar (34 px, #050505): app tabs with a small glyph and green underline.
        TopBottomPanel::top("appbar")
            .exact_height(appbar_h())
            .frame(Frame::new().fill(topbar()).inner_margin(Margin::symmetric(12, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                    let first_device = self.devices.first().map(|d| (d.key.clone(), self.data.device_display_name(&d.key, &d.spec)));
                    let mut tabs: Vec<(String, bool, Option<Page>, Option<String>)> = vec![
                        ("SYNAPSE".into(), matches!(self.page, Page::Dashboard | Page::Profiles | Page::Macros), Some(Page::Dashboard), None),
                        ("LINKED GAMES".into(), self.page == Page::Linked, Some(Page::Linked), None),
                    ];
                    if let Some((key, name)) = &first_device {
                        let device_selected = self.page == Page::Devices && self.device_detail;
                        let short = name.strip_prefix("Razer ").unwrap_or(name).to_ascii_uppercase();
                        tabs.push((short, device_selected, Some(Page::Devices), Some(key.clone())));
                    }
                    tabs.push(("CHROMA".into(), self.page == Page::Effects, Some(Page::Effects), None));
                    tabs.push(("STUDIO".into(), self.page == Page::Studio, Some(Page::Studio), None));
                    tabs.push(("PERFORMANCE".into(), self.page == Page::Performance, Some(Page::Performance), None));
                    tabs.push(("SETTINGS".into(), self.page == Page::Settings, Some(Page::Settings), None));
                    for (text, selected, target, dev_key) in tabs {
                        let fg = if selected { tab_selected_text() } else { tab_text() };
                        let resp = ui.add(
                            Button::new(RichText::new(text.as_str()).size(12.0).strong().color(fg))
                                .fill(if selected { tab_selected_fill() } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(tab_radius()))
                                .min_size(egui::vec2(0.0, (appbar_h() - 4.0).max(22.0))),
                        );
                        if selected && tab_underline() > 0.0 {
                            let r = resp.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(egui::pos2(r.left() + 8.0, r.bottom() - tab_underline()), egui::pos2(r.right() - 8.0, r.bottom())),
                                0.0,
                                accent(),
                            );
                        }
                        if resp.clicked() {
                            if let Some(k) = dev_key {
                                open_device = Some(k);
                            }
                            if let Some(p) = target {
                                go = Some(p);
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let live = driver::platform::live_transport_supported();
                        badge(ui, if live { "LIVE" } else { "OFFLINE" }, if live { accent() } else { text_dim() });
                        status_dot(
                            ui,
                            self.engine.game_running().is_none(),
                            match self.engine.game_running() {
                                Some(g) => g,
                                None => "No game",
                            },
                        );
                    });
                });
            });
        // Razer second header (42 px, #1c1c1c): back/forward/refresh, centred title, right icons.
        TopBottomPanel::top("headerbar")
            .exact_height(header_h())
            .frame(Frame::new().fill(header()).inner_margin(Margin::symmetric(12, 0)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let title = match self.page {
                    Page::Dashboard => "RAZER SYNAPSIS".to_string(),
                    Page::Devices => self
                        .selected_runtime()
                        .filter(|_| self.device_detail)
                        .map(|d| self.data.device_display_name(&d.key, &d.spec).to_ascii_uppercase())
                        .unwrap_or_else(|| "RAZER SYNAPSIS".into()),
                    Page::Effects | Page::Connect => "RAZER CHROMA".into(),
                    Page::ChromaApps => "CHROMA APPS".into(),
                    Page::Visualizer => "RAZER CHROMA VISUALIZER".into(),
                    Page::Sensa => "RAZER SENSA HD".into(),
                    Page::GamerRoom => "RAZER GAMER ROOM".into(),
                    Page::Modules => "DEVICES & MODULES".into(),
                    Page::Shortcuts => "GLOBAL SHORTCUTS".into(),
                    Page::Studio => "RAZER CHROMA STUDIO".into(),
                    Page::Performance => "RAZER CORTEX".into(),
                    Page::Clips => "RAZER CORTEX CLIPS".into(),
                    Page::Linked => "LINKED GAMES".into(),
                    Page::Profiles => "PROFILES".into(),
                    Page::Macros => "MACROS".into(),
                    Page::DriverLab => "DRIVER LAB".into(),
                    Page::Settings => "SETTINGS".into(),
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    title,
                    FontId::proportional(14.0),
                    header_title(),
                );
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                    // Back/forward history is not part of this build: plain grey labels, not
                    // clickable dead buttons.
                    for glyph in ["<", ">"] {
                        ui.label(RichText::new(glyph).size(13.0).color(icon_dim()))
                            .on_hover_text("Back and forward history is not part of this build.");
                    }
                    let rr = ui.add(Button::new(RichText::new("⟳").size(15.0).color(icon_color())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(button_radius())).min_size(egui::vec2(28.0, 28.0)));
                    if rr.on_hover_text("Refresh device scan").clicked() {
                        refresh = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let initial = self.data.active_profile().name.chars().next().unwrap_or('S').to_ascii_uppercase();
                        let (ar, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
                        ui.painter().circle_filled(ar.center(), 11.0, avatar_color());
                        ui.painter().text(ar.center(), Align2::CENTER_CENTER, initial.to_string(), FontId::proportional(11.0), Color32::WHITE);
                        ui.add_space(2.0);
                        let gear = ui.add(Button::new(RichText::new("⚙").size(15.0).color(icon_color())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(button_radius())).min_size(egui::vec2(28.0, 28.0)));
                        if gear.on_hover_text("Settings").clicked() {
                            go = Some(Page::Settings);
                        }
                        let apps = ui.add(Button::new(RichText::new("▦").size(14.0).color(icon_color())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(button_radius())).min_size(egui::vec2(28.0, 28.0)));
                        if apps.on_hover_text("Open Devices & Modules").clicked() {
                            go = Some(Page::Modules);
                        }
                    });
                });
            });
        if refresh {
            self.rescan();
            self.engine.log(LogLevel::Info, "Header: refresh requested (read-only device rescan).");
        }
        if let Some(page) = go {
            self.navigate(page);
        }
        if let Some(key) = open_device {
            self.selected_device = Some(key);
            self.device_detail = true;
            self.navigate(Page::Devices);
        }
    }

    /// Left navigation used by four designs. Each one styles the same 17 pages to match its
    /// real app: Synapse (grouped indented rows with an accent bar), G HUB (flat rounded rows
    /// with larger text), NVIDIA (narrow rail, small-caps rows, accent bar on the right) and
    /// RedDragon (block buttons, the selected page filled with the accent colour).
    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let c = chrome();
        let mut go: Option<Page> = None;
        let mut switch_profile: Option<String> = None;
        let margin = match c {
            Chrome::SidebarHero => Margin::symmetric(14, 12),
            Chrome::Rail => Margin::symmetric(8, 8),
            Chrome::BlockMenu => Margin::symmetric(8, 6),
            _ => Margin::symmetric(10, 8),
        };
        egui::SidePanel::left("sidebar")
            .exact_width(sidebar_w())
            .resizable(false)
            .frame(Frame::new().fill(sidebar()).inner_margin(margin))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 1.0);
                // Brand block.
                ui.horizontal(|ui| {
                    let (mark, name_size) = match c {
                        Chrome::SidebarHero => (30.0, 20.0),
                        Chrome::Rail => (20.0, 13.0),
                        Chrome::BlockMenu => (22.0, 15.0),
                        _ => (24.0, 16.0),
                    };
                    draw_mark(ui, mark);
                    if c != Chrome::Synapse {
                        ui.add_space(4.0);
                    }
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.label(RichText::new("SYNAPSIS").size(name_size).strong().color(ink()));
                    });
                });
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(rect, 0.0, border_soft());
                ui.add_space(1.0);

                // The profile selector stays pinned at the bottom; the page list scrolls only
                // when the window is too short to show every section.
                ui.add_space(4.0);
                let nav_h = (ui.available_height() - 48.0).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("side_nav")
                    .max_height(nav_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let flat = c == Chrome::SidebarHero;
                        for (gi, (section, pages)) in Page::SIDEBAR_GROUPS.iter().enumerate() {
                            if !flat {
                                if gi > 0 {
                                    ui.add_space(if c == Chrome::BlockMenu { 6.0 } else { 4.0 });
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(4.0);
                                    let sec = if c == Chrome::Rail { section.to_ascii_uppercase() } else { (*section).to_string() };
                                    ui.label(RichText::new(sec).size(if c == Chrome::Rail { 9.5 } else { 10.0 }).strong().color(muted_fg()));
                                });
                            }
                            for (page, label_text) in pages.iter() {
                                let selected = self.page == *page;
                                let row_h = match c {
                                    Chrome::SidebarHero => 27.0,
                                    Chrome::Rail => 22.0,
                                    Chrome::BlockMenu => 25.0,
                                    _ => 21.0,
                                };
                                let indent = if flat { 0.0 } else if c == Chrome::Synapse { 12.0 } else { 6.0 };
                                let radius = match c {
                                    Chrome::Rail => 0,
                                    Chrome::BlockMenu => 2,
                                    _ => nav_row_round(),
                                };
                                let fill = if selected {
                                    if c == Chrome::BlockMenu { accent() } else { sidebar_selected() }
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let fg = if selected {
                                    if c == Chrome::BlockMenu { on_accent() } else { accent() }
                                } else if c == Chrome::Rail {
                                    sidebar_hover()
                                } else {
                                    tab_text()
                                };
                                ui.horizontal(|ui| {
                                    ui.add_space(indent);
                                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::click());
                                    if selected {
                                        ui.painter().rect_filled(rect, CornerRadius::same(radius), fill);
                                        let bw = nav_bar_w();
                                        if bw > 0.0 {
                                            if c == Chrome::Rail {
                                                ui.painter().rect_filled(
                                                    egui::Rect::from_min_max(egui::pos2(rect.right() - bw, rect.top()), egui::pos2(rect.right(), rect.bottom())),
                                                    0.0,
                                                    accent(),
                                                );
                                            } else if c != Chrome::BlockMenu {
                                                ui.painter().rect_filled(
                                                    egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 3.0), egui::pos2(rect.left() + bw, rect.bottom() - 3.0)),
                                                    0.0,
                                                    accent(),
                                                );
                                            }
                                        }
                                    } else if resp.hovered() && c != Chrome::Synapse {
                                        ui.painter().rect_filled(rect, CornerRadius::same(radius), if c == Chrome::BlockMenu { soft_fill() } else { surface_2() });
                                    }
                                    let text_color = if resp.hovered() && !selected {
                                        if c == Chrome::Synapse { sidebar_hover() } else { ink() }
                                    } else {
                                        fg
                                    };
                                    let (font, text) = match c {
                                        Chrome::SidebarHero => (13.5, label_text.to_string()),
                                        Chrome::Rail => (11.5, label_text.to_ascii_uppercase()),
                                        Chrome::BlockMenu => (12.5, label_text.to_string()),
                                        _ => (12.0, (*label_text).to_string()),
                                    };
                                    let tx = if c == Chrome::BlockMenu { rect.left() + 12.0 } else { rect.left() + 10.0 };
                                    ui.painter().text(egui::pos2(tx, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(font), text_color);
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !selected {
                                        go = Some(*page);
                                    }
                                });
                            }
                        }
                        // The RedDragon block menu has no gear button, so Settings gets its own
                        // block row at the end of the menu. Every design can reach Settings.
                        if c == Chrome::BlockMenu {
                            ui.add_space(6.0);
                            let selected = self.page == Page::Settings;
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 25.0), Sense::click());
                                if selected {
                                    ui.painter().rect_filled(rect, CornerRadius::same(2), accent());
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, CornerRadius::same(2), soft_fill());
                                }
                                let fg = if selected { on_accent() } else if resp.hovered() { ink() } else { tab_text() };
                                ui.painter().text(egui::pos2(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, "Settings", FontId::proportional(12.5), fg);
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !selected {
                                    go = Some(Page::Settings);
                                }
                            });
                        }
                    });

                // One compact profile selector at the bottom of every sidebar layout.
                ui.add_space(4.0);
                ui.label(RichText::new("PROFILE").size(10.5).strong().color(muted_fg()));
                let old = self.data.active_profile_id.clone();
                let mut sel = old.clone();
                ComboBox::from_id_salt("side_profile")
                    .selected_text(RichText::new(self.data.active_profile().name.clone()).size(13.0).color(ink()))
                    .width(ui.available_width() - 6.0)
                    .show_ui(ui, |ui| {
                        for p in &self.data.profiles {
                            ui.selectable_value(&mut sel, p.id.clone(), p.name.clone());
                        }
                    });
                if sel != old {
                    switch_profile = Some(sel);
                }
            });
        if let Some(page) = go {
            self.navigate(page);
        }
        if let Some(id) = switch_profile {
            self.activate_profile(&id);
        }
    }

    fn render_statusbar(&mut self, ctx: &egui::Context) {
        TopBottomPanel::bottom("statusbar")
            .exact_height(26.0)
            .frame(Frame::new().fill(topbar()).inner_margin(Margin::symmetric(16, 4)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let razer_ifaces = self.engine.interfaces.iter().filter(|i| i.vendor_id == 0x1532).count();
                    ui.label(RichText::new(format!("READ-ONLY SCAN  {razer_ifaces} Razer HID interface(s)")).size(11.5).color(muted_fg()).monospace());
                    ui.label(RichText::new("·").size(11.5).color(border()));
                    let save = if self.store.dirty {
                        "SAVING…".to_string()
                    } else {
                        "SAVED".to_string()
                    };
                    ui.label(RichText::new(format!("AUTOSAVE  {save}")).size(11.5).color(muted_fg()).monospace());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("v{}", APP_VERSION)).size(11.5).color(muted_fg()).monospace());
                        ui.label(RichText::new("·").size(11.5).color(border()));
                        ui.label(RichText::new(self.store.dir.display().to_string()).size(11.5).color(muted_fg()).monospace());
                    });
                });
            });
    }

    // -----------------------------------------------------------------------
    // Overlays
    // -----------------------------------------------------------------------

    fn render_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.clone() else { return };
        if toast.at.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        let (color, tag) = match toast.kind {
            ToastKind::Info => (cyan(), "INFO"),
            ToastKind::Success => (accent(), "OK"),
            ToastKind::Error => (red(), "ERROR"),
        };
        egui::Area::new(Id::new("toast_area"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, [-22.0, -40.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(toast_bg())
                    .stroke(Stroke::new(1.0_f32, color))
                    .corner_radius(CornerRadius::same(card_radius()))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(440.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(tag).size(12.0).strong().color(color).monospace());
                            ui.add(egui::Label::new(RichText::new(&toast.text).size(14.0).color(ink())).wrap());
                        });
                    });
            });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if !self.confirm_reset {
            return;
        }
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("modal_dim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, overlay_color());
            });

        if self.confirm_reset {
            let mut do_reset = false;
            let mut cancel = false;
            egui::Area::new(Id::new("reset_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(surface())
                        .stroke(Stroke::new(1.0_f32, danger_stroke()))
                        .corner_radius(CornerRadius::same(card_radius().saturating_add(4)))
                        .inner_margin(Margin::same(22))
                        .show(ui, |ui| {
                            ui.set_width(460.0);
                            ui.label(RichText::new("RESET APPLICATION DATA").size(10.5).strong().color(red()).monospace());
                            ui.label(h2("Return Synapsis to factory defaults?"));
                            ui.label(body(
                                "This resets profiles, macros, Studio layers and linked games. A backup is written first to exports/pre-reset-backup.json. Razer files and drivers are never touched.",
                            ));
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if danger_button(ui, "Back up and reset").clicked() {
                                    do_reset = true;
                                }
                                if secondary_button(ui, "Cancel").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                });
            if cancel {
                self.confirm_reset = false;
            }
            if do_reset {
                self.confirm_reset = false;
                let backup = self.store.dir.join("exports").join("pre-reset-backup.json");
                let backup_ok = export_all(&backup, &self.data).is_ok();
                self.replace_data(AppData::default(), "Defaults restored after a reset.");
                if backup_ok {
                    self.ok("Defaults restored. Backup saved to exports/pre-reset-backup.json.");
                } else {
                    self.ok("Defaults restored. The backup file could not be written.");
                }
            }
        }
    }

    fn render_razer_warning(&mut self, ctx: &egui::Context) {
        if !self.razer_warning_visible() {
            return;
        }
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("razer_warning_dim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, overlay_color());
            });
        let apps = self.razer_apps.clone();
        let labels: Vec<&str> = {
            let mut v: Vec<&str> = Vec::new();
            for a in &apps {
                if !v.contains(&a.label) {
                    v.push(a.label);
                }
            }
            v
        };
        let listing: Vec<String> = apps.iter().map(|a| format!("{} ({})", a.label, a.name)).collect();
        let mut continue_clicked = false;
        let mut close_synapsis = false;
        let mut close_apps = false;
        egui::Area::new(Id::new("razer_warning_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(surface())
                    .stroke(Stroke::new(1.0_f32, amber()))
                    .corner_radius(CornerRadius::same(card_radius().saturating_add(4)))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(560.0);
                        ui.label(RichText::new("RAZER APPS RUNNING").size(10.5).strong().color(amber()).monospace());
                        ui.label(h2(format!("{} may interfere with Synapsis", labels.join(", "))));
                        ui.add_space(4.0);
                        ui.label(body(
                            "Razer Synapse, Razer Chroma or Razer Cortex can fight Synapsis for lighting, audio and device control. Synapsis has not closed or changed them. Choose what to do:"
                        ));
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("Detected now: {}", listing.join(", "))).size(11.5).color(text_dim()));
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(ui, "Continue").clicked() {
                                continue_clicked = true;
                            }
                            if secondary_button(ui, "Close Synapsis").clicked() {
                                close_synapsis = true;
                            }
                            if danger_button(ui, "Close App(s)").clicked() {
                                close_apps = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(note(ui, "Continue dismisses this notice and keeps everything running. Close App(s) closes only the Razer apps listed above; Razer services are not touched. Close Synapsis exits Synapsis and leaves the Razer apps open."));
                    });
            });
        if continue_clicked {
            self.razer_warning_dismissed_for = self.razer_warning_signature();
            self.engine.log(
                LogLevel::Info,
                format!("Razer warning: Continue selected; dismissed for {}. Razer apps were not changed.", listing.join(", ")),
            );
        }
        if close_apps {
            match crate::driver::platform::close_razer_apps() {
                Ok(closed) if closed.is_empty() => {
                    self.info("No Razer apps to close.");
                }
                Ok(closed) => {
                    self.engine.log(LogLevel::Info, format!("Razer warning: Close App(s) selected; closed {}. Razer services were not touched.", closed.join(", ")));
                    self.info(format!("Closed {}. Razer services were not touched.", closed.join(", ")));
                    self.scan_companion_apps(false);
                    if self.razer_apps.is_empty() {
                        self.razer_warning_dismissed_for.clear();
                    }
                }
                Err(err) => {
                    self.engine.log(LogLevel::Warn, format!("Razer warning: Close App(s) failed: {err}"));
                    self.err(format!("Close App(s) failed: {err}"));
                }
            }
        }
        if close_synapsis {
            self.engine.log(
                LogLevel::Info,
                "Razer warning: Close Synapsis selected; closing window and exiting the process. Razer apps were not closed or changed.",
            );
            self.allow_exit = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // -----------------------------------------------------------------------
    // Content
    // -----------------------------------------------------------------------

    fn render_content(&mut self, ctx: &egui::Context) {
        let c = chrome();
        // Every design sets its own page margins and content column. Adrenalin uses the full
        // window width; G HUB, NVIDIA and RedDragon centre their content in their own column.
        let (mx, my) = match c {
            Chrome::SidebarHero => (28.0, 20.0),
            Chrome::TopNav => (24.0, 14.0),
            Chrome::Rail => (16.0, 12.0),
            Chrome::BlockMenu => (20.0, 14.0),
            Chrome::Synapse => (content_margin_x(), content_margin_y()),
        };
        egui::CentralPanel::default()
            .frame(Frame::new().fill(bg()).inner_margin(Margin::symmetric(mx as i8, my as i8)))
            .show(ctx, |ui| {
                let avail = ui.available_width();
                let avail_h = ui.available_height();
                let width = if c == Chrome::TopNav {
                    avail
                } else {
                    avail.min(match c {
                        Chrome::SidebarHero => 1260.0,
                        Chrome::Rail => 1320.0,
                        Chrome::BlockMenu => 1220.0,
                        _ => content_max(),
                    })
                };
                let pad = ((avail - width) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.allocate_ui_with_layout(egui::vec2(width, avail_h), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(width);
                        // Designs without a top title bar draw their page heading here, above the
                        // scrolling page body.
                        let mut do_refresh = false;
                        let mut do_gear = false;
                        match c {
                            Chrome::SidebarHero => {
                                let (r, g) = self.ghub_hero_header(ui);
                                do_refresh = r;
                                do_gear = g;
                            }
                            Chrome::TopNav => {
                                let (r, g) = self.adrenalin_page_header(ui);
                                do_refresh = r;
                                do_gear = g;
                            }
                            Chrome::BlockMenu => self.reddragon_page_heading(ui),
                            _ => {}
                        }
                        if do_refresh {
                            self.rescan();
                            self.engine.log(LogLevel::Info, "Header: refresh requested (read-only device rescan).");
                        }
                        if do_gear {
                            self.navigate(Page::Settings);
                        }
                        // The Devices list and each device detail use separate scroll ids, so opening a
                        // device from a scrolled list starts the detail at the top (header and Back visible).
                        let scroll_salt = match (&self.page, self.device_detail) {
                            (Page::Devices, true) => format!("{}:detail:{}", self.page.label(), self.selected_device.clone().unwrap_or_default()),
                            (Page::Devices, false) => format!("{}:list", self.page.label()),
                            _ => self.page.label().to_string(),
                        };
                        ScrollArea::vertical()
                            .id_salt(("page_scroll", scroll_salt))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(width);
                                // The user override resumes Synapsis lighting: no takeover banner
                                // and no grayed-out controls while the override is on.
                                let takeover = if self.chroma_override { None } else { self.chroma_apps.first().cloned() };
                                let lighting_page = match self.page {
                                    Page::Effects | Page::Studio | Page::Devices => true,
                                    _ => false,
                                };
                                // On the device page only the lighting tab body is disabled (inside
                                // devices.rs), so the device tab strip stays clickable during takeover.
                                let controls_locked = takeover.is_some() && matches!(self.page, Page::Effects | Page::Studio);
                                if let Some(app) = takeover.as_ref() {
                                    if lighting_page {
                                        banner(
                                            ui,
                                            amber(),
                                            &format!("Lighting controlled by {} (Razer Chroma SDK)", app.name),
                                            &format!("{} is controlling the lighting now. Synapsis lighting controls are paused and shown grayed out. They come back as soon as the app stops.", app.name),
                                        );
                                        ui.add_space(8.0);
                                    }
                                }
                                ui.add_enabled_ui(!controls_locked, |ui| {
                                    match self.page {
                                        Page::Dashboard => dashboard::ui(self, ui),
                                        Page::Devices => devices::ui(self, ui),
                                        Page::Effects => effects::ui(self, ui),
                                        Page::Studio => studio::ui(self, ui),
                                        Page::Performance => performance::ui(self, ui),
                                        Page::Macros => macros::ui(self, ui),
                                        Page::Linked => linked::ui(self, ui),
                                        Page::Profiles => profiles::ui(self, ui),
                                        Page::Connect => connect::ui(self, ui),
                                        Page::ChromaApps => chroma_apps::ui(self, ui),
                                        Page::Visualizer => visualizer::ui(self, ui),
                                        Page::Sensa => sensa::ui(self, ui),
                                        Page::GamerRoom => shell::gamer_room(self, ui),
                                        Page::Modules => shell::modules(self, ui),
                                        Page::Shortcuts => shell::shortcuts(self, ui),
                                        Page::Clips => clips::ui(self, ui),
                                        Page::DriverLab => driver_lab::ui(self, ui),
                                        Page::Settings => settings::ui(self, ui),
                                    }
                                });
                                ui.add_space(24.0);
                            });
                    });
                });
            });
    }
}

/// Clear colour for the window surface: the active design's opaque background colour. A frame
/// is cleared to the colour the UI panels paint, so a fresh frame never shows black.
fn frame_clear_color() -> [f32; 4] {
    theme::bg().to_normalized_gamma_f32()
}

/// Capability-only reason the lighting Push action is off for this device and state. Mirrors what
/// `apply_lighting` can send: keyboards and mice follow the OpenRazer facts table, Kraken V4 uses
/// the 64-byte protocol, and other devices need the catalog lighting capability.
fn lighting_push_capability_reason(spec: &DeviceSpec, effect: &EffectSpec, enabled: bool) -> Option<String> {
    if matches!(spec.brand, Brand::Logitech | Brand::RedDragon) {
        // These brands use their own verified lighting protocols (HID++ 0x8070 / EVision),
        // not the OpenRazer facts table.
        return if spec.capabilities.lighting {
            None
        } else {
            Some(format!("{} has no verified lighting control in this build.", spec.name))
        };
    }
    if k64_pid_supported(spec.pid) || is_keyboard_or_mouse(spec) {
        lighting_facts_skip_reason(spec, effect, enabled)
    } else if spec.capabilities.lighting {
        None
    } else {
        Some(format!("{} has no Chroma lighting capability in the catalog.", spec.name))
    }
}

/// Capability-only reason the performance Push action is off: no DPI, polling or power report can
/// be sent for this model in this build.
fn performance_capability_reason(spec: &DeviceSpec) -> Option<String> {
    if k64_pid_supported(spec.pid) {
        return Some("Kraken V4 has no published DPI, polling or power command in this build.".into());
    }
    let caps = &spec.capabilities;
    let kb_mouse = is_keyboard_or_mouse(spec);
    let facts = if kb_mouse {
        match device_facts(spec) {
            Some(f) => Some(f),
            None => return Some(format!("No public OpenRazer performance facts for {} in this build.", spec.name)),
        }
    } else {
        None
    };
    let dpi_ok = caps.dpi && (!kb_mouse || facts.map(|f| f.dpi).unwrap_or(false));
    let poll_ok = facts.and_then(|f| f.poll).is_some() || (!kb_mouse && !caps.polling_rates.is_empty());
    let idle_ok = if kb_mouse { facts.map(|f| f.idle_time).unwrap_or(false) } else { caps.wireless };
    if !dpi_ok && !poll_ok && !idle_ok {
        return Some("This device has no bus-writable performance fields in this build.".into());
    }
    None
}

/// Reason a saved or selected lighting state cannot be sent for this device, or None when a
/// confirmed command exists for that state. Keyboards, keypads and mice follow the OpenRazer
/// facts table (command family, LED, effect bit, lighting-off bit, static base for software
/// effects); 0x056B/0x056C use the confirmed Kraken V4 64-byte protocol; every other model
/// has no confirmed lighting command in this build.
fn lighting_facts_skip_reason(spec: &DeviceSpec, effect: &EffectSpec, enabled: bool) -> Option<String> {
    if k64_pid_supported(spec.pid) {
        return None;
    }
    if matches!(spec.brand, Brand::Logitech | Brand::RedDragon) {
        // Brand lighting uses the verified HID++ 0x8070 zones / EVision header commands.
        return if spec.capabilities.lighting {
            None
        } else {
            Some(format!("{} has no verified lighting control in this build.", spec.name))
        };
    }
    if is_keyboard_or_mouse(spec) {
        let Some(f) = device_facts(spec) else {
            return Some(format!("OpenRazer facts list no lighting command for {}.", spec.name));
        };
        if f.lighting.is_none() {
            return Some(format!(
                "OpenRazer facts list no whole-device lighting command for {}.",
                spec.name
            ));
        }
        let off = !enabled || effect.kind == EffectKind::Off;
        let bit = if off { openrazer_facts::FX_OFF } else { effect_bit(effect.kind) };
        if f.effects & bit == 0 {
            return Some(if off {
                format!("OpenRazer facts list no lighting-off command for {}.", spec.name)
            } else if effect.kind.is_software_rendered() {
                format!(
                    "OpenRazer facts list no static base colour command for software effects on {}.",
                    spec.name
                )
            } else {
                format!(
                    "OpenRazer facts list no {} effect command for {}.",
                    effect.kind.label(),
                    spec.name
                )
            });
        }
        return None;
    }
    Some(format!(
        "no confirmed lighting command in OpenRazer facts for {} ({}).",
        spec.name,
        spec.category.tag()
    ))
}

fn profile_device_name(key: &str) -> String {
    let pid = key
        .strip_prefix("det-")
        .or_else(|| key.strip_prefix("user-"))
        .and_then(|hex| u16::from_str_radix(hex, 16).ok());
    pid.and_then(catalog::spec_for_pid)
        .map(|s| s.name)
        .unwrap_or_else(|| key.to_string())
}

fn draw_mark(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let r = size * 0.46;
    painter.circle_filled(c, r, if light() { Color32::from_rgb(24, 26, 24) } else { input_bg() });
    painter.circle_stroke(c, r * 0.82, Stroke::new((size * 0.09).max(1.5), accent()));
    let bar = (size * 0.07).max(1.5);
    for (dx, top, bottom) in [(-0.30, -0.20, 0.20), (0.0, -0.36, 0.36), (0.30, -0.15, 0.22)] {
        let x = c.x + dx * size;
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(x - bar / 2.0, c.y + top * size), egui::pos2(x + bar / 2.0, c.y + bottom * size)),
            CornerRadius::same(1),
            accent(),
        );
    }
}

#[allow(dead_code)]
fn draw_logo(ui: &mut egui::Ui) {
    draw_mark(ui, 36.0);
}

/// Frame pacing: 60 Hz while a stream or macro preview runs; otherwise event driven.
const ACTIVE_FRAME_MS: u64 = 16;
/// Continuous startup frames let the GPU driver worker settle, after which on-demand frames idle.
const STARTUP_WARMUP_SECS: u64 = 3;

/// Studio auto-push: the composite frame follows edits while the Studio page is open.
/// Frames are coalesced to one every 220 ms and the final frame always arrives.
fn poll_studio_auto(app: &mut SynapsisApp, now: Instant) {
    if app.page != Page::Studio {
        return;
    }
    let target = app.studio_target.clone();
    let Some(dev) = app.device(&target).cloned() else { return };
    if app.studio_push_disable_reason(&target, &dev.spec).is_some() {
        return;
    }
    let sig = format!("{:?}|{}", app.data.studio, target);
    if app.studio_auto_sig.as_deref() == Some(sig.as_str()) {
        return;
    }
    const STUDIO_INTERVAL_MS: u64 = 220;
    if let Some(last) = app.studio_auto_last {
        if now.duration_since(last) < Duration::from_millis(STUDIO_INTERVAL_MS) {
            return;
        }
    }
    app.studio_auto_sig = Some(sig);
    app.studio_auto_last = Some(now);
    let iface = app.interface_for(&target);
    let payload = app.data.clone();
    match app.engine.apply_studio(&dev.spec, &app.data.studio, iface.as_ref(), &payload) {
        Ok(msg) => {
            app.studio_frames_pushed = app.studio_frames_pushed.saturating_add(1);
            app.engine.log(LogLevel::Info, format!("{}: Studio frame auto-sent: {msg}", dev.spec.name));
        }
        Err(err) => {
            let text = format!("{}: Studio frame auto-send failed: {err}", dev.spec.name);
            app.engine.log(LogLevel::Warn, text.clone());
            app.err(text);
        }
    }
}

impl eframe::App for SynapsisApp {

    /// Opaque theme background for the window surface. eframe's default clear colour is a
    /// near-black translucent grey (12, 12, 12, 180), which can show as a dark flash on a new
    /// frame. Clearing to the same colour the panels paint removes that dark frame.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        frame_clear_color()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame).as_secs_f32().min(2.0);
        self.last_frame = now;
        // Theme: pick up System color changes from a Windows setting-change broadcast (while
        // focused or not), on focus regain, and changes that came from a backup import or reset.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let system_changed = self.watcher.take_theme_change();
        self.refresh_system_theme(ctx, focused, system_changed);
        self.sync_theme_from_data(ctx);
        // Round 21: drain recovery notices queued by guarded background threads (crash guard)
        // and show each one as a short notice. The app keeps running.
        for rec in crate::crash::take_recoveries() {
            self.engine.log(
                LogLevel::Warn,
                format!("Recovered from an internal error in the {}: {}. The app keeps running.", rec.area, rec.message),
            );
            self.err(format!(
                "Recovered from an internal error in the {}: {}. The app keeps running.",
                rec.area,
                crate::crash::short(&rec.message)
            ));
        }
        // Start hidden: hide the window with the Desktop Window Manager cloak on the first
        // frame, while eframe's first-frame show is still in the same event loop pass, so it is
        // never drawn on screen. Nothing is moved off screen or minimized. Tray Open (or a
        // second launch) uncloaks it.
        if self.start_hidden_startup {
            self.start_hidden_startup = false;
            self.hidden_in_tray = true;
            if !crate::tray::set_main_window_cloaked(true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            self.trim_working_set();
        }
        // Close button / Alt+F4: hide to tray instead of exiting. Only the tray menu's
        // Exit Synapsis (or an OS shutdown) sets allow_exit and closes the process for real.
        // The window is cloaked with DWM: it keeps its normal style, size and place, stays
        // paintable so the renderer idles (a hidden window spins in its redraw loop), and is
        // never minimized. If the cloak call fails, the plain hide command is the fallback.
        // Minimizing a window with no taskbar button left a small title-bar frame at the
        // bottom-left corner above the taskbar, so this path never minimizes.
        let tray_can_hide = cfg!(windows) || self.tray_rx.is_some();
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_exit && !tray_can_hide {
            // Linux without a StatusNotifier tray host: closing the window exits the app
            // instead of hiding it where it could not be reopened.
            self.clipper.stop_all();
            self.allow_exit = true;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_exit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !crate::tray::set_main_window_cloaked(true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            self.hidden_in_tray = true;
            self.engine.stop_kraken_stream("window hid in the tray");
            self.window_dirty = false;
            let _ = save_window_state(&self.store.dir, &self.window_state);
            let _ = self.store.save_now(&self.data);
            self.engine.log(
                LogLevel::Info,
                format!(
                    "Tray: close button hid the window to the tray; process {} keeps running. Saved window {}x{} at ({}, {}), maximised={}, page '{}'.",
                    std::process::id(), self.window_state.width as i32, self.window_state.height as i32, self.window_state.x as i32, self.window_state.y as i32, self.window_state.maximized, self.page.key()
                ),
            );
            self.trim_working_set();
        }
        // Quiet startup update check: once per run, before the first frame is drawn.
        if !self.startup_update_started {
            self.startup_update_started = true;
            self.start_update_check(false);
        }
        self.poll_update_check(ctx);
        // Tray icon events. The tray thread wakes the UI with ctx.request_repaint().
        let tray_events: Vec<crate::tray::TrayEvent> = self.tray_rx.as_ref().map(|rx| {
            let mut out = Vec::new();
            while let Ok(ev) = rx.try_recv() { out.push(ev); }
            out
        }).unwrap_or_default();
        for ev in tray_events {
            match ev {
                crate::tray::TrayEvent::Open => {
                    self.open_main_window(ctx);
                    // Run fresh scans soon after the window comes back from the tray.
                    self.last_process_scan = now - Duration::from_secs(60);
                    self.last_companion_scan = now - Duration::from_secs(60);
                    self.engine.log(
                        LogLevel::Info,
                        format!(
                            "Tray: Open Synapsis selected (left/double click or menu); window restored to page '{}' ({}x{} {}, maximised={}).",
                            self.page.key(),
                            self.window_state.width as i32,
                            self.window_state.height as i32,
                            if self.window_geometry_known {
                                format!("at ({}, {})", self.window_state.x as i32, self.window_state.y as i32)
                            } else {
                                "at its current place".to_string()
                            },
                            self.window_state.maximized
                        ),
                    );
                }
                crate::tray::TrayEvent::CheckUpdates => {
                    self.engine.log(LogLevel::Info, "Tray: Check For Updates selected.");
                    self.start_update_check(true);
                }
                crate::tray::TrayEvent::Exit => {
                    self.engine.log(LogLevel::Info, "Tray: Exit Synapsis selected; closing window and exiting the process (no tray icon or process left).");
                    self.clipper.stop_all();
                    self.allow_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // Linux: an open request from the single-instance socket (a second launch) shows and
        // focuses the running window, with or without a StatusNotifier tray host.
        #[cfg(target_os = "linux")]
        if crate::tray::take_open_request() {
            self.open_main_window(ctx);
            self.last_process_scan = now - Duration::from_secs(60);
            self.last_companion_scan = now - Duration::from_secs(60);
            self.engine.log(
                LogLevel::Info,
                "Second launch: the running instance received the open request; window restored and focused.".to_string(),
            );
        }
        // First-run FFmpeg check: while the modal is open it blocks the whole app. No page is
        // drawn or interactive until the check passes; the modal polls its download thread.
        if self.ffmpeg_modal.is_some() {
            ffmpeg_setup::modal_update(self, ctx);
            return;
        }
        // Full-rate animation runs only while a stream, macro preview or startup warm-up is
        // active. Pointer movement and scrolling draw one frame per input event through egui;
        // they do not start a continuous 60 fps redraw burst.
        let animating = now < self.warmup_until
            || self.engine.kraken_stream_active()
            || self.macro_play_started.is_some();
        self.anim_time += elapsed;
        // Background scans: a cheap process scan every 3 s (game detection, auto-switch rules)
        // and the Razer + Chroma SDK app scan every 12 s while a game or Razer Synapse runs.
        // While the window is idle with none of those, the cadence slows down: the process
        // scan every 6 s and the companion-app scan every 30 s (that scan lists the modules of
        // every process and costs about 100 ms). A Chroma SDK app such as a desktop wallpaper
        // is common while idle and does not keep the fast cadence; a newly started or stopped
        // Chroma app is still picked up by the next 30 s scan. Both scans pause while hidden in
        // the tray and resume as soon as the window opens.
        const PROCESS_SCAN_ACTIVE_SECS: u64 = 3;
        const PROCESS_SCAN_IDLE_SECS: u64 = 6;
        const COMPANION_SCAN_ACTIVE_SECS: u64 = 12;
        const COMPANION_SCAN_IDLE_SECS: u64 = 30;
        let game_active = self.engine.game_running().is_some();
        let companion_active = game_active || !self.razer_apps.is_empty();
        let proc_secs = if game_active { PROCESS_SCAN_ACTIVE_SECS } else { PROCESS_SCAN_IDLE_SECS };
        let comp_secs = if companion_active { COMPANION_SCAN_ACTIVE_SECS } else { COMPANION_SCAN_IDLE_SECS };
        if !self.hidden_in_tray {
            let companion_due = now.duration_since(self.last_companion_scan) >= Duration::from_secs(comp_secs);
            let process_due = now.duration_since(self.last_process_scan) >= Duration::from_secs(proc_secs);
            if companion_due && !self.bg_scan.in_flight() {
                if self.bg_scan.request(true) {
                    self.last_companion_scan = now;
                    self.last_process_scan = now;
                }
            } else if process_due && !self.bg_scan.in_flight() {
                if self.bg_scan.request(false) {
                    self.last_process_scan = now;
                }
            }
        }
        self.poll_bg_scan();
        if self.watcher.take_change() {
            // Round 21: HID hotplug refresh is guarded; a panic is logged and shown, not fatal.
            if let Err(msg) = crate::crash::guard("HID hotplug refresh", || {
                crate::crash::maybe_panic("hid");
                self.hotplug_refresh("USB device event");
            }) {
                self.engine.log(
                    LogLevel::Warn,
                    format!("Recovered from an internal error in HID hotplug refresh: {msg}. The app keeps running and re-scans on the next device event."),
                );
                self.err(format!("HID hotplug error recovered: {}. The app keeps running.", crate::crash::short(&msg)));
            }
        }
        if !self.watcher.is_armed() && !self.hidden_in_tray && now.duration_since(self.last_hid_fallback_scan) >= Duration::from_secs(5) {
            self.last_hid_fallback_scan = now;
            if let Err(msg) = crate::crash::guard("HID hotplug refresh", || {
                self.hotplug_refresh("periodic re-scan");
            }) {
                self.engine.log(
                    LogLevel::Warn,
                    format!("Recovered from an internal error in the periodic HID re-scan: {msg}. The app keeps running."),
                );
                self.err(format!("HID re-scan error recovered: {}. The app keeps running.", crate::crash::short(&msg)));
            }
        }
        self.poll_dongle_link_probe();
        shell::tick_shortcuts(self, ctx, now);
        if let Some(err) = self.engine.take_macro_error() {
            self.err(err);
        }
        macros::tick_macro_triggers(self, ctx, now);
        // Round 21: bridge and visualizer ticks are guarded; a panic stops that feature only.
        if let Err(msg) = crate::crash::guard("Chroma Connect bridge", || {
            crate::crash::maybe_panic("bridge");
            connect::bridge_tick(self, ctx, now);
        }) {
            crate::driver::chroma_bridge::stop_bridge();
            self.bridge_registered = false;
            self.bridge_active = false;
            self.bridge_armed = false;
            self.bridge_error = Some("The bridge stopped after an internal error. The app keeps running; turn the bridge off and on to restart it.".into());
            self.engine.log(
                LogLevel::Warn,
                format!("Recovered from an internal error in the Chroma Connect bridge: {msg}. The bridge was stopped; the app keeps running."),
            );
            self.err(format!("Chroma Connect bridge error recovered; the bridge was stopped. ({})", crate::crash::short(&msg)));
        }
        if let Err(msg) = crate::crash::guard("Chroma Visualizer", || {
            visualizer::tick(self, ctx, now);
        }) {
            self.viz_on = false;
            self.viz_loop = None;
            self.viz_error = Some(format!("The visualizer stopped after an internal error: {msg}"));
            self.engine.log(
                LogLevel::Warn,
                format!("Recovered from an internal error in the Chroma Visualizer: {msg}. The visualizer was stopped; the app keeps running."),
            );
            self.err(format!("Visualizer error recovered; it was stopped. ({})", crate::crash::short(&msg)));
        }
        if self.engine.kraken_stream_active() && !matches!(self.page, Page::Devices | Page::Effects) {
            self.engine.stop_kraken_stream("left the lighting page");
        }
        if let Err(msg) = crate::crash::guard("HID stream", || {
            crate::crash::maybe_panic("hid");
            if let Some(err) = self.engine.poll_kraken_stream(&self.data) {
                self.err(err);
            }
            self.engine.poll_kraken_lighting_retry(&self.data);
        }) {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.engine.stop_kraken_stream("internal error in HID streaming");
            }));
            self.engine.log(
                LogLevel::Warn,
                format!("Recovered from an internal error in HID streaming: {msg}. The stream was stopped; the app keeps running."),
            );
            self.err(format!("HID stream error recovered; the stream was stopped. ({})", crate::crash::short(&msg)));
        }
        let dongle_present = self.devices.iter().any(|d| d.origin == DeviceOrigin::Detected && d.spec.pid == 0x056C && !d.interfaces.is_empty());
        if dongle_present && !self.hidden_in_tray && self.dongle_probe_rx.is_none() && now.duration_since(self.last_dongle_check) >= Duration::from_secs(10) {
            self.start_dongle_link_probe();
        }
        // Round 16 game clipping: replay buffer arming, hotkeys and notices.
        let mut clip_repaint: Option<Duration> = None;
        {
            let mut clip_cfg = self.data.settings.clips.clone();
            let ffmpeg = self.ffmpeg_path();
            // FFmpeg missing (first-run Skip, or the user removed it): every feature that needs
            // FFmpeg stays off. No buffer start, no recording, no clip hotkeys, and no queued
            // clip request fires later when FFmpeg appears. The Clips and Global Shortcuts
            // tabs mark these features as needing FFmpeg and offer the Set up FFmpeg button.
            if ffmpeg.is_none() {
                clip_cfg.buffer_enabled = false;
                if self.clipper.is_buffering() || self.clipper.is_recording() {
                    self.clipper.stop_all();
                }
                self.clipper.buffer_failed = None;
                self.clipper.cancel_queued_actions();
            }
            // Round 21: the clip engine tick is guarded; a panic stops the buffer, logs it,
            // shows a short notice and the app keeps running (the buffer re-arms on a later tick).
            let notices = match crate::crash::guard("clip engine", || {
                crate::crash::maybe_panic("clip");
                self.clipper.tick(&clip_cfg, &self.store.dir, ffmpeg.as_deref())
            }) {
                Ok(notices) => notices,
                Err(msg) => {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.clipper.stop_all()));
                    self.engine.log(
                        LogLevel::Warn,
                        format!("Recovered from an internal error in the clip engine: {msg}. The replay buffer was stopped; the app keeps running."),
                    );
                    self.err(format!("Clip engine error recovered; the buffer was stopped. ({})", crate::crash::short(&msg)));
                    Vec::new()
                }
            };
            for n in notices {
                match n.kind {
                    crate::clipper::NoticeKind::Saved => self.notify_clip_saved(&n.text),
                    crate::clipper::NoticeKind::Error => {
                        self.engine.log(LogLevel::Warn, format!("Clipping: {}", n.text));
                        self.err(n.text);
                    }
                    crate::clipper::NoticeKind::Log => {
                        self.engine.log(LogLevel::Info, format!("Clipping: {}", n.text));
                    }
                    crate::clipper::NoticeKind::Info => {
                        self.engine.log(LogLevel::Info, format!("Clipping: {}", n.text));
                        if clip_cfg.show_notice {
                            self.info(n.text);
                        }
                    }
                }
            }
            // Poll rates match what the work needs: 120 ms only while the buffer, a recording or
            // an extra global shortcut is active; otherwise 250 ms for the manual clip hotkeys,
            // and nothing at all while the window is hidden in the tray. A replay buffer that
            // is only armed for games (enabled, no game running, buffer not started) is not
            // capture activity: it no longer keeps the window repainting 8 times a second.
            if !self.hidden_in_tray {
                let shortcuts_active = !self.data.settings.global_shortcuts.is_empty();
                let capture_active = self.clipper.is_buffering() || self.clipper.is_recording() || self.clipper.pending_save();
                if capture_active || shortcuts_active {
                    clip_repaint = Some(Duration::from_millis(120));
                } else if ffmpeg.is_some() {
                    clip_repaint = Some(Duration::from_millis(250));
                }
            }
        }
        self.store.maybe_autosave(&self.data);
        self.handle_input(ctx);
        // Coalesced auto-apply of changed settings (leading and trailing write per device).
        self.poll_auto_apply(now);
        // Color On Key Press / Color On Click: raw input listener lifecycle, mouse click job
        // and the RedDragon live stream (brush animation and/or key press highlights).
        self.sync_raw_input();
        self.sync_mouse_click();
        self.sync_rd_live();
        // Auto-push the Studio composite frame when it changes and the target can take frames.
        poll_studio_auto(self, now);

        self.render_chrome(ctx);
        self.render_toast(ctx);
        self.render_modals(ctx);
        self.render_razer_warning(ctx);
        self.capture_window_geometry(ctx);
        if self.window_dirty && now.duration_since(self.window_last_save) >= Duration::from_millis(800) {
            self.window_last_save = now;
            self.window_dirty = false;
            if let Err(err) = save_window_state(&self.store.dir, &self.window_state) {
                self.engine.log(LogLevel::Warn, format!("Window state was not saved: {err}"));
            }
        }

        if animating {
            ctx.request_repaint_after(Duration::from_millis(ACTIVE_FRAME_MS));
            return;
        }
        if self.startup_trim_after_warmup {
            self.startup_trim_after_warmup = false;
            if self.hidden_in_tray {
                self.trim_working_set();
            }
        }
        // Event-driven idle: wake only for the next real due time. No fixed 1 Hz tick and no
        // background timer when nothing is due.
        let mut wake: Option<Duration> = None;
        let mut need = |d: Duration| {
            wake = Some(wake.map_or(d, |w| w.min(d)));
        };
        if let Some(toast) = &self.toast {
            need(Duration::from_secs(5).saturating_sub(toast.at.elapsed()).max(Duration::from_millis(1)));
        }
        if let Some(d) = clip_repaint {
            need(d);
        }
        if !self.auto_due.is_empty() {
            need(Duration::from_millis(60));
        }
        if self.window_dirty {
            need(Duration::from_millis(800).saturating_sub(now.duration_since(self.window_last_save)).max(Duration::from_millis(1)));
        }
        if self.data.macros.iter().any(|m| m.trigger.is_bound()) {
            need(Duration::from_millis(50).saturating_sub(now.duration_since(self.last_macro_trigger_poll)).max(Duration::from_millis(1)));
        }
        if !self.data.settings.global_shortcuts.is_empty() {
            // Poll shortcuts even while hidden in the tray so "Open Synapsis window" works.
            need(Duration::from_millis(100).saturating_sub(now.duration_since(self.last_shortcut_poll)).max(Duration::from_millis(1)));
        }
        if self.store.dirty {
            if let Some(last) = self.store.last_saved {
                need(Duration::from_millis(900).saturating_sub(last.elapsed()).max(Duration::from_millis(1)));
            } else {
                need(Duration::from_millis(1));
            }
        }
        if !self.hidden_in_tray {
            if !self.bg_scan.in_flight() {
                let next_proc = Duration::from_secs(proc_secs).saturating_sub(now.duration_since(self.last_process_scan));
                let next_comp = Duration::from_secs(comp_secs).saturating_sub(now.duration_since(self.last_companion_scan));
                need(next_proc.min(next_comp).max(Duration::from_millis(1)));
            }
            if dongle_present && self.dongle_probe_rx.is_none() {
                need(Duration::from_secs(10).saturating_sub(now.duration_since(self.last_dongle_check)).max(Duration::from_millis(1)));
            }
            if !self.watcher.is_armed() {
                need(Duration::from_secs(5).saturating_sub(now.duration_since(self.last_hid_fallback_scan)).max(Duration::from_millis(1)));
            }
        }
        if let Some(d) = wake {
            ctx.request_repaint_after(d.max(Duration::from_millis(1)));
        } else {
            // Always keep one long wake scheduled. With no repaint deadline at all, the wgpu
            // event loop on Windows spins a core at 100% while a window is not minimised.
            ctx.request_repaint_after(Duration::from_secs(3600));
        }
    }


    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Close every live path before the process ends: end RedDragon live colours (0x13) and
        // stop the animation worker, stop the Kraken frame stream, close the
        // held Kraken HID session, release any keys held by a running live macro, save state and
        // save the window geometry for the next run.
        // Stop the read-only raw input listener and the Color On Click worker (it restores
        // the stored mouse zone lighting with read-back) before the live worker ends.
        self.raw_input = None;
        self.mouse_click.shutdown();
        self.log_mouse_click_events();
        self.rd_live.shutdown();
        self.log_rd_live_events();
        self.engine.stop_kraken_stream("application closed");
        self.engine.k64_reset_session();
        // Terminate the THX V3 binding and unload its native library while the process is still
        // healthy; leaving it for process teardown raised 0xc000000d after any THX read/write.
        crate::driver::thx::shutdown();
        self.engine.cancel_macro();
        self.window_dirty = false;
        if let Err(err) = save_window_state(&self.store.dir, &self.window_state) {
            self.engine.log(LogLevel::Warn, format!("Window state was not saved on exit: {err}"));
        }
        if let Err(err) = self.store.save_now(&self.data) {
            self.engine.log(LogLevel::Warn, format!("State was not saved on exit: {err}"));
        }
        self.engine.log(
            LogLevel::Info,
            format!(
                "Application closed: lighting streams stopped, held HID sessions closed, window {}x{} at ({}, {}) maximised={} saved, last page '{}' saved.",
                self.window_state.width as i32, self.window_state.height as i32, self.window_state.x as i32, self.window_state.y as i32, self.window_state.maximized, self.page.key()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_device_name_strips_only_the_razer_brand() {
        assert_eq!(SynapsisApp::short_device_name("Razer Kraken V4"), "Kraken V4");
        assert_eq!(SynapsisApp::short_device_name("Razer BlackWidow V4 Pro"), "BlackWidow V4 Pro");
        assert_eq!(SynapsisApp::short_device_name("Kraken V4"), "Kraken V4");
    }

    #[test]
    fn detail_tabs_hide_empty_pages_and_show_mic_only_for_kraken_v4() {
        let wired = catalog::spec_for_pid(0x056B).expect("kraken wired");
        let dongle = catalog::spec_for_pid(0x056C).expect("kraken dongle");
        let expected = vec![DeviceDetailTab::Lighting, DeviceDetailTab::Audio, DeviceDetailTab::Mic, DeviceDetailTab::Info];
        assert_eq!(visible_detail_tabs(&wired), expected);
        assert_eq!(visible_detail_tabs(&dongle), expected);
        assert!(!expected.contains(&DeviceDetailTab::Performance));
        assert!(!expected.contains(&DeviceDetailTab::Controls));
        // The Lighting tab is always first, so a hidden selection has a valid fallback.
        assert_eq!(expected.first(), Some(&DeviceDetailTab::Lighting));
        // A keyboard keeps Performance and Controls, and has no Mic tab.
        let kb = catalog::spec_for_pid(0x028D).expect("blackwidow");
        let kb_tabs = visible_detail_tabs(&kb);
        assert!(kb_tabs.contains(&DeviceDetailTab::Performance), "{kb_tabs:?}");
        assert!(kb_tabs.contains(&DeviceDetailTab::Controls), "{kb_tabs:?}");
        assert!(!kb_tabs.contains(&DeviceDetailTab::Mic), "{kb_tabs:?}");
        assert_eq!(kb_tabs.first(), Some(&DeviceDetailTab::Lighting));
        // Razer Ornata V3: 10-zone lighting keyboard with no DPI, polling, game mode, remap or
        // macro controls, so only Lighting and Info show (no empty Performance/Controls pages).
        let ornata = catalog::spec_for_pid(0x02A1).expect("ornata v3");
        let ornata_tabs = visible_detail_tabs(&ornata);
        assert_eq!(ornata_tabs, vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info], "{ornata_tabs:?}");
        // Another headset has no confirmed audio command, so its Audio tab is hidden (no empty page).
        let other_headset = catalog::spec_for_pid(0x0510).expect("kraken 7.1 v2");
        let hs_tabs = visible_detail_tabs(&other_headset);
        assert_eq!(hs_tabs, vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info], "{hs_tabs:?}");
        assert!(!hs_tabs.contains(&DeviceDetailTab::Audio), "{hs_tabs:?}");
        assert!(!hs_tabs.contains(&DeviceDetailTab::Mic), "{hs_tabs:?}");
    }

    #[test]
    fn detail_tabs_hide_empty_pages_for_second_and_third_headset_models() {
        // Two more headsets and a third model: all have no confirmed audio/mic, DPI or control
        // commands in this build, so only Lighting and Info show (no empty tabs).
        for (pid, label) in [(0x0504u16, "Kraken 7.1 Chroma"), (0x0520, "Kraken Tournament Edition"), (0x0F19, "Kraken Kitty Edition")] {
            let spec = catalog::spec_for_pid(pid).unwrap_or_else(|| panic!("{label} {pid:#06x} in catalog"));
            let tabs = visible_detail_tabs(&spec);
            assert_eq!(tabs, vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info], "{label} {pid:#06x}: {tabs:?}");
            assert!(!tabs.contains(&DeviceDetailTab::Audio), "{label}: no empty Audio tab");
            assert!(!tabs.contains(&DeviceDetailTab::Mic), "{label}: no empty Mic tab");
            assert!(!tabs.contains(&DeviceDetailTab::Performance), "{label}: no empty Performance tab");
            assert!(!tabs.contains(&DeviceDetailTab::Controls), "{label}: no empty Controls tab");
            assert_eq!(tabs.first(), Some(&DeviceDetailTab::Lighting), "{label}: Lighting is the fallback");
        }
        // A non-Kraken mouse still gets Performance and Controls and hides Audio and Mic.
        let mouse = catalog::spec_for_pid(0x00B2).expect("DeathAdder V3");
        let mouse_tabs = visible_detail_tabs(&mouse);
        assert!(mouse_tabs.contains(&DeviceDetailTab::Performance), "{mouse_tabs:?}");
        assert!(mouse_tabs.contains(&DeviceDetailTab::Controls), "{mouse_tabs:?}");
        assert!(!mouse_tabs.contains(&DeviceDetailTab::Audio), "{mouse_tabs:?}");
        assert!(!mouse_tabs.contains(&DeviceDetailTab::Mic), "{mouse_tabs:?}");
    }

    #[test]
    fn probe_driven_tabs_show_only_services_that_answered() {
        let wired = catalog::spec_for_pid(0x056B).expect("kraken wired");
        let mut answered = driver::DeviceProbe::default();
        answered.pid = 0x056B;
        answered.lighting_answered = true;
        answered.audio_answered = 4;
        answered.mic_answered = 3;
        assert_eq!(
            visible_detail_tabs_with_probe(&wired, Some(&answered)),
            vec![DeviceDetailTab::Lighting, DeviceDetailTab::Audio, DeviceDetailTab::Mic, DeviceDetailTab::Info]
        );
        // A probe with no answers hides every service tab, even when the known-model table
        // would show them. Info stays as the only fallback page.
        let none = driver::DeviceProbe { pid: 0x056C, name: "Razer Kraken V4".into(), ..Default::default() };
        let dongle = catalog::spec_for_pid(0x056C).expect("kraken dongle");
        assert_eq!(visible_detail_tabs_with_probe(&dongle, Some(&none)), vec![DeviceDetailTab::Info]);
        // Audio answered but mic did not: Audio shows, Mic stays hidden.
        let audio_only = driver::DeviceProbe { pid: 0x056B, lighting_answered: true, audio_answered: 2, ..Default::default() };
        assert_eq!(
            visible_detail_tabs_with_probe(&wired, Some(&audio_only)),
            vec![DeviceDetailTab::Lighting, DeviceDetailTab::Audio, DeviceDetailTab::Info]
        );
        // A headset whose known table hints Lighting only keeps Lighting if the probe answered it.
        let other = catalog::spec_for_pid(0x0510).expect("other headset");
        let no_light = driver::DeviceProbe { pid: 0x0510, ..Default::default() };
        assert_eq!(visible_detail_tabs_with_probe(&other, Some(&no_light)), vec![DeviceDetailTab::Info]);
        let light = driver::DeviceProbe { pid: 0x0510, lighting_answered: true, ..Default::default() };
        assert_eq!(visible_detail_tabs_with_probe(&other, Some(&light)), vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info]);
        // Without a probe (snapshot hook) the known-model hint is still the fallback.
        assert_eq!(visible_detail_tabs_with_probe(&wired, None), visible_detail_tabs(&wired));
        // Ornata V3 whose lighting GETs answered: Lighting + Info only, no Performance/Controls.
        let ornata = catalog::spec_for_pid(0x02A1).expect("ornata v3");
        let lit = driver::DeviceProbe { pid: 0x02A1, lighting_answered: true, ..Default::default() };
        assert_eq!(
            visible_detail_tabs_with_probe(&ornata, Some(&lit)),
            vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info]
        );
        // Ornata V3 whose lighting GETs did not answer: Info is the only fallback page.
        let silent = driver::DeviceProbe { pid: 0x02A1, ..Default::default() };
        assert_eq!(visible_detail_tabs_with_probe(&ornata, Some(&silent)), vec![DeviceDetailTab::Info]);
    }

    #[test]
    fn dongle_no_link_errors_are_named_for_queueing() {
        let dongle = catalog::spec_for_pid(0x056C).unwrap();
        let wired = catalog::spec_for_pid(0x056B).unwrap();
        assert!(SynapsisApp::is_dongle_no_link_error(&dongle, driver::K64_NO_LINKED_HEADSET));
        assert!(SynapsisApp::is_dongle_no_link_error(&dongle, "Kraken connect: The headset did not answer through the wireless dongle."));
        assert!(!SynapsisApp::is_dongle_no_link_error(&wired, driver::K64_NO_LINKED_HEADSET));
        assert!(!SynapsisApp::is_dongle_no_link_error(&dongle, "Audio Guard is ON."));
    }

    #[test]
    fn machine_status_line_reports_real_detected_headset_and_link_state() {
        let both = [0x056B, 0x056C];
        let linked = machine_status_line(&both, &DongleLinkState::Linked);
        assert!(linked.contains("2 devices connected"), "{linked}");
        assert!(linked.contains("base 0x056B present, dongle 0x056C present"), "{linked}");
        assert!(linked.contains("wireless headset linked to dongle: yes (link check got a reply)"), "{linked}");
        let not_linked = machine_status_line(&both, &DongleLinkState::NotLinked);
        assert!(not_linked.contains("wireless headset linked to dongle: no (link check got no answer)"), "{not_linked}");
        // Base only: no dongle, so no wireless link statement.
        let base_only = machine_status_line(&[0x056B], &DongleLinkState::NoDongle);
        assert!(base_only.contains("1 device connected"), "{base_only}");
        assert!(base_only.contains("base 0x056B present, dongle 0x056C not present"), "{base_only}");
        assert!(!base_only.contains("wireless headset"), "{base_only}");
        // Dongle only: the link state names the headset or why it was not checked.
        let dongle_only = machine_status_line(&[0x056C], &DongleLinkState::Blocked("Audio Guard is ON.".into()));
        assert!(dongle_only.contains("base 0x056B not present, dongle 0x056C present"), "{dongle_only}");
        assert!(dongle_only.contains("wireless headset linked to dongle: not checked (Audio Guard is ON.)"), "{dongle_only}");
        let unknown = machine_status_line(&[0x056C], &DongleLinkState::Unknown("Wrong HID collection selected.".into()));
        assert!(unknown.contains("not checked (Wrong HID collection selected.)"), "{unknown}");
        let checking = machine_status_line(&[0x056C], &DongleLinkState::Checking);
        assert!(checking.contains("wireless headset linked to dongle: checking..."), "{checking}");
        // Empty state.
        let empty = machine_status_line(&[], &DongleLinkState::NoDongle);
        assert!(empty.contains("0 devices connected"), "{empty}");
        assert!(empty.contains("no Kraken V4 headset (no base 0x056B, no dongle 0x056C)"), "{empty}");
        assert!(!empty.contains("wireless headset"), "{empty}");
        // Another Razer model only: counted, but no Kraken V4 headset.
        let other = machine_status_line(&[0x028D], &DongleLinkState::NoDongle);
        assert!(other.contains("1 device connected"), "{other}");
        assert!(other.contains("no Kraken V4 headset (no base 0x056B, no dongle 0x056C)"), "{other}");
    }

    #[test]
    fn dongle_probe_results_apply_only_to_the_current_generation() {
        let (tx, rx) = mpsc::channel();
        tx.send((4u64, driver::WirelessLinkState::NotLinked)).unwrap();
        let mut link = DongleLinkState::Checking;
        let stale = rx.try_recv().unwrap();
        assert!(!apply_dongle_probe_result(&mut link, 5, stale), "stale generation must be ignored");
        assert_eq!(link, DongleLinkState::Checking);
        tx.send((5u64, driver::WirelessLinkState::Linked)).unwrap();
        let current = rx.try_recv().unwrap();
        assert!(apply_dongle_probe_result(&mut link, 5, current));
        assert_eq!(link, DongleLinkState::Linked);
        tx.send((5u64, driver::WirelessLinkState::NotLinked)).unwrap();
        let current = rx.try_recv().unwrap();
        assert!(apply_dongle_probe_result(&mut link, 5, current));
        assert_eq!(link, DongleLinkState::NotLinked);
        // A long HID collection error is shortened for the compact line.
        tx.send((
            5u64,
            driver::WirelessLinkState::Unknown(
                "Wrong HID collection selected (usage page 0x0001, usage 0x0006). Choose usage page 0xFF14, usage 1 in the device Info tab.".into(),
            ),
        ))
        .unwrap();
        let current = rx.try_recv().unwrap();
        assert!(apply_dongle_probe_result(&mut link, 5, current));
        assert_eq!(link, DongleLinkState::Unknown("wrong HID collection selected".into()));
        // Guard reasons use short text on the strip.
        assert_eq!(short_link_block_reason(&driver::BlockReason::AudioGuard), "Audio Guard is ON");
        assert_eq!(short_link_block_reason(&driver::BlockReason::SynapseRunning), "Razer Synapse is running");
        assert_eq!(
            short_link_block_reason(&driver::BlockReason::GameRunning("cod.exe".into())),
            "a game is running and Pause writes in games is ON"
        );
        assert_eq!(short_link_block_reason(&driver::BlockReason::MissingInterface), "no live HID interface is selected");
        // A closed channel is detected (the next poll clears the receiver and lets a probe restart).
        drop(tx);
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
    }

    #[test]
    fn lighting_gate_follows_openrazer_facts_and_reports_reason() {
        // BlackWidow V4 Pro (0x028D): extended matrix with all hardware effects; software
        // effects use the static base colour command, so they pass the gate.
        let bw = catalog::spec_for_pid(0x028D).unwrap();
        assert!(lighting_facts_skip_reason(&bw, &EffectSpec::preset(EffectKind::Wave), true).is_none());
        assert!(lighting_facts_skip_reason(&bw, &EffectSpec::preset(EffectKind::Sweep), true).is_none());
        assert!(lighting_facts_skip_reason(&bw, &EffectSpec::preset(EffectKind::Off), true).is_none());
        // Orbweaver Chroma (0x0207): static only, no Wave and no lighting-off command.
        let orb = catalog::spec_for_pid(0x0207).unwrap();
        assert!(lighting_facts_skip_reason(&orb, &EffectSpec::preset(EffectKind::Static), true).is_none());
        let wave = lighting_facts_skip_reason(&orb, &EffectSpec::preset(EffectKind::Wave), true).unwrap_or_default();
        assert!(wave.contains("no Wave effect command"), "{wave}");
        let off = lighting_facts_skip_reason(&orb, &EffectSpec::preset(EffectKind::Static), false).unwrap_or_default();
        assert!(off.contains("no lighting-off command"), "{off}");
        // DeathAdder V3 (0x00B2): facts list no whole-device lighting command.
        let da = catalog::spec_for_pid(0x00B2).unwrap();
        let da_reason = lighting_facts_skip_reason(&da, &EffectSpec::preset(EffectKind::Static), true).unwrap_or_default();
        assert!(da_reason.contains("no whole-device lighting command"), "{da_reason}");
        // Kraken V4 (0x056B): confirmed 64-byte protocol, never skipped.
        let kraken = catalog::spec_for_pid(0x056B).unwrap();
        assert!(lighting_facts_skip_reason(&kraken, &EffectSpec::preset(EffectKind::Wave), true).is_none());
        assert!(lighting_facts_skip_reason(&kraken, &EffectSpec::preset(EffectKind::Off), false).is_none());
    }

    #[test]
    fn push_disable_reasons_match_what_can_really_be_sent() {
        // Lighting: a model without the selected effect command is disabled with the reason.
        let bw = catalog::spec_for_pid(0x028D).unwrap();
        assert!(lighting_push_capability_reason(&bw, &EffectSpec::preset(EffectKind::Wave), true).is_none());
        let orb = catalog::spec_for_pid(0x0207).unwrap();
        let orb_wave = lighting_push_capability_reason(&orb, &EffectSpec::preset(EffectKind::Wave), true).unwrap_or_default();
        assert!(orb_wave.contains("no Wave effect command"), "{orb_wave}");
        let da = catalog::spec_for_pid(0x00B2).unwrap();
        let da_reason = lighting_push_capability_reason(&da, &EffectSpec::preset(EffectKind::Static), true).unwrap_or_default();
        assert!(da_reason.contains("no whole-device lighting command"), "{da_reason}");
        let kraken = catalog::spec_for_pid(0x056B).unwrap();
        assert!(lighting_push_capability_reason(&kraken, &EffectSpec::preset(EffectKind::Wave), true).is_none());
        // Performance: DeathAdder V3 has DPI and polling; Kraken V4 has no performance writes.
        assert!(performance_capability_reason(&da).is_none());
        let kraken_reason = performance_capability_reason(&kraken).unwrap_or_default();
        assert!(kraken_reason.contains("no published DPI, polling or power command"), "{kraken_reason}");
    }

    fn rule(program: &str, profile_id: &str, restore: bool) -> ProfileRuleMatch {
        ProfileRuleMatch {
            program: program.into(),
            label: program.into(),
            profile_id: profile_id.into(),
            restore_on_exit: restore,
        }
    }

    fn names(id: &str) -> Option<String> {
        match id {
            "A" => Some("Default".into()),
            "B" => Some("Late Night".into()),
            "C" => Some("Work".into()),
            _ => None,
        }
    }

    fn state_after_load(program: &str, profile: &str, previous: &str, restore: bool) -> AutoSwitchState {
        AutoSwitchState {
            program: program.into(),
            label: program.into(),
            profile_id: profile.into(),
            previous_profile: previous.into(),
            restore_on_exit: restore,
        }
    }

    #[test]
    fn auto_switch_loads_on_start_and_restores_on_exit() {
        let d = decide_auto_switch(true, None, Some(rule("notepad.exe", "B", true)), "A", &names);
        assert_eq!(d.load, Some(("B".to_string(), false)));
        let st = d.state.expect("state after load");
        assert_eq!(st.previous_profile, "A");
        assert_eq!(d.toast, "notepad.exe is running: switched to profile 'Late Night'");
        let reason = d.reason.unwrap_or_default();
        assert!(reason.contains("Loaded automatically because notepad.exe is running"), "{reason}");
        assert!(reason.contains("previous profile returns"), "{reason}");

        // Same rule on the next scan: nothing to do.
        let same = decide_auto_switch(true, Some(st.clone()), Some(rule("notepad.exe", "B", true)), "B", &names);
        assert!(same.load.is_none() && same.reason.is_none() && same.note.is_empty());
        assert_eq!(same.state, Some(st.clone()));

        // Program exits: previous profile loads again.
        let ex = decide_auto_switch(true, Some(st), None, "B", &names);
        assert_eq!(ex.load, Some(("A".to_string(), true)));
        assert!(ex.state.is_none());
        assert_eq!(ex.toast, "notepad.exe exited: restored profile 'Default'");
        assert!(ex.reason.unwrap_or_default().contains("Restored after notepad.exe exited"));
    }

    #[test]
    fn auto_switch_off_clears_state_and_prevents_phantom_restore() {
        let st = state_after_load("notepad.exe", "B", "A", true);
        let off = decide_auto_switch(false, Some(st), None, "B", &names);
        assert!(off.state.is_none());
        assert!(off.load.is_none());
        let off_reason = off.reason.clone().unwrap_or_default();
        assert!(off_reason.contains("auto-switch was turned off"), "{off_reason}");
        // Turned on again after the program exited: no restore happens.
        let later = decide_auto_switch(true, None, None, "B", &names);
        assert!(later.load.is_none() && later.reason.is_none() && later.state.is_none());
        // With auto-switch OFF a running rule never loads anything.
        let running = decide_auto_switch(false, None, Some(rule("notepad.exe", "B", true)), "A", &names);
        assert!(running.load.is_none() && running.state.is_none() && running.reason.is_none());
    }

    #[test]
    fn auto_switch_already_active_profile_loads_nothing_and_says_so() {
        let d = decide_auto_switch(true, None, Some(rule("notepad.exe", "B", true)), "B", &names);
        assert!(d.load.is_none());
        let reason = d.reason.unwrap_or_default();
        assert!(reason.contains("Already active"), "{reason}");
        assert!(reason.contains("nothing was loaded"), "{reason}");
        assert!(!reason.contains("Loaded automatically"), "{reason}");
        let st = d.state.expect("state");
        assert_eq!(st.previous_profile, "");
        let ex = decide_auto_switch(true, Some(st), None, "B", &names);
        assert!(ex.load.is_none());
        let reason = ex.reason.unwrap_or_default();
        assert!(reason.contains("profile kept"), "{reason}");
        assert!(reason.contains("already active before the program started"), "{reason}");
    }

    #[test]
    fn auto_switch_without_restore_keeps_profile_and_chains_keep_original_previous() {
        let first = decide_auto_switch(true, None, Some(rule("game.exe", "B", false)), "A", &names);
        let st = first.state.expect("state");
        assert!(first.reason.unwrap_or_default().contains("Restore previous profile on exit is OFF"));
        // Second rule starts while the first auto profile is active: original manual profile A stays previous.
        let second = decide_auto_switch(true, Some(st), Some(rule("notepad.exe", "C", true)), "B", &names);
        assert_eq!(second.load, Some(("C".to_string(), false)));
        let st2 = second.state.expect("state");
        assert_eq!(st2.previous_profile, "A");
        // Second program exits: restores A (the original manual profile).
        let restored = decide_auto_switch(true, Some(st2), None, "C", &names);
        assert_eq!(restored.load, Some(("A".to_string(), true)));
        // Restore OFF: exit keeps the profile with a clear reason.
        let st3 = state_after_load("game.exe", "B", "A", false);
        let kept = decide_auto_switch(true, Some(st3), None, "B", &names);
        assert!(kept.load.is_none() && kept.state.is_none());
        assert!(kept.reason.unwrap_or_default().contains("restore previous profile is OFF"));
        // Manual override while the program runs: exit does not restore over the manual choice.
        let st4 = state_after_load("notepad.exe", "B", "A", true);
        let manual = decide_auto_switch(true, Some(st4), None, "C", &names);
        assert!(manual.load.is_none() && manual.state.is_none());
        assert!(manual.reason.unwrap_or_default().contains("another profile was selected by hand"));
        // Missing previous profile: keep the active profile and say why.
        let st5 = state_after_load("notepad.exe", "B", "gone", true);
        let missing = decide_auto_switch(true, Some(st5), None, "B", &names);
        assert!(missing.load.is_none());
        assert!(missing.reason.unwrap_or_default().contains("previous profile is missing"));
    }

    #[test]
    fn auto_switch_retargeted_rule_uses_current_profile_as_previous() {
        // Rule starts while its profile is already active: tracked state has no previous profile.
        let already = decide_auto_switch(true, None, Some(rule("notepad.exe", "A", true)), "A", &names);
        assert!(already.load.is_none());
        let st = already.state.expect("already-active state");
        assert_eq!(st.previous_profile, "");
        // The rule is retargeted to another profile while the program keeps running (for
        // example the Profile selector on the Linked Games row is changed): the profile that
        // is active now (Default) must become the previous profile and return on exit.
        let moved = decide_auto_switch(true, Some(st), Some(rule("notepad.exe", "B", true)), "A", &names);
        assert_eq!(moved.load, Some(("B".to_string(), false)));
        let st2 = moved.state.clone().expect("state after retarget");
        assert_eq!(st2.previous_profile, "A");
        let moved_reason = moved.reason.clone().unwrap_or_default();
        assert!(moved_reason.contains("previous profile returns"), "{moved_reason}");
        let exits = decide_auto_switch(true, Some(st2), None, "B", &names);
        assert_eq!(exits.load, Some(("A".to_string(), true)));
        assert!(exits.reason.unwrap_or_default().contains("Restored after notepad.exe exited"));
        // Different rule starts while an already-active rule is tracked: same rule applies.
        let tracked = state_after_load("game.exe", "B", "", true);
        let swap = decide_auto_switch(true, Some(tracked), Some(rule("notepad.exe", "C", true)), "B", &names);
        assert_eq!(swap.load, Some(("C".to_string(), false)));
        assert_eq!(swap.state.expect("state after swap").previous_profile, "B");
    }

    #[test]
    fn push_error_status_separates_refusals_from_failures() {
        // Refused per-key frame on a keyboard or mouse: nothing sent, so SKIPPED.
        let refused = "Per-key custom frames are not sent to Razer BlackWidow V4 Pro in this build: the preview grid is not the model's real key map. Nothing was sent.";
        assert_eq!(push_error_status(refused), ApplyStatus::Skipped);
        // Safety guards block the write before any report is sent: SKIPPED.
        assert_eq!(push_error_status("Audio Guard is ON. Synapsis does not write to audio devices while it is enabled."), ApplyStatus::Skipped);
        assert_eq!(push_error_status("A game process is running (cod.exe) and Pause writes in games is ON."), ApplyStatus::Skipped);
        assert_eq!(push_error_status("Razer Synapse is running."), ApplyStatus::Skipped);
        assert_eq!(push_error_status("No live HID interface is selected for this device."), ApplyStatus::Skipped);
        assert_eq!(push_error_status("Razer X has no Chroma lighting capability in the catalog."), ApplyStatus::Skipped);
        // A real transport, timeout or device error: FAILED.
        assert_eq!(push_error_status("Kraken custom frame failed: the device did not answer within 200 ms."), ApplyStatus::Failed);
        assert_eq!(push_error_status("WriteFile failed: The device is not connected."), ApplyStatus::Failed);
        assert_eq!(push_error_status("HID write timed out."), ApplyStatus::Failed);
        let refused_line = ApplyLine::new("Razer BlackWidow V4 Pro", "Studio frame", push_error_status(refused), refused);
        let failed_line = ApplyLine::new("Razer Kraken V4 (Wired)", "Studio frame", push_error_status("HID write timed out."), "HID write timed out.");
        let report = ApplyReport { title: "Last push result".into(), lines: vec![refused_line, failed_line] };
        assert_eq!(report.counts(), (0, 1, 1));
    }

    #[test]
    fn sidebar_groups_keep_all_seventeen_tabs_once() {
        let mut seen = Vec::new();
        for (section, pages) in Page::SIDEBAR_GROUPS {
            assert!(!section.is_empty());
            assert!(!pages.is_empty());
            for (page, label) in pages {
                assert!(!label.is_empty());
                assert!(!seen.contains(page), "page {label} listed twice");
                seen.push(*page);
            }
        }
        assert_eq!(seen.len(), 17, "all 17 sidebar tabs are grouped");
        assert!(!seen.contains(&Page::Settings));
    }

    #[test]
    fn window_clear_colour_is_the_opaque_theme_background() {
        let c = frame_clear_color();
        assert_eq!(c.len(), 4);
        assert_eq!(c[3], 1.0, "the clear colour is opaque, never eframe's translucent near-black grey");
        let bg = theme::bg();
        assert!((c[0] - bg.r() as f32 / 255.0).abs() < 0.001);
        assert!((c[1] - bg.g() as f32 / 255.0).abs() < 0.001);
        assert!((c[2] - bg.b() as f32 / 255.0).abs() < 0.001);
        assert!(c[0] + c[1] + c[2] > 0.0, "the clear colour is the theme background, not black");
    }
}
