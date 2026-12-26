//! Profiles, application data, and crash-tolerant local persistence.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::macro_engine::MacroDef;
#[cfg(test)]
use super::catalog::spec_for_pid;
use super::model::*;

pub const SCHEMA_VERSION: u32 = 1;
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{:x}-{:x}", nanos & 0xFFFF_FFFF_FFFF, count)
}

// ---------------------------------------------------------------------------
// Profiles and linked games
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: Rgb,
    /// Programs (executable file names) that switch to this profile automatically.
    pub linked_apps: Vec<String>,
    /// When ON, leaving the program that auto-loaded this profile restores the previous profile.
    #[serde(default)]
    pub restore_on_exit: bool,
    pub device_settings: BTreeMap<String, DeviceSettings>,
}

impl Profile {
    pub fn new(name: impl Into<String>, color: Rgb) -> Self {
        Self {
            id: new_id("profile"),
            name: name.into(),
            description: String::new(),
            color,
            linked_apps: Vec::new(),
            restore_on_exit: false,
            device_settings: BTreeMap::new(),
        }
    }

    /// Add one program (executable file name) that switches to this profile automatically.
    /// Returns false when the name is empty or already listed.
    pub fn add_linked_app(&mut self, exe: &str) -> bool {
        let exe = normalize_exe(exe);
        if exe.is_empty() {
            return false;
        }
        if self.linked_apps.iter().any(|a| a.eq_ignore_ascii_case(&exe)) {
            return false;
        }
        self.linked_apps.push(exe);
        true
    }

    pub fn ensure_device_settings(&mut self, key: &str, spec: &DeviceSpec) -> &mut DeviceSettings {
        // One headset, two links: settings saved under the old wireless dongle key (det-056C)
        // move to the shared Kraken V4 key (det-056B) the first time the headset is seen.
        if key == "det-056B" && !self.device_settings.contains_key(key) {
            if let Some(old) = self.device_settings.remove("det-056C") {
                self.device_settings.insert(key.to_string(), old);
            }
        }
        let controls = default_controls(spec);
        let entry = self.device_settings.entry(key.to_string()).or_insert_with(|| {
            let mut s = DeviceSettings::default();
            s.controls = controls.clone();
            match spec.category {
                DeviceCategory::Keyboard => {
                    s.lighting.effect = EffectSpec::preset(EffectKind::Wave);
                }
                DeviceCategory::Mouse => {
                    s.lighting.effect = EffectSpec::preset(EffectKind::Static);
                }
                DeviceCategory::Headset => {
                    s.lighting.effect = EffectSpec::preset(EffectKind::Breathing).with_color([68, 240, 138]);
                }
                DeviceCategory::Mousepad => {
                    s.lighting.effect = EffectSpec::preset(EffectKind::Spectrum);
                }
                _ => {}
            }
            if let Some(top) = spec.capabilities.polling_rates.iter().copied().max() {
                let preferred = if spec.capabilities.polling_rates.contains(&1000) { 1000 } else { top };
                s.performance.polling_rate = preferred;
            }
            s.performance.onboard_profiles = spec.capabilities.onboard_profiles.max(1);
            s
        });
        if entry.controls.is_empty() {
            entry.controls = controls;
        }
        // A saved lighting effect the device cannot run falls back to one it can (the Ornata V3
        // firmware has no reactive, starlight, wheel or app-rendered effect).
        let choices = crate::driver::lighting_effect_choices(spec);
        if !choices.contains(&entry.lighting.effect.kind) {
            let fallback = if choices.contains(&EffectKind::Wave) { EffectKind::Wave } else { choices[0] };
            entry.lighting.effect = EffectSpec::preset(fallback);
        }
        entry
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LinkedGame {
    pub id: String,
    pub name: String,
    pub exe: String,
    pub profile_id: String,
    pub enabled: bool,
}

impl LinkedGame {
    pub fn normalized_exe(&self) -> String {
        normalize_exe(&self.exe)
    }

    pub fn is_running(&self, processes: &[String]) -> bool {
        let needle = self.normalized_exe();
        if needle.is_empty() {
            return false;
        }
        processes
            .iter()
            .any(|p| normalize_exe(p).eq_ignore_ascii_case(&needle))
    }
}

/// Round 20: default UI language code. Only English is shipped.
pub fn default_language() -> String {
    "en".into()
}

pub fn normalize_exe(exe: &str) -> String {
    let trimmed = exe.trim().trim_matches('"');
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    base.to_ascii_lowercase()
}

/// Popular game templates shown as one-click presets in Linked Games.
pub fn linked_game_templates() -> [(&'static str, &'static str, &'static str); 6] {
    [
        ("Call of Duty", "cod.exe", "COD"),
        ("Modern Warfare", "ModernWarfare.exe", "MW"),
        ("Apex Legends", "r5apex.exe", "APEX"),
        ("Fortnite", "FortniteClient-Win64-Shipping.exe", "FN"),
        ("VALORANT", "VALORANT-Win64-Shipping.exe", "VAL"),
        ("Cyberpunk 2077", "Cyberpunk2077.exe", "CP"),
    ]
}

pub fn resolve_game_profile<'a>(
    games: &'a [LinkedGame],
    processes: &[String],
    profiles: &[Profile],
) -> Option<&'a LinkedGame> {
    games.iter().find(|g| {
        g.enabled
            && g.is_running(processes)
            && profiles.iter().any(|p| p.id == g.profile_id)
    })
}

/// A program-rule match for automatic profile switching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileRuleMatch {
    /// Executable file name (lower case) that matched a running process.
    pub program: String,
    /// Display label: the linked game name, or the executable name for a profile program.
    pub label: String,
    pub profile_id: String,
    pub restore_on_exit: bool,
}

/// Find the first automatic profile switch rule whose program is running. Enabled linked
/// games come first (game name as label), then each profile's own program list (executable
/// name as label). Matching is case-insensitive on the executable file name only.
pub fn resolve_profile_rule(
    games: &[LinkedGame],
    profiles: &[Profile],
    processes: &[String],
) -> Option<ProfileRuleMatch> {
    if let Some(g) = resolve_game_profile(games, processes, profiles) {
        let restore = profiles
            .iter()
            .find(|p| p.id == g.profile_id)
            .map(|p| p.restore_on_exit)
            .unwrap_or(false);
        return Some(ProfileRuleMatch {
            program: g.normalized_exe(),
            label: g.name.clone(),
            profile_id: g.profile_id.clone(),
            restore_on_exit: restore,
        });
    }
    for profile in profiles {
        for app in &profile.linked_apps {
            let needle = normalize_exe(app);
            if needle.is_empty() {
                continue;
            }
            if processes.iter().any(|p| normalize_exe(p) == needle) {
                return Some(ProfileRuleMatch {
                    program: needle.clone(),
                    label: needle,
                    profile_id: profile.id.clone(),
                    restore_on_exit: profile.restore_on_exit,
                });
            }
        }
    }
    None
}

/// Game process names that make the live-write guard pause hardware writes.
pub fn game_process_names(games: &[LinkedGame]) -> Vec<String> {
    let mut names: Vec<String> = games
        .iter()
        .filter(|g| g.enabled)
        .map(|g| g.normalized_exe())
        .collect();
    for fallback in ["cod.exe", "modernwarfare.exe", "codmw.exe", "modernwarfare2.exe", "modernwarfare3.exe"] {
        names.push(fallback.to_string());
    }
    names.sort();
    names.dedup();
    names
}

// ---------------------------------------------------------------------------
// User settings
// ---------------------------------------------------------------------------

/// Which connection notifications Synapsis shows: wired, wireless, both or none.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionNotify {
    WiredOnly,
    WirelessOnly,
    #[default]
    Both,
    Off,
}

impl ConnectionNotify {
    pub fn label(self) -> &'static str {
        match self {
            Self::WiredOnly => "Wired only",
            Self::WirelessOnly => "Wireless only",
            Self::Both => "Both",
            Self::Off => "None",
        }
    }

    pub fn allows_wired(self) -> bool {
        matches!(self, Self::WiredOnly | Self::Both)
    }

    pub fn allows_wireless(self) -> bool {
        matches!(self, Self::WirelessOnly | Self::Both)
    }
}

/// Round 16 game clipping (Cortex clips) settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ClipSettings {
    /// Replay buffer on/off (the buffer runs only while armed).
    pub buffer_enabled: bool,
    /// True: buffer arms only when a known game is in the foreground. False: everything.
    pub games_only: bool,
    /// Clip length in seconds: 15, 30, 60 or 120.
    pub seconds: u32,
    /// Save folder. Empty means Videos\Synapsis\Clips.
    pub save_dir: String,
    /// Hotkey that saves the last N seconds.
    pub hotkey_clip: String,
    /// Hotkey that starts and stops a manual recording.
    pub hotkey_record: String,
    /// Video bitrate in Mbps.
    pub bitrate_mbps: u32,
    /// AMF quality preset: speed, balanced or quality.
    pub quality: String,
    /// Include the microphone track in clips and recordings.
    pub mic_enabled: bool,
    /// Microphone volume for the clip, in percent (50 = as captured).
    pub mic_volume: u8,
    /// Encoder: amf (GPU) or x264 (CPU fallback).
    pub encoder: String,
    /// Storage cap in GB for the clips folder; oldest clips are removed first.
    pub storage_cap_gb: f32,
    /// Show the small in-app "clip saved" notice.
    pub show_notice: bool,
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self {
            buffer_enabled: false,
            games_only: true,
            seconds: 30,
            save_dir: String::new(),
            hotkey_clip: "Ctrl+Alt+C".into(),
            hotkey_record: "Ctrl+Alt+R".into(),
            bitrate_mbps: 20,
            quality: "quality".into(),
            mic_enabled: true,
            mic_volume: 100,
            encoder: "amf".into(),
            storage_cap_gb: 10.0,
            show_notice: true,
        }
    }
}

/// Settings > Theme Design: the app design the whole window follows. All designs share the
/// same pages, controls and data; only colours, spacing, shapes and layout change.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeDesign {
    #[default]
    Synapse,
    GHub,
    Adrenalin,
    Nvidia,
    RedDragon,
}

impl ThemeDesign {
    pub const ALL: [Self; 5] = [Self::Synapse, Self::GHub, Self::Adrenalin, Self::Nvidia, Self::RedDragon];

    pub fn label(self) -> &'static str {
        match self {
            Self::Synapse => "Synapse",
            Self::GHub => "GHub",
            Self::Adrenalin => "Adrenalin",
            Self::Nvidia => "Nvidia",
            Self::RedDragon => "RedDragon",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Synapse => "synapse",
            Self::GHub => "ghub",
            Self::Adrenalin => "adrenalin",
            Self::Nvidia => "nvidia",
            Self::RedDragon => "reddragon",
        }
    }
}

/// Settings > Theme Color: dark, light, or follow the Windows app theme.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeColor {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemeColor {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::System => "System",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserSettings {
    /// Settings > Theme Design.
    #[serde(default)]
    pub theme_design: ThemeDesign,
    /// Settings > Theme Color (Dark, Light, System).
    #[serde(default)]
    pub theme_color: ThemeColor,
    /// Block all HID writes to audio-category devices unless the user turns this off.
    pub audio_guard: bool,
    /// Pause live hardware writes while a linked or known Call of Duty process is running.
    pub block_during_games: bool,
    /// Switch the active profile when a linked game process starts.
    pub auto_switch_games: bool,
    /// Settings > Startup: register Synapsis in the HKCU Run key.
    pub start_with_windows: bool,
    /// Settings > Startup: start hidden in the tray instead of opening the window.
    pub start_hidden_in_tray: bool,
    /// Settings > Notifications: show short device connection notices for wired, wireless,
    /// both or none.
    pub connection_notifications: ConnectionNotify,
    /// Show in-app success and debug notices. Off by default so normal users do not see
    /// pop-up notices; errors are always shown.
    #[serde(default)]
    pub in_app_notices: bool,
    /// Debug log switch. Off by default: Synapsis does not create or append synapsis.log
    /// (or synapsis-frames.log) and does not route stdout/stderr to a file.
    #[serde(default)]
    pub debug_log: bool,
    /// FFmpeg check passed on the last check (FFmpeg is available).
    #[serde(default)]
    pub ffmpeg_check_passed: bool,
    /// First-run FFmpeg choice made: FFmpeg was found/installed, or the user clicked Skip.
    /// When true the first-run modal never opens by itself on a later start; the user can
    /// still open it from the Set up FFmpeg button on the Clips and Global Shortcuts tabs.
    #[serde(default)]
    pub ffmpeg_first_run_done: bool,
    /// Last page shown, restored on reopen (Razer-style return to last page).
    pub last_page: String,
    /// Round 16 game clipping settings.
    pub clips: ClipSettings,
    /// Round 19: extra global shortcuts (polled while the app runs).
    #[serde(default)]
    pub global_shortcuts: Vec<GlobalShortcut>,
    /// Round 20: Chroma Connect bridge (subscribes to Chroma Broadcast events and relays them).
    #[serde(default)]
    pub chroma_bridge: bool,
    /// Round 20: Settings > Language code (only "en" is shipped).
    #[serde(default = "default_language")]
    pub language: String,
    /// Round 20: Settings > Dynamic lighting (Windows Dynamic Lighting handoff, off by default).
    #[serde(default)]
    pub dynamic_lighting: bool,
    /// Round 20: Linked Games free order (ids). Unknown ids are ignored; missing ids go last.
    #[serde(default)]
    pub linked_order: Vec<String>,
    /// Sync one solid colour to the Logitech mouse lighting and the RedDragon keyboard lighting.
    #[serde(default)]
    pub sync_brand_color: bool,
    /// Colour used by the cross-brand lighting sync.
    #[serde(default = "default_sync_color")]
    pub sync_color: Rgb,
}

fn default_sync_color() -> Rgb {
    [68, 240, 138]
}

/// One extra global shortcut: modifiers + one letter, and the action it runs.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GlobalShortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Single letter A-Z (upper case when saved).
    pub key: String,
    /// "save_clip", "toggle_record" or "open_synapsis".
    pub action: String,
}

impl Default for GlobalShortcut {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            key: "K".into(),
            action: "open_synapsis".into(),
        }
    }
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            theme_design: ThemeDesign::Synapse,
            theme_color: ThemeColor::Dark,
            audio_guard: false,
            block_during_games: false,
            auto_switch_games: true,
            start_with_windows: false,
            start_hidden_in_tray: false,
            connection_notifications: ConnectionNotify::Both,
            in_app_notices: false,
            debug_log: false,
            ffmpeg_check_passed: false,
            ffmpeg_first_run_done: false,
            last_page: "dashboard".into(),
            clips: ClipSettings::default(),
            global_shortcuts: Vec::new(),
            chroma_bridge: false,
            language: default_language(),
            dynamic_lighting: false,
            linked_order: Vec::new(),
            sync_brand_color: false,
            sync_color: default_sync_color(),
        }
    }
}

// ---------------------------------------------------------------------------
// Application data
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppData {
    pub schema_version: u32,
    pub profiles: Vec<Profile>,
    pub active_profile_id: String,
    pub macros: Vec<MacroDef>,
    pub studio: Studio,
    pub linked_games: Vec<LinkedGame>,
    pub settings: UserSettings,
}

impl Default for AppData {
    fn default() -> Self {
        let default_profile = Profile::new("Default", [68, 240, 138]);
        let mut night = Profile::new("Night Shift", [162, 104, 255]);
        night.description = "Low-light colours for late sessions.".into();

        let default_id = default_profile.id.clone();

        Self {
            schema_version: SCHEMA_VERSION,
            profiles: vec![default_profile, night],
            active_profile_id: default_id,
            macros: Vec::new(),
            studio: Studio::default(),
            linked_games: Vec::new(),
            settings: UserSettings::default(),
        }
    }
}

impl AppData {
    pub fn sanitize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        if self.profiles.is_empty() {
            self.profiles.push(Profile::new("Default", [68, 240, 138]));
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile_id) {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        self.settings.language = default_language();
        {
            let ids: Vec<String> = self.linked_games.iter().map(|g| g.id.clone()).collect();
            self.settings.linked_order.retain(|id| ids.iter().any(|x| x == id));
            for id in ids {
                if !self.settings.linked_order.contains(&id) {
                    self.settings.linked_order.push(id);
                }
            }
        }
        for profile in &mut self.profiles {
            if profile.name.trim().is_empty() {
                profile.name = "Unnamed Profile".into();
            }
            let mut seen: Vec<String> = Vec::new();
            for app in std::mem::take(&mut profile.linked_apps) {
                let n = normalize_exe(&app);
                if !n.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(&n)) {
                    seen.push(n);
                }
            }
            profile.linked_apps = seen;
            for s in profile.device_settings.values_mut() {
                s.display_name = s.display_name.trim().to_string();
                s.clamp();
            }
        }
        // Drop the two sample macros that older builds seeded on first run.
        self.macros.retain(|m| {
            !((m.name == "Demo Combo" && m.description == "Sample sequence for previewing timeline playback.")
                || (m.name == "Match Callout" && m.description == "Text macro. Live output is gated by the Safety Guard."))
        });
        for m in &mut self.macros {
            if m.name.trim().is_empty() {
                m.name = "Unnamed Macro".into();
            }
            m.repeat_count = m.repeat_count.max(1);
        }
        for layer in &mut self.studio.layers {
            layer.opacity = layer.opacity.clamp(0.0, 1.0);
            layer.effect.params.speed = layer.effect.params.speed.clamp(0.1, 4.0);
            if layer.name.trim().is_empty() {
                layer.name = layer.effect.kind.label().to_string();
            }
        }
        self.linked_games.retain(|g| !g.exe.trim().is_empty() && !g.name.trim().is_empty());
        for game in &mut self.linked_games {
            if !self.profiles.iter().any(|p| p.id == game.profile_id) {
                game.profile_id = self.active_profile_id.clone();
            }
            game.exe = normalize_exe(&game.exe);
        }
    }

    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_profile_mut(&mut self) -> &mut Profile {
        let id = self.active_profile_id.clone();
        if let Some(idx) = self.profiles.iter().position(|p| p.id == id) {
            &mut self.profiles[idx]
        } else {
            &mut self.profiles[0]
        }
    }

    pub fn profile_index(&self, id: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.id == id)
    }

    /// Name shown for a detected device in the active profile (custom name or catalog name).
    pub fn device_display_name(&self, key: &str, spec: &DeviceSpec) -> String {
        self.active_profile()
            .device_settings
            .get(key)
            .map(|s| s.display_name(spec).to_string())
            .unwrap_or_else(|| spec.name.clone())
    }

    pub fn settings_for_device(&mut self, key: &str, spec: &DeviceSpec) -> &mut DeviceSettings {
        let active = self.active_profile_id.clone();
        let idx = self.profile_index(&active).unwrap_or(0);
        self.profiles[idx].ensure_device_settings(key, spec)
    }

    pub fn settings_for_device_ref(&self, key: &str, _spec: &DeviceSpec) -> DeviceSettings {
        self.active_profile()
            .device_settings
            .get(key)
            .cloned()
            .unwrap_or_default()
    }

    pub fn insert_macro(&mut self, name: &str) -> String {
        let id = new_id("macro");
        let macro_def = MacroDef::new(id.clone(), name);
        self.macros.push(macro_def);
        id
    }

    pub fn add_linked_game(&mut self, name: &str, exe: &str, profile_id: &str) -> Option<String> {
        let exe = normalize_exe(exe);
        if name.trim().is_empty() || exe.is_empty() {
            return None;
        }
        if !self.profiles.iter().any(|p| p.id == profile_id) {
            return None;
        }
        if let Some(existing) = self.linked_games.iter_mut().find(|g| g.exe.eq_ignore_ascii_case(&exe)) {
            existing.name = name.trim().to_string();
            existing.profile_id = profile_id.to_string();
            existing.enabled = true;
            return Some(existing.id.clone());
        }
        let id = new_id("game");
        self.linked_games.push(LinkedGame {
            id: id.clone(),
            name: name.trim().to_string(),
            exe,
            profile_id: profile_id.to_string(),
            enabled: true,
        });
        Some(id)
    }
}

// ---------------------------------------------------------------------------
// Default control maps
// ---------------------------------------------------------------------------

/// Map the UI control labels onto Razer remap slots.
/// Keyboard IDs follow the public Razer key layout numbering notes
/// (Esc 0x6E, F1..F12 0x70..0x7B, Caps Lock 0x1E, Left Meta 0x7F and the
/// published number / QWERTY / home-row ranges). Keys not listed have code 0
/// and are stored in the profile without a wire remap.
pub fn keyboard_control_code(label: &str) -> u8 {
    match label {
        "Esc" => 0x6E,
        "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73, "F5" => 0x74, "F6" => 0x75,
        "F7" => 0x76, "F8" => 0x77, "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
        "Caps Lock" => 0x1E,
        "Left Meta" => 0x7F,
        "1" => 0x02, "2" => 0x03, "3" => 0x04, "4" => 0x05, "5" => 0x06,
        "6" => 0x07, "7" => 0x08, "8" => 0x09, "9" => 0x0A, "0" => 0x0B,
        "Q" => 0x11, "W" => 0x12, "E" => 0x13, "R" => 0x14, "T" => 0x15, "Y" => 0x16,
        "U" => 0x17, "I" => 0x18, "O" => 0x19, "P" => 0x1A,
        "A" => 0x1F, "S" => 0x20, "D" => 0x21, "F" => 0x22, "G" => 0x23, "H" => 0x24,
        "J" => 0x25, "K" => 0x26, "L" => 0x27,
        _ => 0,
    }
}

pub fn mouse_control_code(label: &str) -> u8 {
    match label {
        "Left Click" => 0x01,
        "Right Click" => 0x02,
        "Middle Click" => 0x03,
        "Back (M4)" => 0x04,
        "Forward (M5)" => 0x05,
        "Scroll Up" => 0x09,
        "Scroll Down" => 0x0A,
        "Profile Button" => 0x0E,
        "DPI Clutch" => 0x0F,
        "DPI Down" => 0x60,
        "DPI Up" => 0x6A,
        _ => 0,
    }
}

fn controls_from_labels(labels: &[&str], code_fn: impl Fn(&str) -> u8, lock_fn: impl Fn(&str) -> bool) -> Vec<ControlBinding> {
    labels
        .iter()
        .map(|label| {
            let code = code_fn(label);
            ControlBinding {
                id: label.to_ascii_lowercase().replace([' ', '/', '(', ')'], "_"),
                label: (*label).to_string(),
                hardware_code: code,
                action: MappingAction::Default,
                hypershift: false,
                locked: lock_fn(label) || code == 0,
            }
        })
        .collect()
}

pub fn default_controls(spec: &DeviceSpec) -> Vec<ControlBinding> {
    match spec.category {
        DeviceCategory::Keyboard => {
            let labels = [
                "Esc", "F1", "F2", "Caps Lock", "Tab", "Q", "W", "E", "R", "A", "S", "D", "F",
                "Left Shift", "Left Ctrl", "Left Alt", "Space", "F12", "Left Meta",
            ];
            controls_from_labels(&labels, keyboard_control_code, |_| false)
        }
        DeviceCategory::Mouse => {
            let mut labels: Vec<&str> = vec![
                "Left Click", "Right Click", "Middle Click", "Back (M4)", "Forward (M5)", "DPI Clutch",
                "DPI Up", "DPI Down", "Profile Button",
            ];
            if spec.capabilities.scroll_wheel {
                labels.push("Scroll Mode");
            }
            let mut out = controls_from_labels(&labels, mouse_control_code, |l| l == "Left Click");
            for b in &mut out {
                // Scroll Mode is a toggle action; its slot varies by model.
                if b.label == "Scroll Mode" {
                    b.locked = false;
                }
            }
            out
        }
        DeviceCategory::Headset | DeviceCategory::Speaker => {
            let labels = DeviceCategory::Headset.prominent_controls();
            controls_from_labels(labels, |_| 0, |_| false)
        }
        DeviceCategory::Controller => {
            let labels = DeviceCategory::Controller.prominent_controls();
            controls_from_labels(labels, |_| 0, |_| false)
        }
        _ => {
            let labels = spec.category.prominent_controls();
            controls_from_labels(labels, |_| 0, |_| false)
        }
    }
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("SYNAPSIS_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("Synapsis");
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return PathBuf::from(local).join("Synapsis");
            }
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("synapsis");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("synapsis");
    }
    PathBuf::from(".synapsis")
}

/// Data folder from the environment and any `--data-dir` argument (the last one wins).
/// Resolved before argument parsing so stdout/stderr can be routed to `synapsis.log` when no
/// console is available; the main argument loop validates that the flag has a value.
pub fn data_dir_from_args(args: &[String]) -> PathBuf {
    resolve_data_dir(default_data_dir(), args)
}

/// True only when state.json in `dir` sets the Debug log switch (`settings.debug_log`).
/// Read before argument parsing and before any logging, so with the switch off (the default,
/// and also when the file is missing or unreadable) no log file is created or appended.
pub fn debug_log_enabled_in(dir: &std::path::Path) -> bool {
    let read = |path: &std::path::Path| -> Option<bool> {
        let text = fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        value.get("settings")?.get("debug_log")?.as_bool()
    };
    let path = dir.join("state.json");
    read(&path).or_else(|| read(&dir.join("state.json.bak"))).unwrap_or(false)
}

pub fn resolve_data_dir(default: PathBuf, args: &[String]) -> PathBuf {
    let mut dir = default;
    let mut i = 0usize;
    while i < args.len() {
        if args[i] == "--data-dir" {
            if let Some(p) = args.get(i + 1) {
                dir = PathBuf::from(p);
                i += 1;
            }
        }
        i += 1;
    }
    dir
}

pub fn default_export_path() -> PathBuf {
    default_data_dir().join("exports")
}

pub struct Store {
    pub dir: PathBuf,
    pub path: PathBuf,
    pub dirty: bool,
    pub last_saved: Option<Instant>,
    pub last_error: Option<String>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let path = dir.join("state.json");
        Self {
            dir,
            path,
            dirty: false,
            last_saved: None,
            last_error: None,
        }
    }

    pub fn load(&mut self) -> AppData {
        self.last_error = None;
        if !self.path.exists() {
            return AppData::default();
        }
        match fs::read_to_string(&self.path) {
            Ok(text) => match serde_json::from_str::<AppData>(&migrate_removed_effects(&text)) {
                Ok(mut data) => {
                    data.sanitize();
                    data
                }
                Err(err) => {
                    self.last_error = Some(format!("State file could not be parsed: {err}"));
                    self.recover_backup().unwrap_or_default()
                }
            },
            Err(err) => {
                self.last_error = Some(format!("State file could not be read: {err}"));
                AppData::default()
            }
        }
    }

    fn recover_backup(&mut self) -> Option<AppData> {
        let backup = self.path.with_extension("json.bak");
        let text = fs::read_to_string(&backup).ok()?;
        let mut data: AppData = serde_json::from_str(&migrate_removed_effects(&text)).ok()?;
        data.sanitize();
        self.last_error = Some("Recovered state from the last backup.".into());
        Some(data)
    }

    pub fn save_now(&mut self, data: &AppData) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("Could not create data folder: {e}"))?;
        let json = serde_json::to_string_pretty(data).map_err(|e| format!("Could not encode state: {e}"))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Could not write state: {e}"))?;

        let backup = self.path.with_extension("json.bak");
        if self.path.exists() {
            let _ = fs::copy(&self.path, &backup);
            let _ = fs::remove_file(&self.path);
        }
        fs::rename(&tmp, &self.path).map_err(|e| format!("Could not replace state file: {e}"))?;
        self.dirty = false;
        self.last_saved = Some(Instant::now());
        self.last_error = None;
        Ok(())
    }

    pub fn maybe_autosave(&mut self, data: &AppData) {
        if !self.dirty {
            return;
        }
        let due = self
            .last_saved
            .map(|t| t.elapsed().as_millis() >= 900)
            .unwrap_or(true);
        if due {
            let _ = self.save_now(data);
        }
    }
}

// ---------------------------------------------------------------------------
// Window geometry saved between runs (window.json in the data folder)
// ---------------------------------------------------------------------------

pub const DEFAULT_WINDOW_WIDTH: f32 = 1360.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 880.0;
pub const MIN_WINDOW_WIDTH: f32 = 1080.0;
pub const MIN_WINDOW_HEIGHT: f32 = 700.0;

/// Saved size and position of the main window. `x` and `y` are the outer window top-left corner
/// and `width`/`height` are the inner (client) size. Stored in its own file so a data reset does
/// not move the window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Restore the window maximised on the next open.
    #[serde(default)]
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, width: DEFAULT_WINDOW_WIDTH, height: DEFAULT_WINDOW_HEIGHT, maximized: false }
    }
}

pub fn window_state_path(dir: &Path) -> PathBuf {
    dir.join("window.json")
}

/// Read the saved window geometry. Returns None on a first run or when the file is unreadable or
/// invalid. Basic sanity limits are applied here; monitor bounds are applied by `clamp_window_state`.
pub fn load_window_state(dir: &Path) -> Option<WindowState> {
    let text = fs::read_to_string(window_state_path(dir)).ok()?;
    let mut state: WindowState = serde_json::from_str(&text).ok()?;
    if !state.x.is_finite() || !state.y.is_finite() || !state.width.is_finite() || !state.height.is_finite() {
        return None;
    }
    state.width = state.width.clamp(MIN_WINDOW_WIDTH, 10_000.0);
    state.height = state.height.clamp(MIN_WINDOW_HEIGHT, 10_000.0);
    Some(state)
}

pub fn save_window_state(dir: &Path, state: &WindowState) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Could not create data folder: {e}"))?;
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("Could not encode window state: {e}"))?;
    fs::write(window_state_path(dir), json).map_err(|e| format!("Could not write window state: {e}"))
}

/// Keep a saved window inside the visible desktop: the size stays between the app minimum and
/// the desktop size, and at least a strip of the title bar and window stays on screen so the
/// window can always be grabbed again. `origin_x`/`origin_y` are the top-left of the desktop
/// (nonzero on multi-monitor setups with a monitor left of or above the primary).
pub fn clamp_window_state(state: &WindowState, origin_x: f32, origin_y: f32, screen_w: f32, screen_h: f32) -> WindowState {
    let max_w = screen_w.max(MIN_WINDOW_WIDTH);
    let max_h = screen_h.max(MIN_WINDOW_HEIGHT);
    let width = state.width.clamp(MIN_WINDOW_WIDTH, max_w);
    let height = state.height.clamp(MIN_WINDOW_HEIGHT, max_h);
    let min_x = origin_x - width + 160.0;
    let max_x = origin_x + screen_w - 160.0;
    let min_y = origin_y;
    let max_y = origin_y + screen_h - 80.0;
    WindowState {
        x: state.x.clamp(min_x, max_x.max(min_x)),
        y: state.y.clamp(min_y, max_y.max(min_y)),
        width,
        height,
        maximized: state.maximized,
    }
}

pub fn export_profile(path: &Path, profile: &Profile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create export folder: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("Could not write profile export: {e}"))
}

pub fn import_profile(path: &Path) -> Result<Profile, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read profile file: {e}"))?;
    let mut profile: Profile = serde_json::from_str(&migrate_removed_effects(&text)).map_err(|e| format!("Invalid profile file: {e}"))?;
    profile.id = new_id("profile");
    if profile.name.trim().is_empty() {
        profile.name = "Imported Profile".into();
    }
        for s in profile.device_settings.values_mut() {
            s.display_name = s.display_name.trim().to_string();
            s.clamp();
        }
        Ok(profile)
}

pub fn export_all(path: &Path, data: &AppData) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create export folder: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("Could not write backup: {e}"))
}

/// Saved state and profiles from older builds can name effects that no longer exist (the
/// simulated Screen Sync, Mood Analyzer and Audio Visualizer). Walk the JSON tree and change
/// only `"kind"` fields that hold one of those exact effect names to `"Static"`, so names,
/// macros, layer names and text steps are never touched. Unknown removed fields (for
/// example the old `visualizer`, `chroma_apps`, `connect`, `extra_virtual_pids` and
/// `audio.app_presets`) are ignored by serde.
fn migrate_removed_effects(text: &str) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(text) else {
        return text.to_string();
    };
    fn walk(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::String(kind)) = map.get_mut("kind") {
                    if matches!(kind.as_str(), "ScreenSync" | "Mood" | "AudioVisualizer") {
                        *kind = "Static".to_string();
                    }
                }
                for (_, child) in map.iter_mut() {
                    walk(child);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items.iter_mut() {
                    walk(child);
                }
            }
            _ => {}
        }
    }
    walk(&mut value);
    value.to_string()
}

pub fn import_all(path: &Path) -> Result<AppData, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read backup file: {e}"))?;
    let mut data: AppData = serde_json::from_str(&migrate_removed_effects(&text)).map_err(|e| format!("Invalid backup file: {e}"))?;
    data.sanitize();
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("synapsis-test-{tag}-{}", new_id("t")));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_state_is_valid_and_has_profiles() {
        let mut data = AppData::default();
        data.sanitize();
        assert!(data.profiles.len() >= 2);
        assert!(data.profiles.iter().any(|p| p.id == data.active_profile_id));
        assert!(data.macros.is_empty());
        assert!(data.studio.layers.len() >= 2);
        assert!(!data.settings.audio_guard);
        assert!(!data.settings.block_during_games);
        assert!(data.settings.auto_switch_games);
    }

    #[test]
    fn device_settings_are_created_with_controls() {
        let mut data = AppData::default();
        let spec = spec_for_pid(0x056C).unwrap();
        let key = "056C";
        let s = data.settings_for_device(key, &spec);
        assert!(!s.controls.is_empty());
        assert!(s.audio.spatial_audio);
        let spec_kb = spec_for_pid(0x02B8).unwrap_or_else(|| spec_for_pid(0x02D7).unwrap());
        let s = data.settings_for_device("KB", &spec_kb);
        let caps = s.controls.iter().find(|c| c.label == "Caps Lock").unwrap();
        assert_eq!(caps.hardware_code, 0x1E);
    }

    #[test]
    fn store_roundtrip_and_backup_recovery() {
        let dir = temp_dir("store");
        let mut store = Store::new(dir.clone());
        let mut data = store.load();
        assert_eq!(data.profiles[0].name, "Default");
        data.profiles[0].name = "Edited".to_string();
        data.studio.layers.push(EffectLayer::new("x", "Extra", EffectSpec::preset(EffectKind::Fire)));
        store.save_now(&data).unwrap();
        store.save_now(&data).unwrap(); // creates backup
        let loaded = Store::new(dir.clone()).load();
        assert_eq!(loaded.profiles[0].name, "Edited");
        assert_eq!(loaded.studio.layers.len(), data.studio.layers.len());

        // Corrupt the main file; backup should recover.
        fs::write(dir.join("state.json"), "{ not json").unwrap();
        let mut store2 = Store::new(dir.clone());
        let recovered = store2.load();
        assert!(recovered.profiles.iter().any(|p| p.name == "Edited"));
        assert!(store2.last_error.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn profile_export_import_roundtrip() {
        let dir = temp_dir("export");
        let file = dir.join("profile.json");
        let mut data = AppData::default();
        let spec = spec_for_pid(0x056C).unwrap();
        data.settings_for_device("056C", &spec).lighting.brightness = 42;
        data.settings_for_device("056C", &spec).display_name = "Desk Headset".into();
        let profile = data.active_profile().clone();
        export_profile(&file, &profile).unwrap();
        let imported = import_profile(&file).unwrap();
        assert_ne!(imported.id, profile.id);
        assert_eq!(imported.name, profile.name);
        assert_eq!(imported.device_settings["056C"].lighting.brightness, 42);
        assert_eq!(imported.device_settings["056C"].display_name, "Desk Headset");
        assert_eq!(imported.device_settings["056C"].display_name(&spec), "Desk Headset");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn profile_roundtrip_stores_audio_mic_thx_and_lighting_fields() {
        let dir = temp_dir("profile-thx");
        let file = dir.join("profile.json");
        let mut data = AppData::default();
        let spec = spec_for_pid(0x056B).unwrap();
        let slot = data.settings_for_device("056B", &spec);
        let a = &mut slot.audio;
        a.master_volume = 63;
        a.master_muted = true;
        a.game_chat_balance = -3;
        a.game_chat_hw = 14;
        a.spatial_audio = false;
        a.spatial_mode = crate::core::model::SpatialMode::Immersive;
        a.bass_boost = true;
        a.bass_boost_level = 63;
        a.sound_normalization = true;
        a.sound_normalization_level = 27;
        a.voice_clarity = true;
        a.voice_clarity_level = 72;
        a.eq_preset = crate::core::model::EqPreset::Custom;
        a.eq_bands = [3.0, -2.0, 1.5, 0.0, -1.0, 2.0, 3.5, 4.0, -2.5, 1.0];
        a.mic_volume = 58;
        a.mic_muted = true;
        a.mic_muted_hw = true;
        a.mic_sidetone = true;
        a.mic_sidetone_level = 73;
        a.mic_voice_clarity = true;
        a.mic_voice_clarity_level = 37;
        a.mic_highpass_filter = true;
        a.mic_highpass_hz = 120;
        a.mic_preview = true;
        a.mic_ambient_noise_reduction = true;
        a.mic_anr_level = 46;
        a.mic_sensitivity_enabled = true;
        a.mic_sensitivity = 4;
        a.mic_eq_mode = crate::core::model::MicEqMode::Broadcast;
        a.mic_volume_normalization = true;
        a.mic_volume_normalization_level = 64;
        a.wireless_timeout_min = 30;
        a.haptics_enabled = true;
        a.haptics_intensity = 33;
        a.haptic_source = crate::core::model::HapticSource::AudioToHaptics;
        let audio_before = a.clone();
        slot.display_name = "Studio Kraken".into();
        slot.lighting.enabled = false;
        slot.lighting.brightness = 73;
        slot.lighting.idle_dim_seconds = 420;
        slot.lighting.dim_brightness = 17;
        slot.lighting.sleep_on_display_off = true;
        let mut fx = crate::core::model::EffectSpec::preset(crate::core::model::EffectKind::Wave);
        fx.params.color1 = [17, 34, 51];
        fx.params.color2 = [68, 85, 102];
        fx.params.two_colors = true;
        fx.params.speed = 2.25;
        fx.params.direction = crate::core::model::WaveDirection::RightToLeft;
        slot.lighting.effect = fx.clone();
        slot.performance.polling_rate = 500;
        slot.performance.dpi_stages = vec![400, 800, 1600];
        let device_before = slot.clone();
        let profile = &mut data.profiles[0];
        profile.description = "Round 10 full profile".into();
        profile.color = [12, 34, 56];
        profile.linked_apps = vec!["notepad.exe".into()];
        profile.restore_on_exit = true;
        let profile_meta_before = (profile.name.clone(), profile.description.clone(), profile.color, profile.linked_apps.clone(), profile.restore_on_exit);
        let mut store = Store::new(dir.clone());
        store.save_now(&data).unwrap();
        let loaded = Store::new(dir.clone()).load();
        let loaded_slot = &loaded.active_profile().device_settings["056B"];
        assert_eq!(loaded_slot.audio, audio_before);
        assert_eq!(loaded_slot, &device_before);
        let loaded_profile = loaded.active_profile();
        assert_eq!((loaded_profile.name.clone(), loaded_profile.description.clone(), loaded_profile.color, loaded_profile.linked_apps.clone(), loaded_profile.restore_on_exit), profile_meta_before);
        let profile = data.active_profile().clone();
        export_profile(&file, &profile).unwrap();
        let imported = import_profile(&file).unwrap();
        let slot = &imported.device_settings["056B"];
        assert!(slot.audio.bass_boost);
        assert_eq!(slot.audio.bass_boost_level, 63);
        assert!(slot.audio.sound_normalization);
        assert_eq!(slot.audio.sound_normalization_level, 27);
        assert!(slot.audio.voice_clarity);
        assert_eq!(slot.audio.voice_clarity_level, 72);
        assert!(slot.audio.mic_voice_clarity);
        assert_eq!(slot.audio.mic_voice_clarity_level, 37);
        assert!(slot.audio.mic_highpass_filter);
        assert_eq!(slot.audio.mic_highpass_hz, 120);
        assert!(slot.audio.mic_preview);
        assert_eq!(slot.audio.mic_anr_level, 46);
        assert_eq!(slot.audio.mic_volume_normalization_level, 64);
        assert!(slot.audio.mic_sensitivity_enabled);
        assert_eq!(slot.audio.mic_sensitivity, 4);
        assert_eq!(slot.audio, audio_before);
        assert_eq!(slot, &device_before);
        assert_eq!(slot.lighting.brightness, 73);
        assert_eq!(slot.lighting.effect, fx);
        assert_eq!(slot.display_name, "Studio Kraken");
        assert!(!slot.lighting.enabled);
        assert_eq!(slot.lighting.idle_dim_seconds, 420);
        assert_eq!(slot.lighting.dim_brightness, 17);
        assert!(slot.lighting.sleep_on_display_off);
        assert_eq!(slot.audio.master_volume, 63);
        assert!(slot.audio.master_muted);
        assert_eq!(slot.audio.game_chat_hw, 14);
        assert_eq!(slot.audio.mic_volume, 58);
        assert!(slot.audio.mic_muted);
        assert!(slot.audio.mic_muted_hw);
        assert!(slot.audio.mic_sidetone);
        assert_eq!(slot.audio.mic_sidetone_level, 73);
        assert_eq!(slot.audio.mic_eq_mode, crate::core::model::MicEqMode::Broadcast);
        assert_eq!(slot.audio.wireless_timeout_min, 30);
        assert_eq!(slot.audio.haptics_intensity, 33);
        assert_eq!(imported.description, "Round 10 full profile");
        assert_eq!(imported.color, [12, 34, 56]);
        assert_eq!(imported.linked_apps, vec!["notepad.exe".to_string()]);
        assert!(imported.restore_on_exit);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn linked_game_matching_is_read_only_and_case_insensitive() {
        let mut data = AppData::default();
        let profile_id = data.active_profile_id.clone();
        data.add_linked_game("Call of Duty", "C:\\Games\\COD.exe", &profile_id).unwrap();
        let running = vec!["explorer.exe".to_string(), "cod.exe".to_string()];
        let found = resolve_game_profile(&data.linked_games, &running, &data.profiles).unwrap();
        assert_eq!(found.name, "Call of Duty");
        assert!(resolve_game_profile(&data.linked_games, &["explorer.exe".into()], &data.profiles).is_none());
        assert!(game_process_names(&data.linked_games).contains(&"cod.exe".to_string()));
    }

    #[test]
    fn add_linked_game_deduplicates_by_exe() {
        let mut data = AppData::default();
        let profile_id = data.active_profile_id.clone();
        let a = data.add_linked_game("COD", "cod.exe", &profile_id).unwrap();
        let b = data.add_linked_game("Call of Duty", "COD.EXE", &profile_id).unwrap();
        assert_eq!(a, b);
        assert_eq!(data.linked_games.len(), 1);
        assert_eq!(data.linked_games[0].name, "Call of Duty");
    }

    #[test]
    fn profile_program_rules_match_running_processes_and_restore_flag() {
        let mut data = AppData::default();
        let default_id = data.active_profile_id.clone();
        let night_id = data.profiles[1].id.clone();
        let night = &mut data.profiles[1];
        assert!(night.add_linked_app("C:\\Windows\\System32\\notepad.exe"));
        assert!(!night.add_linked_app("NOTEPAD.EXE"));
        assert!(!night.add_linked_app("   "));
        night.restore_on_exit = true;
        assert_eq!(night.linked_apps, vec!["notepad.exe".to_string()]);

        let running = vec!["explorer.exe".to_string(), "notepad.exe".to_string()];
        let m = resolve_profile_rule(&data.linked_games, &data.profiles, &running).expect("notepad rule");
        assert_eq!(m.program, "notepad.exe");
        assert_eq!(m.profile_id, night_id);
        assert!(m.restore_on_exit);
        assert!(resolve_profile_rule(&data.linked_games, &data.profiles, &["explorer.exe".into()]).is_none());

        // An enabled linked game wins over a profile program rule when both are running.
        data.add_linked_game("Notepad Game", "notepad.exe", &default_id).unwrap();
        let g = resolve_profile_rule(&data.linked_games, &data.profiles, &running).expect("linked game rule");
        assert_eq!(g.label, "Notepad Game");
        assert_eq!(g.profile_id, default_id);
        assert!(!g.restore_on_exit);

        // Sanitize normalizes and deduplicates stored program names.
        data.profiles[1].linked_apps = vec!["C:\\Tools\\NotePad.EXE".into(), "notepad.exe".into(), " ".into()];
        data.sanitize();
        assert_eq!(data.profiles[1].linked_apps, vec!["notepad.exe".to_string()]);
    }

    #[test]
    fn old_profile_json_without_restore_flag_still_loads() {
        let old = r#"{"id":"profile-1","name":"Old","description":"","color":[1,2,3],"linked_apps":["notepad.exe"],"device_settings":{}}"#;
        let p: Profile = serde_json::from_str(old).expect("old profile json");
        assert_eq!(p.name, "Old");
        assert_eq!(p.linked_apps, vec!["notepad.exe".to_string()]);
        assert!(!p.restore_on_exit);
    }

    #[test]
    fn import_all_roundtrip() {
        let dir = temp_dir("all");
        let file = dir.join("backup.json");
        let mut data = AppData::default();
        data.settings.audio_guard = true;
        export_all(&file, &data).unwrap();
        let loaded = import_all(&file).unwrap();
        assert!(loaded.settings.audio_guard);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn device_display_name_uses_custom_name_and_falls_back_to_catalog() {
        let spec = spec_for_pid(0x056B).unwrap();
        let mut settings = DeviceSettings::default();
        assert_eq!(settings.display_name(&spec), spec.name);
        settings.display_name = "  Studio Kraken  ".into();
        assert_eq!(settings.display_name(&spec), "Studio Kraken");
        let mut data = AppData::default();
        data.settings_for_device("det-056B", &spec).display_name = "  Desk Headset  ".into();
        data.sanitize();
        assert_eq!(data.device_display_name("det-056B", &spec), "Desk Headset");
        assert_eq!(data.device_display_name("det-056C", &spec), spec.name);
    }

    #[test]
    fn old_state_with_removed_effects_and_demo_macros_loads_clean() {
        // Shaped like a state file from the build with the simulated effects.
        let old = r#"{
            "macros": [
                {"id":"m1","name":"Demo Combo","description":"Sample sequence for previewing timeline playback.","events":[]},
                {"id":"m2","name":"Match Callout","description":"Text macro. Live output is gated by the Safety Guard.","events":[]},
                {"id":"m3","name":"My Macro","description":"mine","events":[]},
                {"id":"m4","name":"Mood","description":"ScreenSync","events":[]}
            ],
            "profiles": [
                {"id":"p1","name":"Mood","description":"","color":[10,20,30],"linked_apps":[],"device_settings":{
                    "det-056B":{"lighting":{"enabled":true,"brightness":80,"effect":{"kind":"AudioVisualizer","params":{}}},"audio":{"app_presets":[{"app":"Call of Duty","output":"THX Competitive"}]}}
                },"restore_on_exit":false}
            ],
            "studio": {"layers": [
                {"id":"l1","name":"Mood layer","effect":{"kind":"Mood","params":{"mood":"Calm","sensitivity":1.0}},"blend":"Normal","opacity":1.0,"enabled":true,"locked":false,"mask":[]}
            ]},
            "visualizer": {"enabled": true, "source": "SimulatedDemo"},
            "chroma_apps": {"enabled": true, "apps": []},
            "connect": {"partners": []},
            "extra_virtual_pids": [1234]
        }"#;
        let mut data: AppData = serde_json::from_str(&migrate_removed_effects(old)).expect("old state parses");
        data.sanitize();
        assert_eq!(data.studio.layers[0].effect.kind, EffectKind::Static);
        assert_eq!(data.studio.layers[0].name, "Mood layer");
        assert_eq!(data.macros.len(), 2);
        assert_eq!(data.macros[0].name, "My Macro");
        // Names and descriptions that happen to equal a removed effect name are not touched.
        assert_eq!(data.macros[1].name, "Mood");
        assert_eq!(data.macros[1].description, "ScreenSync");
        let p = data.profiles.iter().find(|p| p.id == "p1").expect("old profile kept");
        assert_eq!(p.name, "Mood");
        assert_eq!(p.device_settings["det-056B"].lighting.effect.kind, EffectKind::Static);
        let saved = serde_json::to_string(&data).unwrap();
        assert!(!saved.contains("visualizer"));
        assert!(!saved.contains("chroma_apps"));
        assert!(!saved.contains("extra_virtual_pids"));
        assert!(!saved.contains("app_presets"));
        assert!(!saved.contains("AudioVisualizer"));
    }

    #[test]
    fn old_profile_export_with_removed_effect_imports_as_static() {
        let dir = temp_dir("profile");
        let file = dir.join("old-profile.json");
        let mut p = Profile::new("Old export", [10, 20, 30]);
        let mut s = DeviceSettings::default();
        s.lighting.effect = EffectSpec::preset(EffectKind::Static);
        p.device_settings.insert("det-056B".into(), s);
        // Only the effect kind carries the removed name; the brush animation field also
        // serializes as "Static" and must stay untouched.
        let json = serde_json::to_string(&p).unwrap().replace("\"kind\":\"Static\"", "\"kind\":\"ScreenSync\"");
        fs::write(&file, json).unwrap();
        let imported = import_profile(&file).expect("old profile export imports");
        assert_eq!(imported.name, "Old export");
        assert_eq!(imported.device_settings["det-056B"].lighting.effect.kind, EffectKind::Static);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn data_dir_from_args_takes_last_data_dir_and_ignores_missing_or_other_args() {
        let base = PathBuf::from("fallback-dir");
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        assert_eq!(resolve_data_dir(base.clone(), &[]), base);
        assert_eq!(resolve_data_dir(base.clone(), &s(&["--page", "effects"])), base);
        assert_eq!(resolve_data_dir(base.clone(), &s(&["--data-dir", "first"])), PathBuf::from("first"));
        assert_eq!(
            resolve_data_dir(base.clone(), &s(&["--data-dir", "first", "--page", "effects", "--data-dir", "second"])),
            PathBuf::from("second")
        );
        assert_eq!(resolve_data_dir(base.clone(), &s(&["--data-dir"])), base);
    }

    #[test]
    fn connection_notifications_default_both_and_old_state_migrates_to_both() {
        let s = UserSettings::default();
        assert_eq!(s.connection_notifications, ConnectionNotify::Both);
        assert!(ConnectionNotify::Both.allows_wired() && ConnectionNotify::Both.allows_wireless());
        assert!(ConnectionNotify::WiredOnly.allows_wired() && !ConnectionNotify::WiredOnly.allows_wireless());
        assert!(!ConnectionNotify::WirelessOnly.allows_wired() && ConnectionNotify::WirelessOnly.allows_wireless());
        assert!(!ConnectionNotify::Off.allows_wired() && !ConnectionNotify::Off.allows_wireless());
        // State saved before this option existed gets Both.
        let old = r#"{"audio_guard":false,"block_during_games":false,"auto_switch_games":true,"start_with_windows":false,"start_hidden_in_tray":false,"last_page":"dashboard"}"#;
        let parsed: UserSettings = serde_json::from_str(old).expect("old settings parse");
        assert_eq!(parsed.connection_notifications, ConnectionNotify::Both);
        for (v, name) in [
            (ConnectionNotify::WiredOnly, "wired_only"),
            (ConnectionNotify::WirelessOnly, "wireless_only"),
            (ConnectionNotify::Both, "both"),
            (ConnectionNotify::Off, "off"),
        ] {
            let mut st = UserSettings::default();
            st.connection_notifications = v;
            let json = serde_json::to_string(&st).unwrap();
            assert!(json.contains(name), "{json}");
            let back: UserSettings = serde_json::from_str(&json).unwrap();
            assert_eq!(back.connection_notifications, v);
        }
    }

    #[test]
    fn window_state_roundtrips_and_is_clamped_to_the_desktop() {
        let dir = temp_dir("window-state");
        assert!(load_window_state(&dir).is_none(), "first run has no saved window state");
        let saved = WindowState { x: 120.0, y: 80.0, width: 1280.0, height: 720.0, maximized: true };
        save_window_state(&dir, &saved).unwrap();
        assert_eq!(load_window_state(&dir), Some(saved));
        // Off-screen position is pulled back onto the desktop and the size stays within bounds.
        let clamped = clamp_window_state(&WindowState { x: 9000.0, y: 5000.0, width: 500.0, height: 200.0, maximized: false }, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(clamped.width, MIN_WINDOW_WIDTH);
        assert_eq!(clamped.height, MIN_WINDOW_HEIGHT);
        assert!(clamped.x <= 1920.0 - 160.0 && clamped.x >= 160.0 - clamped.width);
        assert!(clamped.y <= 1080.0 - 80.0);
        // A window larger than the desktop is reduced to the desktop size.
        let huge = clamp_window_state(&WindowState { x: -50.0, y: -50.0, width: 3000.0, height: 2000.0, maximized: false }, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!((huge.width, huge.height), (1920.0, 1080.0));
        // Mostly on screen on the left is kept; the top edge is never above the desktop.
        assert_eq!((huge.x, huge.y), (-50.0, 0.0));
        let _ = fs::remove_dir_all(dir);
    }
}
